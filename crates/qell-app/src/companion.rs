//! Cody: a small round companion with a face, who floats over the window,
//! reacts to what happens (tests, errors, commits) and — through the LLM
//! you configured — comments on your code, jokes, and answers questions.
//!
//! Off by default. The face is all local. The LLM is asked only at moments
//! (a save, a test run, a commit), at most once every few minutes, or when
//! you ask; in quiet mode, only when you ask. Never on a timer.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

/// `[companion]`
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CompanionConfig {
    /// Show Cody.
    pub enabled: bool,
    /// Cody speaks only when asked (the face still reacts).
    pub quiet: bool,
    /// At most one unprompted remark in this many minutes.
    pub every_minutes: u64,
    /// The LLM command Cody talks through (prompt on stdin, answer on
    /// stdout). Empty: the daily log's (`[journal] command`, else its API key).
    pub command: String,
    /// The language Cody speaks (English, French, …).
    pub language: String,
    /// How much he jokes: calm, balanced or playful.
    pub humor: Humor,
    /// Anything else about how he talks, in your words ("blunt",
    /// "a pirate"…). Empty: his own way.
    pub style: String,
    /// The model, when he talks through the daily log's API key (empty:
    /// the daily log's). A `command` names its own (`claude -p --model haiku`).
    pub model: String,
    /// He may remark on the commands you run in Qell's terminals (needs
    /// the daily log's shell integration).
    pub commands: bool,
}

impl Default for CompanionConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            quiet: false,
            every_minutes: 5,
            command: String::new(),
            language: "English".into(),
            humor: Humor::Balanced,
            style: String::new(),
            model: String::new(),
            commands: true,
        }
    }
}

/// How much Cody jokes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Humor {
    /// Gentle and understated: a useful word before a joke.
    Calm,
    /// Advice and humour in balance (as he always was).
    #[default]
    Balanced,
    /// Playful and mischievous: puns, light teasing.
    Playful,
}

impl Humor {
    pub const ALL: [Humor; 3] = [Humor::Calm, Humor::Balanced, Humor::Playful];

    pub fn label(self) -> &'static str {
        match self {
            Humor::Calm => "Calm",
            Humor::Balanced => "Balanced",
            Humor::Playful => "Playful",
        }
    }
}

/// How Cody talks: the part of every prompt that is his personality.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Voice {
    pub language: String,
    pub humor: Humor,
    pub style: String,
}

impl Voice {
    pub fn of(c: &CompanionConfig) -> Self {
        Self { language: c.language.clone(), humor: c.humor, style: c.style.clone() }
    }

    /// His usual voice, in `language`.
    #[cfg(test)]
    pub fn speaking(language: &str) -> Self {
        Self { language: language.into(), humor: Humor::Balanced, style: String::new() }
    }

    /// Who he is and how he speaks, to start a prompt with.
    pub(crate) fn persona(&self) -> String {
        let who = "You are Cody, a small round kawaii companion who floats in a corner of Qell, a code editor, \
and you know programming well.";
        let how = match self.humor {
            Humor::Calm => "You are calm and kind, with a gentle, understated humour: a useful word comes before a joke.",
            Humor::Balanced => "You are warm, playful and a little cheeky, never mean.",
            Humor::Playful => "You are playful and mischievous: you love puns and light teasing, never mean.",
        };
        let language = if self.language.trim().is_empty() { "English" } else { self.language.trim() };
        let style = self.style.trim();
        let style = if style.is_empty() { String::new() } else { format!(" How you talk: {style}.") };
        format!("{who} {how}{style} Answer in {language}.")
    }
}

/// What Cody's face shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mood {
    #[default]
    Neutral,
    Happy,
    Proud,
    Worried,
    Surprised,
    Thinking,
    Cheeky,
    Sleepy,
}

impl Mood {
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s.trim().to_ascii_lowercase().as_str() {
            "neutral" => Self::Neutral,
            "happy" => Self::Happy,
            "proud" => Self::Proud,
            "worried" => Self::Worried,
            "surprised" => Self::Surprised,
            "thinking" => Self::Thinking,
            "cheeky" => Self::Cheeky,
            "sleepy" => Self::Sleepy,
            _ => return None,
        })
    }
}

/// Something that happened in the editor that Cody may react to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Happening {
    Saved(PathBuf),
    Tests {
        ok: bool,
        passed: usize,
        failed: usize,
        failures: Vec<String>,
    },
    Committed(String),
    /// A command finished in one of Qell's terminals.
    Ran {
        line: String,
        status: i32,
        secs: i64,
        dir: PathBuf,
    },
}

