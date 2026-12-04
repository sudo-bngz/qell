//! The chat with a coding agent: in the sidebar, or as an editor tab.

use egui::{Color32, CursorIcon, FontId, Key, Modifiers, RichText};
use qell_acp::{Diff, ToolKind, ToolStatus};

use crate::agent::{Item, State, Tool};
use crate::app::QellApp;

/// A size of this view at the default font size, scaled to the editor's.
fn px(app: &QellApp, size: f32) -> f32 {
    size * app.font_size / 14.0
}

/// The sidebar's Agent view.
pub fn show_contents(app: &mut QellApp, ui: &mut egui::Ui) {
    let i = app.ensure_agent_session();
    let id = app.agents.sessions[i].id;
    chat(app, ui, id, false);
}

/// The active tab, when it is a session: draws it and returns true.
pub fn show_tab(app: &mut QellApp, ui: &mut egui::Ui) -> bool {
    let Some(id) = app.docs.get(app.active).and_then(|d| d.agent) else { return false };
    if app.agents.by_id(id).is_none() {
        ui.label(RichText::new("This session was closed.").color(app.palette.text_dim));
        return true;
    }
    egui::Frame::new().inner_margin(egui::Margin::symmetric(14, 8)).show(ui, |ui| {
        // Wide windows: keep the lines readable.
        let width = ui.available_width().min(px(app, 900.0));
        ui.allocate_ui(egui::vec2(width, ui.available_height()), |ui| chat(app, ui, id, true));
    });
    true
}

/// What the header and input ask the app to do, once the session's borrow ends.
enum Action {
    New,
    Pick,
    OpenTab,
    Close,
    Switch(usize),
    Send,
    Stop,
    Answer(String),
    OpenFile(String, Option<u64>),
}

