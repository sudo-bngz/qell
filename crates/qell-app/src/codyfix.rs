//! Cody fixes code: he proposes a small change (a few consecutive lines),
//! and when you say "Do it" he flies to the line, the old lines light up
//! and go, and he types the new ones, following the cursor. One undo
//! reverts the lot; a key or a click finishes it at once.
//!
//! He proposes only when asked: from his menu ("Fix this code"), by a
//! question that starts with "fix", or with the "Fix it?" button his
//! bubble shows after a save or a failed test run while the file has errors.

use std::path::PathBuf;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use egui::{Pos2, Vec2};
use qell_core::Position;

use crate::app::QellApp;
use crate::companion::{Mood, Voice};

/// A change Cody proposes: lines `first..=last` (0-based) of the file,
/// replaced by `new`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fix {
    pub path: PathBuf,
    pub first: usize,
    pub last: usize,
    /// The lines as they were when he read them: if they changed since,
    /// he leaves them alone.
    pub old: Vec<String>,
    pub new: Vec<String>,
    /// What he changes and why, in a sentence.
    pub why: String,
}

/// What he read, waiting for the LLM.
struct Request {
    path: PathBuf,
    first: usize,
    lines: Vec<String>,
    rx: Receiver<Result<String, String>>,
}

/// Where he is in doing it.
enum Act {
    /// Flying to the line, the old lines selected.
    Flying { fix: Fix, from: Pos2, at: Instant },
    /// The old lines are gone; typing the new ones.
    Typing { text: String, typed: usize, at: Instant },
    /// Back home.
    Returning { from: Pos2, at: Instant },
}

#[derive(Default)]
pub struct FixState {
    pending: Option<Request>,
    /// His bubble offers "Fix it?".
    pub offer: bool,
    /// His bubble shows this, with "Do it" and "No thanks".
    pub proposal: Option<Fix>,
    act: Option<Act>,
    /// Where he was drawn last, to fly from.
    pub drawn: Option<Pos2>,
}

impl FixState {
    pub fn busy(&self) -> bool {
        self.pending.is_some() || self.act.is_some()
    }

    pub fn thinking(&self) -> bool {
        self.pending.is_some()
    }

    /// Where to draw him while he works: `home` is where he lives, `caret`
    /// the screen position of the editor's cursor.
    pub fn position(&self, home: Pos2, caret: Pos2, size: f32) -> Option<Pos2> {
        let beside = caret + Vec2::new(14.0, -size - 6.0);
        let ease = |t: f32| t * t * (3.0 - 2.0 * t);
        match &self.act {
            Some(Act::Flying { from, at, .. }) => {
                let t = (at.elapsed().as_secs_f32() / FLIGHT.as_secs_f32()).min(1.0);
                // An arc, not a straight line: up a little on the way.
                let hop = Vec2::new(0.0, -60.0 * (std::f32::consts::PI * t).sin());
                Some(from.lerp(beside, ease(t)) + hop)
            }
            Some(Act::Typing { .. }) => Some(beside),
            Some(Act::Returning { from, at }) => {
                let t = (at.elapsed().as_secs_f32() / FLIGHT.as_secs_f32()).min(1.0);
                Some(from.lerp(home, ease(t)))
            }
            None => None,
        }
    }
}

const FLIGHT: Duration = Duration::from_millis(800);
/// The old lines stay selected this long before they go.
const LOOK: Duration = Duration::from_millis(450);

/// The prompt: the code with line numbers, its problems, what was asked.
pub fn fix_prompt(
    file: &str,
    language: &str,
    first: usize,
    lines: &[String],
    problems: &[String],
    request: &str,
    voice: &Voice,
) -> String {
    let numbered: Vec<String> = lines.iter().enumerate().map(|(i, l)| format!("{:>5}| {l}", first + i + 1)).collect();
    let problems =
        if problems.is_empty() { String::new() } else { format!("\n\nProblems reported in it:\n{}", problems.join("\n")) };
    let request = request.trim();
    let request = if request.is_empty() { "Fix what is wrong, or the most useful small improvement." } else { request };
    format!(
        "{}\n\nThe user asks you to change their code: {request}\n\nThe code, from {file} ({language}), with line numbers:\n```\n{}\n```{problems}\n\n\
         Propose ONE small change: consecutive lines replaced by new ones, keeping the file's indentation. Reply exactly so:\n\
         <mood>: <one short sentence: what you change and why>\n\
         REPLACE <first line>-<last line>\n\
         <the new lines, without line numbers>\n\
         END\n\
         <mood> is one of happy, proud, worried, surprised, thinking, cheeky. To insert lines, replace the line they go before \
         and repeat it. If nothing needs changing, reply only `happy: <why>`.",
        voice.persona(),
        numbered.join("\n")
    )
}