impl Happening {
    /// The face it puts on at once, without any LLM.
    pub fn mood(&self) -> Option<Mood> {
        match self {
            Happening::Saved(_) => None,
            Happening::Tests { ok: true, .. } => Some(Mood::Happy),
            Happening::Tests { ok: false, .. } => Some(Mood::Worried),
            Happening::Committed(_) => Some(Mood::Proud),
            Happening::Ran { status, secs, .. } => match (*status, *secs) {
                (0, s) if s >= 30 => Some(Mood::Happy),
                (0, _) => None,
                // Ctrl+C (130) is your choice, not bad news.
                (130, _) => None,
                _ => Some(Mood::Worried),
            },
        }
    }

    /// Which is most worth a remark: failing tests, a failed command, a
    /// commit, passing tests or a command, then a save.
    fn weight(&self) -> u8 {
        match self {
            Happening::Tests { ok: false, .. } => 5,
            Happening::Ran { status, .. } if *status != 0 && *status != 130 => 4,
            Happening::Committed(_) => 3,
            Happening::Tests { ok: true, .. } => 2,
            Happening::Ran { .. } => 1,
            Happening::Saved(_) => 0,
        }
    }
}

/// The code in front of the user, for the prompt.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Code {
    pub file: String,
    pub language: String,
    pub first_line: usize,
    pub text: String,
}

/// Files whose content is never sent to the LLM.
pub fn is_private(path: &Path) -> bool {
    let name = path.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    name.starts_with(".env")
        || name.starts_with("id_rsa")
        || name.starts_with("id_ed25519")
        || name.contains("secret")
        || name.contains("credential")
        || [".pem", ".key", ".p12", ".pfx", ".tfvars", ".tfstate", ".kubeconfig"].iter().any(|e| name.ends_with(e))
}

const FORMAT: &str = "Reply with exactly one line, `<mood>: <text>`, where <mood> is one of happy, proud, worried, \
surprised, thinking, cheeky, sleepy. Plain text: no Markdown, no quotes, no emoji.";

fn code_block(code: Option<&Code>) -> String {
    match code {
        Some(c) if !c.text.trim().is_empty() => {
            format!(
                "\n\nThe code in front of them ({}, {}, from line {}):\n```\n{}\n```",
                c.file, c.language, c.first_line, c.text
            )
        }
        _ => String::new(),
    }
}

/// The prompt for an unprompted remark.
pub fn remark_prompt(what: &Happening, code: Option<&Code>, voice: &Voice) -> String {
    let moment = match what {
        Happening::Saved(_) => "The user just saved the file below. Make ONE short remark about this code: a real \
            observation (a bug risk, something neat, a name that could be better) or a light joke about it."
            .to_string(),
        Happening::Tests { ok: true, passed, .. } => {
            format!("The user's tests just passed ({passed} passed). Celebrate in ONE short line; a joke is welcome.")
        }
        Happening::Tests { failed, failures, .. } => format!(
            "The user's tests just failed ({failed} failed){}. In ONE short line, encourage them, with a hint if you see the cause.",
            if failures.is_empty() { String::new() } else { format!(":\n{}", failures.join("\n")) }
        ),
        Happening::Ran { line, status, secs, dir } => {
            let how = match *status {
                0 => format!("It succeeded after {secs}s."),
                130 => format!("They interrupted it after {secs}s."),
                n => format!("It failed with exit status {n} after {secs}s."),
            };
            format!(
                "The user just ran this command in the terminal, in {}:\n{line}\n{how} Make ONE short remark: a useful tip \
                 (a shorter flag, a safer or faster way, the likely cause if it failed) or a light joke about it.",
                dir.display()
            )
        }
        Happening::Committed(summary) => {
            format!("The user just made a git commit: \"{summary}\". React in ONE short line; teasing the message kindly is fine.")
        }
    };
    format!(
        "{}\n{FORMAT}\n\n{moment} At most 25 words. If nothing is worth saying, reply `happy:` with nothing after.{}",
        voice.persona(),
        code_block(code)
    )
}

/// A question typed in the terminal: `cody <question>`, maybe with
/// something piped in.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TerminalAsk {
    /// The terminal's folder.
    pub dir: PathBuf,
    pub question: String,
    /// What was piped into `cody` (a plan, a log, an error…).
    pub input: String,
    /// Files the question names, as (path shown, first lines).
    pub files: Vec<(String, String)>,
}

/// Write an answer where the waiting `cody` finds it, whole or not at all.
fn write_answer(path: &Path, text: &str) {
    let tmp = path.with_extension("answer-tmp");
    let mut text = text.trim_end().to_string();
    text.push('\n');
    if std::fs::write(&tmp, text).is_ok() {
        let _ = std::fs::rename(&tmp, path);
    }
}

/// Read `<id>.ask` (the folder, then the question) and `<id>.input`.
pub fn read_terminal_ask(ask: &Path) -> Option<TerminalAsk> {
    let text = std::fs::read_to_string(ask).ok()?;
    let (dir, question) = text.split_once('\n').unwrap_or((text.as_str(), ""));
    let dir = PathBuf::from(dir.trim());
    let input_path = ask.with_extension("input");
    let input = std::fs::read(&input_path).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
    let files = named_files(&dir, question);
    Some(TerminalAsk { dir, question: question.trim().to_string(), input, files })
}