fn chat(app: &mut QellApp, ui: &mut egui::Ui, id: u64, in_tab: bool) {
    let (dim, text, accent, error, border) =
        (app.palette.text_dim, app.palette.text, app.palette.accent, app.palette.error, app.palette.border);
    let (added, deleted, panel) = (app.palette.git.added, app.palette.git.deleted, app.palette.chrome_bg);
    let small = px(app, 11.0);
    let body = px(app, 13.0);
    let mono = FontId::monospace(px(app, 12.5));
    let root = app.root.clone();
    let labels: Vec<(u64, String)> = app.agents.sessions.iter().map(|s| (s.id, s.label())).collect();
    let mut action: Option<Action> = None;
    let mut typing = false;

    let Some(s) = app.agents.by_id(id) else { return };

    // ---- header -----------------------------------------------------------
    ui.horizontal(|ui| {
        let name = if s.info.name.is_empty() { s.agent_name.clone() } else { s.info.name.clone() };
        let title = match (in_tab, name.as_str()) {
            (false, "agent") => "AGENT".to_string(),
            (false, _) => format!("AGENT · {}", name.to_uppercase()),
            (true, _) => name.to_uppercase(),
        };
        ui.label(RichText::new(title).size(small).strong().color(dim));
        let (word, color) = match &s.state {
            State::Starting => ("starting…", dim),
            State::Ready => ("", dim),
            State::Working => ("working…", accent),
            State::Failed(_) => ("stopped", error),
        };
        if s.busy() {
            ui.add(egui::Spinner::new().size(small));
        }
        ui.label(RichText::new(word).size(small).color(color));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let button = |ui: &mut egui::Ui, label: &str, tip: &str| {
                ui.add(egui::Button::new(RichText::new(label).size(small).color(dim)).frame(false))
                    .on_hover_text(tip)
                    .on_hover_cursor(CursorIcon::PointingHand)
            };
            if button(ui, "close", "Close this session and stop its agent").clicked() {
                action = Some(Action::Close);
            }
            if !in_tab && button(ui, "tab", "Open this session as an editor tab").clicked() {
                action = Some(Action::OpenTab);
            }
            let new = button(ui, "new", "New session (right-click to choose the agent)");
            if new.clicked() {
                action = Some(Action::New);
            }
            if new.secondary_clicked() {
                action = Some(Action::Pick);
            }
        });
    });
    // The other sessions, to switch to.
    if !in_tab && labels.len() > 1 {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            for (i, (sid, label)) in labels.iter().enumerate() {
                let here = *sid == id;
                let r = ui
                    .add(
                        egui::Label::new(RichText::new(label).size(small).color(if here { text } else { dim }))
                            .sense(egui::Sense::click()),
                    )
                    .on_hover_cursor(CursorIcon::PointingHand);
                if here {
                    ui.painter().hline(r.rect.x_range(), r.rect.bottom(), egui::Stroke::new(1.0_f32, accent));
                }
                if r.clicked() && !here {
                    action = Some(Action::Switch(i));
                }
            }
            if ui
                .add(egui::Label::new(RichText::new("+ with…").size(small).color(dim)).sense(egui::Sense::click()))
                .on_hover_text("New session with another agent")
                .on_hover_cursor(CursorIcon::PointingHand)
                .clicked()
            {
                action = Some(Action::Pick);
            }
        });
    }
    ui.add_space(4.0);

    // ---- the input, pinned to the bottom ----------------------------------
    let failed = matches!(s.state, State::Failed(_));
    let asking = s.permission.is_some();
    let rows = s.input.lines().count().clamp(2, 8) + usize::from(s.input.ends_with('\n'));
    let input_h =
        if failed { 0.0 } else { rows as f32 * (body + 4.0) + 34.0 + if s.attachments.is_empty() { 0.0 } else { small + 12.0 } };
    let total = ui.available_height();
    let convo_h = (total - input_h).max(60.0);

    // ---- the conversation ---------------------------------------------------
    let scroll_to_end = std::mem::take(&mut s.scroll_to_end);
    ui.allocate_ui(egui::vec2(ui.available_width(), convo_h), |ui| {
        egui::ScrollArea::vertical()
            .id_salt(("agent-chat", id))
            .auto_shrink([false, false])
            .stick_to_bottom(true)
            .max_height(convo_h)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 6.0;
                if s.items.is_empty() && !failed {
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new(
                            "Ask about the code, or ask for a change.\n\n\
                         The agent works in this folder with its own model and tools. It reads files as they are \
                         in the editor, its edits land in your tabs (and in the local history), and it asks here \
                         before changing files or running commands.\n\n\
                         Right-click a file, a folder or a selection → Ask Agent… to attach it.",
                        )
                        .size(body)
                        .color(dim),
                    );
                }
                for item in &mut s.items {
                    match item {
                        Item::User { text: said, attached } => {
                            ui.add_space(4.0);
                            ui.horizontal_top(|ui| {
                                ui.label(RichText::new("❯").size(body).strong().color(accent));
                                ui.vertical(|ui| {
                                    ui.add(egui::Label::new(RichText::new(said.as_str()).size(body).strong().color(text)).wrap());
                                    if !attached.is_empty() {
                                        ui.label(RichText::new(format!("with {}", attached.join(", "))).size(small).color(dim));
                                    }
                                });
                            });
                        }
                        Item::Agent(said) => prose(ui, said, body, &mono, text, panel, border),
                        Item::Thought(said) => {
                            ui.add(egui::Label::new(RichText::new(said.trim()).size(small).italics().color(dim)).wrap());
                        }
                        Item::Plan(entries) => {
                            for (what, status) in entries.iter() {
                                let (mark, color) = match status.as_str() {
                                    "completed" => ("✓", dim),
                                    "in_progress" => ("▸", accent),
                                    _ => ("·", dim),
                                };
                                ui.horizontal_top(|ui| {
                                    ui.label(RichText::new(mark).size(body).color(color));
                                    let mut t =
                                        RichText::new(what).size(body).color(if status == "in_progress" { text } else { dim });
                                    if status == "completed" {
                                        t = t.strikethrough();
                                    }
                                    ui.add(egui::Label::new(t).wrap());
                                });
                            }
                        }
                        Item::Tool(tool) => {
                            if let Some(a) =
                                tool_row(ui, tool, &root, body, small, &mono, (dim, text, accent, error, added, deleted))
                            {
                                action = Some(a);
                            }
                        }
                        Item::Note(note) => {
                            ui.label(RichText::new(note.as_str()).size(small).color(dim));
                        }
                    }
                }
                if let State::Failed(why) = &s.state {
                    ui.add_space(6.0);
                    ui.add(
                        egui::Label::new(RichText::new(why).size(body).color(if s.items.is_empty() { text } else { error }))
                            .wrap(),
                    );
                    ui.add_space(6.0);
                    if ui.button(RichText::new("New session").size(body)).clicked() {
                        action = Some(Action::New);
                    }
                }
                // The agent's question, where the eye is.
                if let Some(p) = &mut s.permission {
                    ui.add_space(6.0);
                    egui::Frame::new().stroke(egui::Stroke::new(1.0_f32, accent)).corner_radius(4.0).inner_margin(8.0).show(
                        ui,
                        |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(RichText::new("The agent asks to").size(small).color(dim));
                            p.tool.open = true;
                            tool_row(ui, &mut p.tool, &root, body, small, &mono, (dim, text, accent, error, added, deleted));
                            ui.add_space(4.0);
                            ui.horizontal_wrapped(|ui| {
                                for (n, o) in p.options.iter().enumerate() {
                                    let color = if o.allows() { text } else { dim };
                                    let label = if n < 9 { format!("{} {}", n + 1, o.name) } else { o.name.clone() };
                                    if ui.button(RichText::new(label).size(body).color(color)).clicked() {
                                        action = Some(Action::Answer(o.id.clone()));
                                    }
                                }
                            });
                        },
                    );
                }
                if scroll_to_end {
                    ui.scroll_to_cursor(Some(egui::Align::BOTTOM));
                }
            });
    });

    if !failed {
        ui.separator();
        // What goes with the message.
        if !s.attachments.is_empty() {
            let mut remove = None;
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                for (n, a) in s.attachments.iter().enumerate() {
                    let r = ui
                        .add(
                            egui::Label::new(RichText::new(format!("@{} ×", a.label(&root))).size(small).color(accent))
                                .sense(egui::Sense::click()),
                        )
                        .on_hover_text("Click to remove")
                        .on_hover_cursor(CursorIcon::PointingHand);
                    if r.clicked() {
                        remove = Some(n);
                    }
                }
            });
            if let Some(n) = remove {
                s.attachments.remove(n);
            }
        }
        let hint = if asking {
            "Answer above: 1, 2, 3…"
        } else if s.state == State::Working {
            "Working… Esc stops it"
        } else {
            "Ask the agent… (Enter sends)"
        };
        let input_id = ui.id().with(("agent-input", id));
        // Enter sends; taken before the text box sees it.
        let had_focus = ui.memory(|m| m.has_focus(input_id));
        // Esc stops the turn, and the keyboard stays in the box.
        if (had_focus || s.input_focused)
            && s.state == State::Working
            && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape))
        {
            action = Some(Action::Stop);
            s.focus_input = true;
        }
        if had_focus {
            if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter)) {
                action = Some(Action::Send);
            }
            // A digit answers the question, while nothing is typed.
            if let (Some(p), true) = (&s.permission, s.input.is_empty()) {
                const DIGITS: [Key; 9] =
                    [Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5, Key::Num6, Key::Num7, Key::Num8, Key::Num9];
                for (n, o) in p.options.iter().enumerate().take(9) {
                    if ui.input_mut(|i| i.consume_key(Modifiers::NONE, DIGITS[n])) {
                        action = Some(Action::Answer(o.id.clone()));
                    }
                }
                ui.input_mut(|i| {
                    i.events.retain(|e| !matches!(e, egui::Event::Text(t) if t.len() == 1 && t.as_bytes()[0].is_ascii_digit()))
                });
            }
        }
        let resp = ui.add(
            egui::TextEdit::multiline(&mut s.input)
                .id(input_id)
                .hint_text(RichText::new(hint).size(body))
                .font(FontId::proportional(body))
                .desired_rows(rows.min(8))
                .desired_width(f32::INFINITY)
                .frame(false),
        );
        if std::mem::take(&mut s.focus_input) {
            resp.request_focus();
        }
        typing = resp.has_focus();
        s.input_focused = typing;
        if s.state == State::Working
            && ui
                .add(egui::Button::new(RichText::new("■ stop").size(small).color(dim)).frame(false))
                .on_hover_cursor(CursorIcon::PointingHand)
                .clicked()
        {
            action = Some(Action::Stop);
        }
    }

    app.agents.typing |= typing;
    match action {
        None => {}
        Some(Action::Send) => {
            if let Some(s) = app.agents.by_id(id) {
                s.send(&root);
            }
        }
        Some(Action::Stop) => {
            if let Some(s) = app.agents.by_id(id) {
                s.cancel();
            }
        }
        Some(Action::Answer(option)) => {
            if let Some(s) = app.agents.by_id(id) {
                s.answer(&option);
                s.focus_input = true;
            }
        }
        Some(Action::New) => {
            let failed_empty = app.agents.by_id(id).is_some_and(|s| matches!(s.state, State::Failed(_)) && s.items.is_empty());
            if failed_empty {
                // Nothing was said: replace it rather than pile up.
                app.agent_close_session(id);
            }
            let n = app.new_agent_session(None);
            app.agents.sessions[n].focus_input = true;
            if in_tab {
                app.agent_open_in_tab();
            }
        }
        Some(Action::Pick) => app.pick_agent(),
        Some(Action::OpenTab) => app.agent_open_in_tab(),
        Some(Action::Close) => app.agent_close_session(id),
        Some(Action::Switch(i)) => {
            app.agents.active = i;
            app.agents.sessions[i].focus_input = true;
        }
        Some(Action::OpenFile(path, line)) => {
            let path = std::path::PathBuf::from(path);
            if path.is_file() {
                app.open_file(path);
                if let (Some(line), Some(doc)) = (line, app.docs.get_mut(app.active)) {
                    let p = doc.buffer.clamp(qell_core::Position::new(line.saturating_sub(1) as usize, 0));
                    doc.buffer.set_cursor(p, false);
                    doc.scroll_to_cursor = true;
                }
            }
        }
    }
}