/// What the LLM proposes: its mood and sentence, and the lines `a..=b`
/// (1-based, within those it was shown) with their replacement.
/// Lines `a..=b` (1-based) and what replaces them.
pub type Edit = (usize, usize, Vec<String>);

pub fn parse_fix(reply: &str, first: usize, count: usize) -> (Mood, String, Option<Edit>) {
    let mut lines = reply.lines().filter(|l| !l.trim_start().starts_with("```"));
    let head = lines.by_ref().find(|l| !l.trim().is_empty()).unwrap_or("");
    let (mood, why) = crate::companion::parse_reply(head);
    let mut edit = None;
    while let Some(l) = lines.next() {
        let Some(range) = l.trim().strip_prefix("REPLACE") else { continue };
        let Some((a, b)) = range.trim().split_once('-') else { break };
        let (Ok(a), Ok(b)) = (a.trim().parse::<usize>(), b.trim().parse::<usize>()) else { break };
        let new: Vec<String> = lines.by_ref().take_while(|l| l.trim() != "END").map(String::from).collect();
        // Only lines he was shown.
        if a > first && b >= a && b <= first + count {
            edit = Some((a, b, new));
        }
        break;
    }
    (mood, why, edit)
}

impl QellApp {
    /// Ask Cody to change the code in front of you (`request`: what for;
    /// empty: whatever is wrong).
    pub fn cody_fix(&mut self, request: &str) {
        if self.companion.fix.busy() {
            return;
        }
        self.config.companion.enabled = true;
        self.companion.fix.offer = false;
        self.companion.fix.proposal = None;
        let Some(doc) = self.docs.get(self.active) else { return };
        let Some(path) = doc.buffer.path().map(PathBuf::from).filter(|p| !crate::companion::is_private(p)) else {
            self.companion.say(Mood::Thinking, "Open a file and I'll have a look at it.");
            return;
        };
        let cursor = doc.buffer.cursor.head().line;
        let total = doc.buffer.line_count();
        let (first, last) = (cursor.saturating_sub(40), (cursor + 40).min(total.saturating_sub(1)));
        let lines: Vec<String> = (first..=last).map(|l| doc.buffer.line(l)).collect();
        let problems: Vec<String> = doc
            .diagnostics
            .iter()
            .filter(|d| (first..=last).contains(&(d.range.start.line as usize)))
            .map(|d| format!("line {}: {}", d.range.start.line + 1, d.message.lines().next().unwrap_or("")))
            .collect();
        let language = doc.buffer.language().unwrap_or("text").to_string();
        let file = self.relative_path(&path);
        let prompt = fix_prompt(&file, &language, first, &lines, &problems, request, &Voice::of(&self.config.companion));
        let Some(llm) = self.companion_llm() else {
            self.companion.say(Mood::Worried, "I'd need an LLM to think with: set one in Settings → Cody.");
            return;
        };
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx = self.egui_ctx.clone();
        std::thread::spawn(move || {
            let result = match llm {
                Ok(command) => crate::journal::run_command(&command, &prompt),
                Err((key, model)) => crate::journal::run_api(&key, &model, &prompt),
            };
            let _ = tx.send(result);
            ctx.request_repaint();
        });
        self.companion.fix.pending = Some(Request { path, first, lines, rx });
        self.companion.bubble = None;
        self.companion.feel(Mood::Thinking, 120);
    }