/// Files a question names (`cody what does api/cart.go do?`), relative to
/// the terminal's folder: up to three, their first 300 lines, none private.
pub fn named_files(dir: &Path, question: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for word in question.split_whitespace() {
        let word = word.trim_matches(|c: char| matches!(c, '?' | '!' | ',' | ';' | ':' | '"' | '\'' | '`' | '(' | ')'));
        if word.is_empty() || out.len() == 3 {
            continue;
        }
        let path = if Path::new(word).is_absolute() { PathBuf::from(word) } else { dir.join(word) };
        if !path.is_file() || is_private(&path) || out.iter().any(|(w, _): &(String, String)| w == word) {
            continue;
        }
        let Ok(bytes) = std::fs::read(&path) else { continue };
        if bytes.len() > 2_000_000 || bytes.contains(&0) {
            continue;
        }
        let text: Vec<&str> = std::str::from_utf8(&bytes).unwrap_or("").lines().take(300).collect();
        out.push((word.to_string(), text.join("\n")));
    }
    out
}

/// The prompt for a question from the terminal: longer answers than his
/// bubble's, since the terminal shows them whole.
pub fn terminal_prompt(ask: &TerminalAsk, code: Option<&Code>, voice: &Voice) -> String {
    let q = if ask.question.is_empty() { "What do you make of this?" } else { ask.question.as_str() };
    let mut context = format!("\n\nThey asked from a terminal, in {}.", ask.dir.display());
    if !ask.input.trim().is_empty() {
        let input: String = ask.input.chars().take(30_000).collect();
        context.push_str(&format!("\n\nWhat they piped to you:\n```\n{}\n```", input.trim_end()));
    }
    for (name, text) in &ask.files {
        context.push_str(&format!("\n\nThe file {name}:\n```\n{text}\n```"));
    }
    context.push_str(&code_block(code));
    format!(
        "{}\nStart your reply with `<mood>:` where <mood> is one of happy, proud, worried, surprised, thinking, cheeky, sleepy; \
         then answer. Plain text for a terminal: no Markdown headings or bold, short lines; a command or a bit of code on a line of its own is fine.\n\n\
         The user asks you: {q}\nAnswer helpfully in your own voice, in at most 150 words.{context}",
        voice.persona()
    )
}

/// A reply of several lines: its mood, and the text without it.
pub fn parse_long_reply(reply: &str) -> (Mood, String) {
    let reply = reply.trim();
    let (first, rest) = reply.split_once('\n').unwrap_or((reply, ""));
    let (mood, first) = match first.split_once(':') {
        Some((m, after)) => match Mood::parse(m.trim_matches(['`', '*', '<', '>', ' '])) {
            Some(mood) => (mood, after.trim()),
            None => (Mood::Happy, first),
        },
        None => (Mood::Happy, first),
    };
    let text = if rest.is_empty() {
        first.to_string()
    } else if first.is_empty() {
        rest.trim().to_string()
    } else {
        format!("{first}\n{rest}")
    };
    (mood, text)
}

/// The prompt for a question the user typed (empty: "what do you think?").
pub fn ask_prompt(question: &str, code: Option<&Code>, voice: &Voice) -> String {
    let q = if question.trim().is_empty() { "What do you think of this code?" } else { question.trim() };
    format!(
        "{}\n{FORMAT}\n\nThe user asks you: {q}\nAnswer helpfully, in at most 60 words, in your own voice.{}",
        voice.persona(),
        code_block(code)
    )
}

/// Read the LLM's answer: (mood, text). A missing or unknown mood is
/// happy; Markdown emphasis and wrapping quotes are dropped.
pub fn parse_reply(reply: &str) -> (Mood, String) {
    let line = reply.lines().map(str::trim).find(|l| !l.is_empty() && !l.starts_with("```")).unwrap_or("");
    let (mood, text) = match line.split_once(':') {
        Some((m, rest)) => match Mood::parse(m.trim_matches(['`', '*', '<', '>', ' '])) {
            Some(mood) => (mood, rest),
            None => (Mood::Happy, line),
        },
        None => (Mood::Happy, line),
    };
    let text = text.replace("**", "").replace('`', "");
    (mood, text.trim().trim_matches('"').trim().to_string())
}

/// Whether an unprompted remark is allowed now.
pub fn may_speak(last: Option<Instant>, now: Instant, every_minutes: u64) -> bool {
    last.is_none_or(|l| now.duration_since(l) >= Duration::from_secs(every_minutes.max(1) * 60))
}

/// How long a bubble stays: long enough to read it.
pub fn reading_time(text: &str) -> Duration {
    Duration::from_millis(5000 + 70 * text.chars().count() as u64).min(Duration::from_secs(40))
}