/// One tool call: a line saying what and how it went, with its details
/// (the command, the changes, the output) folded under it.
#[allow(clippy::too_many_arguments)]
fn tool_row(
    ui: &mut egui::Ui,
    tool: &mut Tool,
    root: &std::path::Path,
    body: f32,
    small: f32,
    mono: &FontId,
    (dim, text, accent, error, added, deleted): (Color32, Color32, Color32, Color32, Color32, Color32),
) -> Option<Action> {
    let mut action = None;
    let (mark, color) = match tool.status {
        ToolStatus::Pending => ("·", dim),
        ToolStatus::InProgress => ("▸", accent),
        ToolStatus::Completed => ("✓", dim),
        ToolStatus::Failed => ("✗", error),
    };
    let has_details = !tool.diffs.is_empty() || !tool.texts.is_empty() || tool.command.is_some();
    let rel =
        |p: &str| std::path::Path::new(p).strip_prefix(root).map(|r| r.display().to_string()).unwrap_or_else(|_| p.to_string());
    ui.horizontal_top(|ui| {
        ui.label(RichText::new(mark).size(body).color(color));
        // The title usually says what it does; the kind stands in when it doesn't.
        if tool.title.is_empty() || tool.kind == ToolKind::Execute {
            ui.label(RichText::new(tool.kind.word()).size(body).color(dim));
        }
        let title = if tool.title.is_empty() {
            tool.kind.word().to_string()
        } else {
            tool.title.replace(&format!("{}/", root.display()), "")
        };
        let r = ui.add(egui::Label::new(RichText::new(title).size(body).color(text)).truncate().sense(egui::Sense::click()));
        if has_details && r.on_hover_cursor(CursorIcon::PointingHand).clicked() {
            tool.open = !tool.open;
        }
    });
    // Where it happened: click to go there.
    if !tool.locations.is_empty() && (tool.open || tool.kind == ToolKind::Edit) {
        ui.horizontal_wrapped(|ui| {
            ui.add_space(body * 1.4);
            for (path, line) in tool.locations.iter().take(6) {
                let label = match line {
                    Some(l) => format!("{}:{l}", rel(path)),
                    None => rel(path),
                };
                let r = ui
                    .add(egui::Label::new(RichText::new(label).size(small).color(accent)).sense(egui::Sense::click()))
                    .on_hover_cursor(CursorIcon::PointingHand);
                if r.clicked() {
                    action = Some(Action::OpenFile(path.clone(), *line));
                }
            }
        });
    }
    if !tool.open {
        return action;
    }
    egui::Frame::new().inner_margin(egui::Margin { left: (body * 1.4) as i8, ..Default::default() }).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 1.0;
        if let Some(cmd) = &tool.command {
            ui.add(egui::Label::new(RichText::new(format!("$ {cmd}")).font(mono.clone()).color(text)).wrap());
        }
        for diff in &tool.diffs {
            let name = rel(&diff.path);
            let r = ui
                .add(
                    egui::Label::new(
                        RichText::new(if diff.old.is_none() { format!("{name} (new file)") } else { name })
                            .size(small)
                            .color(accent),
                    )
                    .sense(egui::Sense::click()),
                )
                .on_hover_cursor(CursorIcon::PointingHand);
            if r.clicked() {
                action = Some(Action::OpenFile(diff.path.clone(), None));
            }
            let (lines, more) = diff_lines(diff, 3, 60);
            for (sign, line) in lines {
                let color = match sign {
                    '+' => added,
                    '-' => deleted,
                    _ => dim,
                };
                ui.add(egui::Label::new(RichText::new(format!("{sign} {line}")).font(mono.clone()).color(color)).truncate());
            }
            if more > 0 {
                ui.label(RichText::new(format!("… {more} more lines")).size(small).color(dim));
            }
        }
        for t in &tool.texts {
            let shown: String = t.lines().take(30).collect::<Vec<_>>().join("\n");
            ui.add(egui::Label::new(RichText::new(shown).font(mono.clone()).color(dim)).wrap());
            let n = t.lines().count();
            if n > 30 {
                ui.label(RichText::new(format!("… {} more lines", n - 30)).size(small).color(dim));
            }
        }
    });
    action
}