    /// "Do it": off he goes.
    pub fn cody_do_fix(&mut self) {
        let Some(fix) = self.companion.fix.proposal.take() else { return };
        self.companion.bubble = None;
        // The file, in front.
        self.open_file(fix.path.clone());
        let Some(doc) = self.docs.get_mut(self.active) else { return };
        if doc.buffer.path() != Some(fix.path.as_path()) || !lines_match(doc, &fix) {
            self.companion.say(Mood::Worried, "The code changed since I read it: I'd rather not touch it now.");
            return;
        }
        // The lines he'll replace, selected, and in view.
        doc.buffer.set_cursor(Position::new(fix.first, 0), false);
        let end = Position::new(fix.last, doc.buffer.line_len(fix.last));
        doc.buffer.set_cursor(end, true);
        doc.scroll_to_cursor = true;
        let from = self.companion.fix.drawn.unwrap_or(Pos2::new(800.0, 600.0));
        self.companion.mood = Mood::Happy;
        self.companion.mood_until = None;
        self.companion.fix.act = Some(Act::Flying { fix, from, at: Instant::now() });
    }

    /// Each frame: his proposal arriving, and the fix being done.
    pub fn poll_cody_fix(&mut self, ctx: &egui::Context) {
        if let Some(req) = &self.companion.fix.pending {
            match req.rx.try_recv() {
                Ok(result) => {
                    let req = self.companion.fix.pending.take().expect("pending");
                    match result {
                        Ok(reply) => {
                            let (mood, why, edit) = parse_fix(&reply, req.first, req.lines.len());
                            match edit {
                                Some((a, b, new)) => {
                                    let old = req.lines[a - 1 - req.first..b - req.first].to_vec();
                                    if old == new {
                                        self.companion.say(Mood::Happy, "Looks fine to me as it is.");
                                    } else {
                                        let why = if why.is_empty() { "I'd change this.".to_string() } else { why };
                                        self.companion.mood = mood;
                                        self.companion.mood_until = None;
                                        self.companion.bubble = Some(crate::companion::Bubble {
                                            text: format!("{why} (lines {a}–{b})"),
                                            until: None,
                                        });
                                        self.companion.fix.proposal =
                                            Some(Fix { path: req.path, first: a - 1, last: b - 1, old, new, why });
                                    }
                                }
                                None => {
                                    let why = if why.is_empty() { "Nothing I'd change here.".to_string() } else { why };
                                    self.companion.say(mood, why);
                                }
                            }
                        }
                        Err(e) => self.companion.say(Mood::Worried, format!("I couldn't think: {e}")),
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.companion.fix.pending = None;
                }
            }
        }

        let Some(act) = self.companion.fix.act.take() else { return };
        ctx.request_repaint();
        // You took the keyboard or clicked: he finishes at once.
        let hurry = ctx.input(|i| {
            i.pointer.any_pressed()
                || i.events.iter().any(|e| matches!(e, egui::Event::Key { pressed: true, .. } | egui::Event::Text(_)))
        });
        let next = match act {
            Act::Flying { fix, from, at } => {
                if hurry || at.elapsed() >= FLIGHT + LOOK {
                    match self.cody_erase(&fix) {
                        Some(text) => {
                            let typing = Act::Typing { text, typed: 0, at: Instant::now() };
                            if hurry {
                                self.cody_type(typing, true)
                            } else {
                                Some(typing)
                            }
                        }
                        None => {
                            self.companion.say(Mood::Worried, "The code changed under my feet: I left it alone.");
                            Some(Act::Returning { from: self.companion.fix.drawn.unwrap_or(from), at: Instant::now() })
                        }
                    }
                } else {
                    Some(Act::Flying { fix, from, at })
                }
            }
            typing @ Act::Typing { .. } => self.cody_type(typing, hurry),
            Act::Returning { from, at } => (at.elapsed() < FLIGHT).then_some(Act::Returning { from, at }),
        };
        self.companion.fix.act = next;
    }

    /// The old lines go (the start of his one undo step); the text to type.
    fn cody_erase(&mut self, fix: &Fix) -> Option<String> {
        let doc = self.docs.get_mut(self.active)?;
        if doc.buffer.path() != Some(fix.path.as_path()) || !lines_match(doc, fix) {
            return None;
        }
        let start = Position::new(fix.first, 0);
        let end = Position::new(fix.last, doc.buffer.line_len(fix.last));
        doc.buffer.begin_undo_group();
        doc.buffer.replace_range(start, end, "");
        doc.scroll_to_cursor = true;
        Some(fix.new.join("\n"))
    }

    /// A few more characters typed (all of them when `all`).
    fn cody_type(&mut self, act: Act, all: bool) -> Option<Act> {
        let Act::Typing { text, typed, at } = act else { return Some(act) };
        let total = text.chars().count();
        // Quick enough to watch, never more than about three seconds.
        let per_sec = (total as f32 / 3.0).max(40.0);
        let want = if all { total } else { ((at.elapsed().as_secs_f32() * per_sec) as usize).min(total) };
        if want > typed {
            let chunk: String = text.chars().skip(typed).take(want - typed).collect();
            if let Some(doc) = self.docs.get_mut(self.active) {
                let at = doc.buffer.cursor.head();
                doc.buffer.replace_range(at, at, &chunk);
                doc.scroll_to_cursor = true;
            }
        }
        if want < total {
            return Some(Act::Typing { text, typed: want, at });
        }
        if let Some(doc) = self.docs.get_mut(self.active) {
            doc.buffer.end_undo_group();
        }
        self.companion.say(Mood::Proud, "Done! One undo puts it back if you'd rather not.");
        let from = self.companion.fix.drawn.unwrap_or(Pos2::ZERO);
        Some(Act::Returning { from, at: Instant::now() })
    }
}

fn lines_match(doc: &crate::document::Document, fix: &Fix) -> bool {
    fix.last < doc.buffer.line_count() && (fix.first..=fix.last).map(|l| doc.buffer.line(l)).eq(fix.old.iter().cloned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_proposal_is_read_within_the_lines_shown() {
        let reply = "worried: Total ignores the quantity, so I multiply.\nREPLACE 12-13\n    for _, it := range c.Items {\n        t += it.Price * it.Quantity\nEND\n";
        let (mood, why, edit) = parse_fix(reply, 9, 10);
        assert_eq!(mood, Mood::Worried);
        assert_eq!(why, "Total ignores the quantity, so I multiply.");
        let (a, b, new) = edit.unwrap();
        assert_eq!((a, b), (12, 13));
        assert_eq!(new, vec!["    for _, it := range c.Items {", "        t += it.Price * it.Quantity"]);
        // Fences around it are fine.
        let fenced = "happy: tidier\n```\nREPLACE 10-10\nx := 1\nEND\n```";
        assert_eq!(parse_fix(fenced, 9, 10).2, Some((10, 10, vec!["x := 1".to_string()])));
        // Lines he wasn't shown, or a range backwards: nothing to do.
        assert_eq!(parse_fix("happy: x\nREPLACE 30-31\ny\nEND", 9, 10).2, None);
        assert_eq!(parse_fix("happy: x\nREPLACE 12-11\ny\nEND", 9, 10).2, None);
        // Nothing to change.
        let (mood, why, edit) = parse_fix("happy: It's fine as it is.", 0, 5);
        assert_eq!((mood, why.as_str(), edit), (Mood::Happy, "It's fine as it is.", None));
    }

    #[test]
    fn the_prompt_numbers_the_lines() {
        let lines = vec!["func Total() int {".to_string(), "  return 0".to_string(), "}".to_string()];
        let p = fix_prompt("api/cart.go", "go", 33, &lines, &["line 35: missing return".into()], "", &Voice::speaking("English"));
        assert!(p.contains("   34| func Total() int {") && p.contains("   36| }"), "{p}");
        assert!(p.contains("line 35: missing return") && p.contains("REPLACE <first line>-<last line>"));
        assert!(p.contains("Fix what is wrong"));
    }

    #[test]
    fn he_flies_to_the_cursor_and_back() {
        let mut s = FixState::default();
        let (home, caret) = (Pos2::new(900.0, 600.0), Pos2::new(300.0, 200.0));
        assert_eq!(s.position(home, caret, 56.0), None);
        let fix = Fix { path: "a".into(), first: 0, last: 0, old: vec![], new: vec![], why: String::new() };
        s.act = Some(Act::Flying { fix, from: home, at: Instant::now() - FLIGHT });
        // Arrived: beside the cursor, above the line.
        assert_eq!(s.position(home, caret, 56.0), Some(Pos2::new(314.0, 138.0)));
        s.act = Some(Act::Returning { from: Pos2::new(314.0, 138.0), at: Instant::now() - FLIGHT });
        assert_eq!(s.position(home, caret, 56.0), Some(home));
    }
}