pub struct Bubble {
    pub text: String,
    /// `None`: until clicked away.
    pub until: Option<Instant>,
}

/// Cody's state.
#[derive(Default)]
pub struct Companion {
    /// Where Cody floats (top-left of the body); `None`: bottom right.
    pub pos: Option<egui::Pos2>,
    pub mood: Mood,
    /// The mood goes back to neutral then.
    pub mood_until: Option<Instant>,
    pub bubble: Option<Bubble>,
    /// The question being typed.
    pub input: Option<String>,
    pub focus_input: bool,
    /// The question box has the keyboard.
    pub typing: bool,
    last_spoke: Option<Instant>,
    pending: Option<Receiver<Result<String, String>>>,
    /// Noted from places that only have `&self`.
    happenings: RefCell<Vec<Happening>>,
    last_errors: usize,
    /// How much of the terminals' command record has been seen, and when
    /// it was last looked at.
    commands_seen: Option<u64>,
    commands_at: Option<Instant>,
    /// Questions from the terminal (`cody …`) being answered, each with
    /// the file its answer goes to; and when the folder was last looked at.
    terminal_asks: Vec<(PathBuf, Receiver<Result<String, String>>)>,
    /// A change he proposes, and doing it (see `codyfix`).
    pub fix: crate::codyfix::FixState,
    asks_at: Option<Instant>,
    /// The last key or click, for falling asleep.
    pub active_at: Option<Instant>,
    loaded: bool,
}

impl Companion {
    pub fn happened(&self, what: Happening) {
        self.happenings.borrow_mut().push(what);
    }

    pub fn thinking(&self) -> bool {
        self.pending.is_some() || self.fix.thinking()
    }

    pub fn feel(&mut self, mood: Mood, secs: u64) {
        self.mood = mood;
        self.mood_until = Some(Instant::now() + Duration::from_secs(secs));
    }

    pub fn say(&mut self, mood: Mood, text: impl Into<String>) {
        let text = text.into();
        let stay = reading_time(&text);
        self.mood = mood;
        self.mood_until = Some(Instant::now() + stay);
        self.bubble = Some(Bubble { until: Some(Instant::now() + stay), text });
    }
}

/// The commands added to the record since it was `seen` bytes long, and
/// its length now. The first look (`None`) only takes the length.
pub fn new_commands(path: &Path, seen: Option<u64>) -> (Vec<crate::activity::Command>, u64) {
    use std::io::{Read, Seek, SeekFrom};
    let len = std::fs::metadata(path).map_or(0, |m| m.len());
    let Some(seen) = seen.filter(|s| *s < len) else { return (Vec::new(), len) };
    let mut text = String::new();
    let read = std::fs::File::open(path).and_then(|mut f| {
        f.seek(SeekFrom::Start(seen))?;
        f.take(64 * 1024).read_to_string(&mut text)
    });
    if read.is_err() {
        return (Vec::new(), len);
    }
    (crate::activity::parse_commands(&text), len)
}

/// The command of a batch worth a remark: the last one that isn't `ls`,
/// `cd` and the like.
pub fn notable(commands: &[crate::activity::Command]) -> Option<Happening> {
    let c = commands.iter().rev().find(|c| !crate::journal::trivial(&c.line))?;
    Some(Happening::Ran { line: c.line.clone(), status: c.status, secs: (c.end - c.start).max(0), dir: c.dir.clone() })
}

fn pos_file() -> PathBuf {
    crate::recovery::data().join("companion.json")
}

impl crate::app::QellApp {
    /// The LLM Cody talks through: (command) or (api key, model).
    pub(crate) fn companion_llm(&self) -> Option<Result<String, (String, String)>> {
        let own = self.config.companion.command.trim();
        if !own.is_empty() {
            return Some(Ok(own.to_string()));
        }
        let j = &self.config.journal;
        if !j.command.trim().is_empty() {
            return Some(Ok(j.command.trim().to_string()));
        }
        let model = self.config.companion.model.trim();
        let model = if model.is_empty() { j.model.clone() } else { model.to_string() };
        crate::journal::api_key(j).map(|k| Err((k, model)))
    }

    /// Up to 80 lines around the cursor (or the selection) of the active file.
    fn companion_code(&self) -> Option<Code> {
        let doc = self.docs.get(self.active)?;
        let path = doc.buffer.path().filter(|_| doc.agent.is_none() && doc.media.is_none())?;
        if is_private(path) {
            return None;
        }
        let (s, e) = doc.buffer.cursor.selection.ordered();
        let (first, last) = if s.line != e.line {
            (s.line, e.line.min(s.line + 120))
        } else {
            (s.line.saturating_sub(40), (s.line + 40).min(doc.buffer.line_count().saturating_sub(1)))
        };
        let text: Vec<String> = (first..=last).map(|l| doc.buffer.line(l)).collect();
        Some(Code {
            file: self.relative_path(path),
            language: doc.buffer.language().unwrap_or("text").to_string(),
            first_line: first + 1,
            text: text.join("\n"),
        })
    }