/// The changed lines of a diff with `context` lines around each change:
/// (sign, text) — `@` separates the places — cut to `max` lines, and how
/// many were left out.
pub fn diff_lines(diff: &Diff, context: usize, max: usize) -> (Vec<(char, String)>, usize) {
    let old = diff.old.as_deref().unwrap_or("");
    let d = similar::TextDiff::configure().timeout(std::time::Duration::from_millis(100)).diff_lines(old, &diff.new);
    let mut out = Vec::new();
    for (n, group) in d.grouped_ops(context).iter().enumerate() {
        if n > 0 {
            out.push(('@', String::new()));
        }
        for op in group {
            for change in d.iter_changes(op) {
                let sign = match change.tag() {
                    similar::ChangeTag::Insert => '+',
                    similar::ChangeTag::Delete => '-',
                    similar::ChangeTag::Equal => ' ',
                };
                out.push((sign, change.value().trim_end_matches(['\n', '\r']).to_string()));
            }
        }
    }
    let more = out.len().saturating_sub(max);
    out.truncate(max);
    (out, more)
}

/// Split Markdown-ish text into prose and fenced code: (is code, text).
pub fn segments(text: &str) -> Vec<(bool, String)> {
    let mut out: Vec<(bool, String)> = Vec::new();
    let mut code = false;
    let mut current = String::new();
    for line in text.split('\n') {
        if line.trim_start().starts_with("```") {
            if !current.trim().is_empty() {
                out.push((code, current.trim_matches('\n').to_string()));
            }
            current.clear();
            code = !code;
            continue;
        }
        current.push_str(line);
        current.push('\n');
    }
    if !current.trim().is_empty() {
        out.push((code, current.trim_matches('\n').to_string()));
    }
    out
}