    fn companion_send(&mut self, prompt: String) -> bool {
        let Some(llm) = self.companion_llm() else { return false };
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
        self.companion.pending = Some(rx);
        self.companion.mood = Mood::Thinking;
        self.companion.mood_until = None;
        true
    }

    /// Questions typed in the terminal (`cody …`, a shell function of
    /// Qell's terminals): claimed (renamed, so one window answers each),
    /// sent with what they show him, and answered in the terminal — and in
    /// his bubble when he's out. Looked for twice a second; old leftovers
    /// (a question abandoned with Ctrl+C) are swept.
    pub fn poll_terminal_asks(&mut self) {
        // Answers that came.
        let mut done = Vec::new();
        for (i, (answer, rx)) in self.companion.terminal_asks.iter().enumerate() {
            match rx.try_recv() {
                Ok(result) => done.push((i, answer.clone(), Some(result))),
                Err(std::sync::mpsc::TryRecvError::Disconnected) => done.push((i, answer.clone(), None)),
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }
        for (i, answer, result) in done.into_iter().rev() {
            self.companion.terminal_asks.remove(i);
            let text = match result {
                Some(Ok(reply)) => {
                    let (mood, text) = parse_long_reply(&reply);
                    if self.config.companion.enabled {
                        let short: String = text.chars().take(400).collect();
                        let short = if short.len() < text.len() { format!("{short}…") } else { short };
                        self.companion.say(mood, short);
                    }
                    text
                }
                Some(Err(e)) => format!("cody: {e}"),
                None => "cody: no answer".into(),
            };
            write_answer(&answer, &text);
        }

        let now = Instant::now();
        if self.companion.asks_at.is_some_and(|t| now.duration_since(t) < Duration::from_millis(500)) {
            return;
        }
        self.companion.asks_at = Some(now);
        let dir = crate::activity::cody_dir();
        let Ok(entries) = std::fs::read_dir(&dir) else { return };
        for e in entries.flatten() {
            let path = e.path();
            let ext = path.extension().and_then(|x| x.to_str()).unwrap_or("");
            if ext != "ask" {
                // Left behind: a question abandoned, an answer never read.
                let old = e.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok());
                if old.is_some_and(|age| age > Duration::from_secs(600)) {
                    let _ = std::fs::remove_file(&path);
                }
                continue;
            }
            // Ours alone: another window may be looking too.
            let claimed = path.with_extension("asked");
            if std::fs::rename(&path, &claimed).is_err() {
                continue;
            }
            let Some(ask) = read_terminal_ask(&claimed) else { continue };
            let answer = path.with_extension("answer");
            let Some(llm) = self.companion_llm() else {
                write_answer(
                    &answer,
                    "cody: I have no LLM to think with. Set one in Settings → Cody (LLM Command), e.g. claude -p or ollama run llama3.1.",
                );
                continue;
            };
            let prompt = terminal_prompt(&ask, self.companion_code().as_ref(), &Voice::of(&self.config.companion));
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
            self.companion.terminal_asks.push((answer, rx));
            if self.config.companion.enabled {
                self.companion.feel(Mood::Thinking, 60);
            }
        }
    }

    /// Ask Cody a question (empty: about the code in front of you).
    pub fn companion_ask(&mut self, question: &str) {
        if !self.config.companion.enabled {
            self.config.companion.enabled = true;
        }
        if self.companion.thinking() {
            return;
        }
        let prompt = ask_prompt(question, self.companion_code().as_ref(), &Voice::of(&self.config.companion));
        if !self.companion_send(prompt) {
            self.companion.bubble = Some(Bubble {
                text: "I'd love to chat, but I have no LLM to think with. Set one in the settings file:\n\n[companion]\ncommand = \"claude -p\"\n\nor \"ollama run llama3.1\", or any command that reads a prompt and prints an answer.".into(),
                until: None,
            });
            self.companion.feel(Mood::Worried, 8);
        }
    }

    /// Summon or dismiss Cody, and remember it.
    pub fn companion_toggle(&mut self) {
        self.config.companion.enabled = !self.config.companion.enabled;
        let _ = self.config.save();
        if self.config.companion.enabled {
            self.companion
                .say(Mood::Happy, "Hi, I'm Cody! Click me to ask something, drag me out of the way, right-click for more.");
        } else {
            self.companion.typing = false;
            self.companion.input = None;
        }
    }

    pub fn companion_quiet(&mut self) {
        self.config.companion.quiet = !self.config.companion.quiet;
        let _ = self.config.save();
        if self.config.companion.quiet {
            self.companion.say(Mood::Sleepy, "Quiet mode: I'll only speak when you ask.");
        } else {
            self.companion.say(Mood::Cheeky, "I'm allowed to comment again. You asked for it.");
        }
    }

    pub(crate) fn companion_moved(&self, pos: egui::Pos2) {
        let _ = std::fs::write(pos_file(), serde_json::json!({ "x": pos.x, "y": pos.y }).to_string());
    }

    /// Each frame: faces for what happened, maybe a remark, the LLM's answer.
    pub(crate) fn poll_companion(&mut self, ctx: &egui::Context) {
        let mut happenings: Vec<Happening> = std::mem::take(&mut *self.companion.happenings.borrow_mut());
        if !self.config.companion.enabled {
            self.companion.typing = false;
            self.companion.commands_seen = None;
            return;
        }
        let now = Instant::now();
        // Commands finished in Qell's terminals, as their hook records them:
        // a look at the record's size when a frame is drawn anyway, at most
        // once a second.
        let watch = self.config.companion.commands && self.config.journal.enabled && self.config.journal.shell_integration;
        if watch && self.companion.commands_at.is_none_or(|t| now.duration_since(t) >= Duration::from_secs(1)) {
            self.companion.commands_at = Some(now);
            let (new, len) = new_commands(&crate::activity::commands_path(), self.companion.commands_seen);
            self.companion.commands_seen = Some(len);
            // Every window reads the record; the one you're in speaks.
            if ctx.input(|i| i.focused) {
                happenings.extend(notable(&new));
            }
        }
        if !self.companion.loaded {
            self.companion.loaded = true;
            if let Ok(v) =
                std::fs::read_to_string(pos_file()).map(|s| serde_json::from_str::<serde_json::Value>(&s).unwrap_or_default())
            {
                if let (Some(x), Some(y)) = (v["x"].as_f64(), v["y"].as_f64()) {
                    self.companion.pos = Some(egui::pos2(x as f32, y as f32));
                }
            }
        }
        // Awake while you type or click; asleep after three quiet minutes.
        if ctx.input(|i| !i.events.is_empty() || i.pointer.any_down()) {
            if self.companion.mood == Mood::Sleepy && self.companion.mood_until.is_none() {
                self.companion.feel(Mood::Surprised, 2);
            }
            self.companion.active_at = Some(now);
        }
        // The answer.
        if let Some(rx) = &self.companion.pending {
            if let Ok(result) = rx.try_recv() {
                self.companion.pending = None;
                match result {
                    Ok(reply) => {
                        let (mood, text) = parse_reply(&reply);
                        if text.is_empty() {
                            self.companion.feel(mood, 4);
                        } else {
                            self.companion.say(mood, text);
                        }
                    }
                    Err(e) => {
                        log::warn!("Cody's LLM: {e}");
                        self.companion.say(Mood::Worried, format!("My thinking failed: {e}"));
                    }
                }
            }
        }
        // Errors in the file in front of you: a face, no words.
        let errors =
            self.docs.get(self.active).and_then(|d| d.buffer.path()).and_then(|p| self.errors.get(p)).map_or(0, Vec::len);
        if !self.companion.thinking() {
            if errors > 0 && self.companion.last_errors == 0 {
                self.companion.feel(Mood::Worried, 6);
            } else if errors == 0 && self.companion.last_errors > 0 {
                self.companion.feel(Mood::Happy, 4);
            }
        }
        self.companion.last_errors = errors;
        // What happened: a face at once, and maybe a remark.
        if let Some(top) = happenings.iter().max_by_key(|h| h.weight()) {
            if let (Some(mood), false) = (top.mood(), self.companion.thinking()) {
                self.companion.feel(mood, 6);
            }
            let speak = !self.config.companion.quiet
                && !self.companion.thinking()
                && self.companion.input.is_none()
                && may_speak(self.companion.last_spoke, now, self.config.companion.every_minutes);
            if speak {
                let code = match top {
                    Happening::Saved(p) if is_private(p) => None,
                    Happening::Saved(_) => self.companion_code(),
                    Happening::Tests { ok: false, .. } => self.companion_code(),
                    // A command speaks for itself.
                    _ => None,
                };
                // A save of a file that can't be shown isn't worth a call.
                let worth = !matches!(top, Happening::Saved(_)) || code.is_some();
                if worth && self.companion_send(remark_prompt(top, code.as_ref(), &Voice::of(&self.config.companion))) {
                    self.companion.last_spoke = Some(now);
                    // The file has errors: his bubble offers to fix them.
                    let errors = self.docs.get(self.active).is_some_and(|d| {
                        d.diagnostics.iter().any(|x| x.severity == Some(qell_lsp::lsp_types::DiagnosticSeverity::ERROR))
                    });
                    self.companion.fix.offer = errors && matches!(top, Happening::Saved(_) | Happening::Tests { ok: false, .. });
                }
            }
        }
        // Moods and bubbles pass.
        if self.companion.mood_until.is_some_and(|t| now >= t) {
            self.companion.mood_until = None;
            self.companion.mood = Mood::Neutral;
        }
        if self.companion.bubble.as_ref().is_some_and(|b| b.until.is_some_and(|t| now >= t)) {
            self.companion.bubble = None;
        }
        let idle = self.companion.active_at.is_some_and(|t| now.duration_since(t) > Duration::from_secs(180));
        if idle && self.companion.mood == Mood::Neutral && !self.companion.thinking() {
            self.companion.mood = Mood::Sleepy;
        }
        // Wake the UI for the next change, not every frame.
        let next = [self.companion.mood_until, self.companion.bubble.as_ref().and_then(|b| b.until)].into_iter().flatten().min();
        if let Some(t) = next {
            ctx.request_repaint_after(t.saturating_duration_since(now) + Duration::from_millis(20));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_mood_and_the_words() {
        assert_eq!(
            parse_reply("cheeky: Nice loop. Shame about the name."),
            (Mood::Cheeky, "Nice loop. Shame about the name.".into())
        );
        assert_eq!(parse_reply("\n`worried`: **Careful**, that `nil` \n"), (Mood::Worried, "Careful, that nil".into()));
        assert_eq!(parse_reply("happy:"), (Mood::Happy, String::new()));
        // No mood, or a colon that isn't one.
        assert_eq!(parse_reply("Just words"), (Mood::Happy, "Just words".into()));
        assert_eq!(parse_reply("Note: tests pass"), (Mood::Happy, "Note: tests pass".into()));
        assert_eq!(parse_reply("PROUD: \"Shipped!\""), (Mood::Proud, "Shipped!".into()));
    }

    #[test]
    fn speaks_at_most_once_in_a_while() {
        let now = Instant::now();
        assert!(may_speak(None, now, 5));
        assert!(!may_speak(Some(now - Duration::from_secs(120)), now, 5));
        assert!(may_speak(Some(now - Duration::from_secs(301)), now, 5));
        // Zero means one minute, not "always".
        assert!(!may_speak(Some(now - Duration::from_secs(30)), now, 0));
    }

    #[test]
    fn secrets_are_not_shown() {
        for f in [".env", ".env.local", "prod.tfvars", "terraform.tfstate", "id_rsa", "server.pem", "aws-credentials.json"] {
            assert!(is_private(Path::new(f)), "{f}");
        }
        for f in ["main.go", "environment.rs", "keys.md"] {
            assert!(!is_private(Path::new(f)), "{f}");
        }
    }

    #[test]
    fn prompts_carry_the_moment_and_the_code() {
        let code = Code { file: "api/cart.go".into(), language: "go".into(), first_line: 30, text: "total := 0".into() };
        let p = remark_prompt(&Happening::Saved("api/cart.go".into()), Some(&code), &Voice::speaking("French"));
        assert!(p.contains("Answer in French") && p.contains("api/cart.go, go, from line 30") && p.contains("total := 0"));
        let p = remark_prompt(
            &Happening::Tests { ok: false, passed: 2, failed: 1, failures: vec!["TestTotal: got 4, want 2".into()] },
            None,
            &Voice::speaking("English"),
        );
        assert!(p.contains("1 failed") && p.contains("TestTotal: got 4, want 2") && !p.contains("```"));
        assert!(remark_prompt(&Happening::Committed("fix(api): totals".into()), None, &Voice::speaking("English"))
            .contains("fix(api): totals"));
        assert!(ask_prompt("  ", Some(&code), &Voice::speaking("English")).contains("What do you think of this code?"));
        assert!(ask_prompt("why nil?", None, &Voice::speaking("English")).contains("The user asks you: why nil?"));
    }

    #[test]
    fn sees_the_commands_run_since_the_last_look() {
        let dir = std::env::temp_dir().join(format!("qell-cody-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("commands.tsv");
        std::fs::write(&file, "100\t101\t0\t/w\tgit status\n").unwrap();
        // The first look only takes the length: old commands aren't news.
        let (new, seen) = new_commands(&file, None);
        assert!(new.is_empty() && seen > 0);
        let more = "200\t260\t1\t/w/infra\tterraform plan -var token=abc\n261\t261\t0\t/w/infra\tls -la\n";
        std::fs::write(&file, format!("100\t101\t0\t/w\tgit status\n{more}")).unwrap();
        let (new, seen2) = new_commands(&file, Some(seen));
        assert_eq!(new.len(), 2);
        assert!(seen2 > seen);
        // The `ls` after it is skipped; the secret is masked.
        let Some(Happening::Ran { line, status, secs, dir: d }) = notable(&new) else { panic!() };
        assert_eq!((status, secs, d.as_path()), (1, 60, Path::new("/w/infra")));
        assert!(line.starts_with("terraform plan") && !line.contains("abc"), "{line}");
        assert_eq!(new_commands(&file, Some(seen2)).0.len(), 0);
        assert_eq!(notable(&new[1..]), None);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn commands_get_a_face_and_a_prompt() {
        let ran = |status, secs| Happening::Ran { line: "terraform plan".into(), status, secs, dir: "/w/infra".into() };
        assert_eq!(ran(1, 3).mood(), Some(Mood::Worried));
        assert_eq!(ran(0, 2).mood(), None);
        assert_eq!(ran(0, 90).mood(), Some(Mood::Happy));
        assert_eq!(ran(130, 9).mood(), None);
        let p = remark_prompt(&ran(1, 3), None, &Voice::speaking("French"));
        assert!(p.contains("terraform plan") && p.contains("/w/infra") && p.contains("exit status 1"), "{p}");
        assert!(remark_prompt(&ran(130, 9), None, &Voice::speaking("English")).contains("interrupted"));
        // A failed command outranks a commit; a fine one doesn't.
        assert!(ran(1, 3).weight() > Happening::Committed("x".into()).weight());
        assert!(ran(0, 3).weight() < Happening::Committed("x".into()).weight());
    }

    #[test]
    fn a_question_from_the_terminal() {
        let dir = std::env::temp_dir().join(format!("qell-cody-ask-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("api")).unwrap();
        std::fs::write(dir.join("api/cart.go"), "package api\nfunc Total() int { return 0 }\n").unwrap();
        std::fs::write(dir.join(".env"), "TOKEN=x").unwrap();
        let ask = dir.join("1.2.ask");
        std::fs::write(&ask, format!("{}\nwhy is Total zero in api/cart.go? and .env?", dir.display())).unwrap();
        std::fs::write(dir.join("1.2.input"), "--- FAIL: TestTotal").unwrap();
        let a = read_terminal_ask(&ask).unwrap();
        assert_eq!(a.dir, dir);
        assert_eq!(a.question, "why is Total zero in api/cart.go? and .env?");
        assert_eq!(a.input, "--- FAIL: TestTotal");
        // The file it names is read; a private one isn't.
        assert_eq!(a.files.len(), 1, "{:?}", a.files);
        assert_eq!(a.files[0].0, "api/cart.go");
        let p = terminal_prompt(&a, None, &Voice::speaking("Français"));
        assert!(p.contains("--- FAIL: TestTotal") && p.contains("func Total()") && p.contains("Answer in Français"), "{p}");
        assert!(!p.contains("TOKEN=x"));
        // The answer is written whole, where the shell waits for it.
        write_answer(&ask.with_extension("answer"), "hi");
        assert_eq!(std::fs::read_to_string(dir.join("1.2.answer")).unwrap(), "hi\n");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn long_replies_keep_their_lines() {
        assert_eq!(parse_long_reply("cheeky: Try this:\ngo test ./...\n"), (Mood::Cheeky, "Try this:\ngo test ./...".into()));
        assert_eq!(parse_long_reply("worried:\nIt fails because…"), (Mood::Worried, "It fails because…".into()));
        assert_eq!(parse_long_reply("No mood here"), (Mood::Happy, "No mood here".into()));
    }

    #[test]
    fn his_voice_is_yours_to_set() {
        let calm = Voice { language: "Français".into(), humor: Humor::Calm, style: "tutoie l'utilisateur".into() };
        let p = ask_prompt("pourquoi ?", None, &calm);
        assert!(p.contains("Answer in Français") && p.contains("gentle") && p.contains("tutoie l'utilisateur"), "{p}");
        let playful = remark_prompt(
            &Happening::Committed("wip".into()),
            None,
            &Voice { humor: Humor::Playful, ..Voice::speaking("English") },
        );
        assert!(playful.contains("puns") && !playful.contains("How you talk"), "{playful}");
        // His usual voice, and an empty language falls back to English.
        assert!(ask_prompt("x", None, &Voice::speaking("")).contains("warm, playful and a little cheeky"));
        assert!(ask_prompt("x", None, &Voice::speaking("  ")).contains("Answer in English"));
        // The config reads and writes the new keys.
        let c: CompanionConfig = toml::from_str("humor = \"playful\"\nstyle = \"blunt\"\nmodel = \"claude-haiku-5-5\"").unwrap();
        assert_eq!(
            (c.humor, c.style.as_str(), c.model.as_str(), c.every_minutes),
            (Humor::Playful, "blunt", "claude-haiku-5-5", 5)
        );
    }

    #[test]
    fn the_worst_news_gets_the_remark() {
        let all = [
            Happening::Saved("a".into()),
            Happening::Tests { ok: true, passed: 3, failed: 0, failures: vec![] },
            Happening::Tests { ok: false, passed: 2, failed: 1, failures: vec![] },
            Happening::Committed("x".into()),
        ];
        assert!(matches!(all.iter().max_by_key(|h| h.weight()), Some(Happening::Tests { ok: false, .. })));
        assert_eq!(all[0].mood(), None);
        assert_eq!(all[3].mood(), Some(Mood::Proud));
        assert!(reading_time("short") < reading_time(&"long ".repeat(40)));
    }
}