/// The agent's words: prose wrapped, code blocks in a frame of their own.
fn prose(ui: &mut egui::Ui, said: &str, body: f32, mono: &FontId, text: Color32, panel: Color32, border: Color32) {
    for (code, part) in segments(said) {
        if code {
            egui::Frame::new().fill(panel).stroke(egui::Stroke::new(1.0_f32, border)).corner_radius(4.0).inner_margin(6.0).show(
                ui,
                |ui| {
                    egui::ScrollArea::horizontal().id_salt(ui.next_auto_id()).show(ui, |ui| {
                        ui.add(egui::Label::new(RichText::new(part).font(mono.clone()).color(text)).extend().selectable(true));
                    });
                },
            );
        } else {
            let mut job = egui::text::LayoutJob::default();
            for (style, piece) in inline(&part) {
                let format = match style {
                    Inline::Plain => egui::TextFormat::simple(FontId::proportional(body), text),
                    Inline::Strong => egui::TextFormat::simple(FontId::proportional(body), Color32::WHITE),
                    Inline::Code => egui::TextFormat { background: panel, ..egui::TextFormat::simple(mono.clone(), text) },
                };
                job.append(&piece, 0.0, format);
            }
            ui.add(egui::Label::new(job).wrap().selectable(true));
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Inline {
    Plain,
    Strong,
    Code,
}

/// The little Markdown agents write inline: `**strong**`, `` `code` `` and
/// `# headings`, as styled pieces. Anything unclosed stays as typed.
pub fn inline(text: &str) -> Vec<(Inline, String)> {
    let mut out: Vec<(Inline, String)> = Vec::new();
    let mut push = |style: Inline, piece: &str| {
        if piece.is_empty() {
            return;
        }
        match out.last_mut() {
            Some((s, t)) if *s == style => t.push_str(piece),
            _ => out.push((style, piece.to_string())),
        }
    };
    for (n, line) in text.split('\n').enumerate() {
        if n > 0 {
            push(Inline::Plain, "\n");
        }
        let heading = line.trim_start_matches('#');
        if heading.len() < line.len() && heading.starts_with(' ') {
            push(Inline::Strong, heading.trim_start());
            continue;
        }
        let mut rest = line;
        while !rest.is_empty() {
            let next = [("**", Inline::Strong), ("`", Inline::Code)]
                .into_iter()
                .filter_map(|(mark, style)| {
                    let start = rest.find(mark)?;
                    let len = rest[start + mark.len()..].find(mark)?;
                    (len > 0).then_some((start, mark.len(), len, style))
                })
                .min_by_key(|(start, ..)| *start);
            match next {
                Some((start, m, len, style)) => {
                    push(Inline::Plain, &rest[..start]);
                    push(style, &rest[start + m..start + m + len]);
                    rest = &rest[start + 2 * m + len..];
                }
                None => {
                    push(Inline::Plain, rest);
                    break;
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prose_and_code_fences() {
        let s = segments("Here:\n\n```go\nx := 1\n```\nDone.\n```\nunclosed");
        assert_eq!(
            s,
            [
                (false, "Here:".to_string()),
                (true, "x := 1".to_string()),
                (false, "Done.".to_string()),
                (true, "unclosed".to_string())
            ]
        );
        assert_eq!(segments("just text"), [(false, "just text".to_string())]);
        assert!(segments("").is_empty());
    }

    #[test]
    fn inline_strong_code_and_headings() {
        use Inline::*;
        assert_eq!(
            inline("Now **incl. VAT** in `Receipt`."),
            [
                (Plain, "Now ".to_string()),
                (Strong, "incl. VAT".to_string()),
                (Plain, " in ".to_string()),
                (Code, "Receipt".to_string()),
                (Plain, ".".to_string())
            ]
        );
        assert_eq!(
            inline("## Plan\n2 ** 3 and a ` tick"),
            [(Strong, "Plan".to_string()), (Plain, "\n2 ** 3 and a ` tick".to_string())]
        );
        assert_eq!(inline("#hashtag é**ü**"), [(Plain, "#hashtag é".to_string()), (Strong, "ü".to_string())]);
    }

    #[test]
    fn diff_shows_changes_with_context_and_a_cap() {
        let old: String = (1..=20).map(|i| format!("line {i}\n")).collect();
        let new = old.replace("line 10\n", "line ten\n");
        let d = Diff { path: "/w/a".into(), old: Some(old), new };
        let (lines, more) = diff_lines(&d, 1, 60);
        assert_eq!(
            lines,
            [
                (' ', "line 9".to_string()),
                ('-', "line 10".to_string()),
                ('+', "line ten".to_string()),
                (' ', "line 11".to_string())
            ]
        );
        assert_eq!(more, 0);
        // A new file is all additions, capped.
        let d = Diff { path: "/w/b".into(), old: None, new: "a\nb\nc\n".into() };
        let (lines, more) = diff_lines(&d, 3, 2);
        assert_eq!(lines, [('+', "a".to_string()), ('+', "b".to_string())]);
        assert_eq!(more, 1);
    }
}
