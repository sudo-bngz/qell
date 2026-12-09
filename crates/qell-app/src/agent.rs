//! Chat sessions with a coding agent — opencode, Claude Code, or any
//! program that speaks the Agent Client Protocol.
//!
//! Qell starts the agent you installed, in the workspace, when you open a
//! session — never before, and it installs nothing. The agent brings its
//! own model (hosted or local), credentials and tools; Qell shows what it
//! says and does, lets it read the files as they are in the editor
//! (unsaved text included), applies its edits to open tabs, and puts its
//! requests for permission in front of you.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use qell_acp::{
    Agent, AgentInfo, Attachment, Diff, Incoming, PermissionOption, PlanEntry, RpcError, ToolCall, ToolKind, ToolStatus, Update,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::document::Document;

/// `[agent]`: which coding agent a session talks to.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AgentConfig {
    /// The agent new sessions use, by name; empty: the first one installed.
    pub default: String,
    /// Agents of your own, or other commands for the known ones:
    /// name → command line that starts it speaking ACP on stdin/stdout.
    pub agents: BTreeMap<String, String>,
    /// Open the chat as an editor tab rather than in the sidebar.
    pub open_in_tab: bool,
}

/// Agents Qell knows how to start, when they are installed.
const KNOWN: [(&str, &str); 3] =
    [("opencode", "opencode acp"), ("claude", "claude-agent-acp"), ("claude (older adapter)", "claude-code-acp")];

/// What to tell someone with no agent installed.
pub const INSTALL_HELP: &str = "No coding agent found.\n\n\
Qell doesn't ship or download one: it talks to the agent you install, over the \
Agent Client Protocol. For example:\n\n\
  opencode       npm install -g opencode-ai\n\
                 (any model, hosted or local with Ollama: opencode.ai/docs)\n\n\
  Claude Code    npm install -g @agentclientprotocol/claude-agent-acp\n\n\
Then open a session again. Any other ACP agent works too: add it under [agent.agents] \
in the settings file, as  name = \"command that speaks ACP\".";

/// Split a command line into words, honouring single and double quotes.
pub fn split_command(line: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut quote: Option<char> = None;
    let mut started = false;
    for c in line.chars() {
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) => word.push(c),
            None if c == '"' || c == '\'' => {
                quote = Some(c);
                started = true;
            }
            None if c.is_whitespace() => {
                if started || !word.is_empty() {
                    words.push(std::mem::take(&mut word));
                    started = false;
                }
            }
            None => word.push(c),
        }
    }
    if started || !word.is_empty() {
        words.push(word);
    }
    words
}

/// The agents that can be started: (name, command line), the configured
/// ones first, then the known ones found in `PATH`.
pub fn available(cfg: &AgentConfig, installed: impl Fn(&str) -> bool) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for (name, cmd) in &cfg.agents {
        if !cmd.trim().is_empty() {
            out.push((name.clone(), cmd.clone()));
        }
    }
    for (name, cmd) in KNOWN {
        let program = cmd.split_whitespace().next().unwrap_or_default();
        if installed(program) && !out.iter().any(|(n, c)| n == name || c == cmd) {
            out.push((name.to_string(), cmd.to_string()));
        }
    }
    // The default goes first.
    if let Some(i) = out.iter().position(|(n, _)| *n == cfg.default) {
        let d = out.remove(i);
        out.insert(0, d);
    }
    out
}

fn in_path(bin: &str) -> bool {
    if bin.contains(std::path::MAIN_SEPARATOR) {
        return Path::new(bin).is_file();
    }
    std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(bin).is_file()))
}

/// A tool call in the chat.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Tool {
    pub id: String,
    pub title: String,
    pub kind: ToolKind,
    pub status: ToolStatus,
    pub texts: Vec<String>,
    pub diffs: Vec<Diff>,
    pub locations: Vec<(String, Option<u64>)>,
    pub command: Option<String>,
    /// Its details are shown.
    pub open: bool,
}

impl Tool {
    fn apply(&mut self, u: ToolCall) {
        if let Some(t) = u.title {
            self.title = t;
        }
        if let Some(k) = u.kind {
            self.kind = k;
        }
        if let Some(s) = u.status {
            self.status = s;
        }
        if let Some((texts, diffs)) = u.content {
            self.texts = texts;
            self.diffs = diffs;
        }
        if let Some(l) = u.locations {
            self.locations = l;
        }
        if u.command.is_some() {
            self.command = u.command;
        }
    }
}

/// One thing in the conversation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Item {
    User {
        text: String,
        attached: Vec<String>,
    },
    Agent(String),
    Thought(String),
    Tool(Tool),
    Plan(Vec<PlanEntry>),
    /// Something Qell says: why a turn stopped, an error.
    Note(String),
}

/// The agent waits for an answer.
#[derive(Debug, Clone, PartialEq)]
pub struct Permission {
    rpc: Value,
    pub tool: Tool,
    pub options: Vec<PermissionOption>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum State {
    /// The agent is starting, or the session is being created.
    Starting,
    Ready,
    /// A turn is running.
    Working,
    /// The agent stopped or couldn't start; the text says why.
    Failed(String),
}

/// A conversation with one agent process.
pub struct Session {
    /// Qell's own number for it (tabs refer to it).
    pub id: u64,
    /// The agent's name, as configured.
    pub agent_name: String,
    pub info: AgentInfo,
    agent: Option<Agent>,
    /// The protocol's id for the session, once created.
    acp_id: Option<String>,
    pub state: State,
    pub items: Vec<Item>,
    pub permission: Option<Permission>,
    /// What is being typed, and what will go with it.
    pub input: String,
    pub attachments: Vec<Attachment>,
    /// A prompt sent before the session was ready.
    queued: Option<(String, Vec<Attachment>)>,
    pub title: String,
    init_id: u64,
    new_id: u64,
    prompt_id: u64,
    /// The input box should take the keyboard.
    pub focus_input: bool,
    /// It had it last frame (egui drops focus on Esc before we see the key).
    pub input_focused: bool,
    /// New content arrived: scroll to the end.
    pub scroll_to_end: bool,
}

impl Session {
    fn failed(id: u64, agent_name: &str, why: String) -> Self {
        Self {
            id,
            agent_name: agent_name.to_string(),
            info: AgentInfo::default(),
            agent: None,
            acp_id: None,
            state: State::Failed(why),
            items: Vec::new(),
            permission: None,
            input: String::new(),
            attachments: Vec::new(),
            queued: None,
            title: String::new(),
            init_id: 0,
            new_id: 0,
            prompt_id: 0,
            focus_input: true,
            input_focused: false,
            scroll_to_end: false,
        }
    }

    /// What the tab and the header call it.
    pub fn label(&self) -> String {
        if !self.title.is_empty() {
            return self.title.clone();
        }
        let first = self.items.iter().find_map(|i| match i {
            Item::User { text, .. } => Some(text.lines().next().unwrap_or_default().to_string()),
            _ => None,
        });
        match first {
            Some(t) if t.chars().count() > 28 => format!("{}…", t.chars().take(27).collect::<String>()),
            Some(t) if !t.is_empty() => t,
            _ => format!("{} session", self.agent_name),
        }
    }

    pub fn busy(&self) -> bool {
        matches!(self.state, State::Working | State::Starting)
    }

    /// Add an update to the conversation.
    fn apply(&mut self, update: Update) {
        self.scroll_to_end = true;
        match update {
            Update::Message(t) => match self.items.last_mut() {
                Some(Item::Agent(s)) => s.push_str(&t),
                _ => self.items.push(Item::Agent(t)),
            },
            Update::Thought(t) => match self.items.last_mut() {
                Some(Item::Thought(s)) => s.push_str(&t),
                _ => self.items.push(Item::Thought(t)),
            },
            Update::UserMessage(t) => match self.items.last_mut() {
                Some(Item::User { text, .. }) => text.push_str(&t),
                _ => self.items.push(Item::User { text: t, attached: Vec::new() }),
            },
            Update::ToolCall(call) | Update::ToolUpdate(call) => {
                let found = self.items.iter_mut().rev().find_map(|i| match i {
                    Item::Tool(t) if t.id == call.id => Some(t),
                    _ => None,
                });
                match found {
                    Some(tool) => tool.apply(call),
                    None => {
                        let mut tool = Tool { id: call.id.clone(), ..Tool::default() };
                        tool.apply(call);
                        self.items.push(Item::Tool(tool));
                    }
                }
            }
            // The plan is restated whole each time: keep one, where it was.
            Update::Plan(entries) => match self.items.iter_mut().rev().find(|i| matches!(i, Item::Plan(_))) {
                Some(item) if self.state == State::Working => *item = Item::Plan(entries),
                _ => self.items.push(Item::Plan(entries)),
            },
            Update::Title(t) => self.title = t,
        }
    }

    fn note(&mut self, text: impl Into<String>) {
        self.items.push(Item::Note(text.into()));
        self.scroll_to_end = true;
    }

    /// Send what is typed (or queue it until the session exists).
    pub fn send(&mut self, root: &Path) {
        let text = self.input.trim().to_string();
        if text.is_empty() || self.state == State::Working || matches!(self.state, State::Failed(_)) {
            return;
        }
        let attachments = std::mem::take(&mut self.attachments);
        self.input.clear();
        self.items.push(Item::User { text: text.clone(), attached: attachments.iter().map(|a| a.label(root)).collect() });
        self.scroll_to_end = true;
        match self.state {
            State::Ready => self.prompt(&text, &attachments),
            _ => self.queued = Some((text, attachments)),
        }
    }

    fn prompt(&mut self, text: &str, attachments: &[Attachment]) {
        let (Some(agent), Some(id)) = (self.agent.as_mut(), self.acp_id.as_deref()) else { return };
        self.prompt_id = agent.request("session/prompt", qell_acp::prompt_params(id, text, attachments));
        self.state = State::Working;
    }

    /// Stop the turn that is running.
    pub fn cancel(&mut self) {
        if self.state != State::Working {
            return;
        }
        if let (Some(agent), Some(id)) = (self.agent.as_ref(), self.acp_id.as_deref()) {
            // A pending question is answered "cancelled", as the protocol asks.
            if let Some(p) = self.permission.take() {
                agent.respond(&p.rpc, Ok(qell_acp::permission_result(None)));
            }
            agent.notify("session/cancel", serde_json::json!({ "sessionId": id }));
        }
    }

    /// Answer the agent's question with one of its options.
    pub fn answer(&mut self, option: &str) {
        let Some(p) = self.permission.take() else { return };
        if let Some(agent) = self.agent.as_ref() {
            agent.respond(&p.rpc, Ok(qell_acp::permission_result(Some(option))));
        }
        self.scroll_to_end = true;
    }

    fn fail(&mut self, why: String) {
        self.agent = None;
        self.permission = None;
        self.state = State::Failed(why);
        self.scroll_to_end = true;
    }
}

/// Every session, and which one the sidebar shows.
#[derive(Default)]
pub struct Agents {
    pub sessions: Vec<Session>,
    pub active: usize,
    next_id: u64,
    /// The chat's input box has the keyboard.
    pub typing: bool,
    /// The agents listed by "New Session With…".
    pub pick: Vec<(String, String)>,
}

impl Agents {
    pub fn by_id(&mut self, id: u64) -> Option<&mut Session> {
        self.sessions.iter_mut().find(|s| s.id == id)
    }

    pub fn current(&mut self) -> Option<&mut Session> {
        self.sessions.get_mut(self.active)
    }

    /// Sessions waiting for an answer from you.
    pub fn asking(&self) -> usize {
        self.sessions.iter().filter(|s| s.permission.is_some()).count()
    }
}

/// Why an agent that stopped may have stopped, in plain words.
fn exit_reason(name: &str, stderr: &str) -> String {
    let tail: Vec<&str> = stderr.lines().rev().take(4).collect::<Vec<_>>().into_iter().rev().collect();
    if tail.is_empty() {
        format!("{name} stopped.")
    } else {
        format!("{name} stopped:\n{}", tail.join("\n"))
    }
}

impl crate::app::QellApp {
    /// Start a session with the default agent (or the named one), and
    /// show it in the sidebar. Returns its index.
    pub fn new_agent_session(&mut self, named: Option<(String, String)>) -> usize {
        let chosen = named.or_else(|| available(&self.config.agent, in_path).into_iter().next());
        self.agents.next_id += 1;
        let id = self.agents.next_id;
        let session = match chosen {
            None => Session::failed(id, "agent", INSTALL_HELP.to_string()),
            Some((name, command)) => {
                let words = split_command(&command);
                let ctx = self.egui_ctx.clone();
                match words.split_first() {
                    None => Session::failed(id, &name, format!("The command for {name} is empty: set it under [agent.agents].")),
                    Some((program, args)) => match Agent::spawn(program, args, &self.root, &[], move || ctx.request_repaint()) {
                        Ok(mut agent) => {
                            let init_id = agent.request("initialize", qell_acp::initialize_params(env!("CARGO_PKG_VERSION")));
                            Session {
                                agent: Some(agent),
                                state: State::Starting,
                                init_id,
                                ..Session::failed(id, &name, String::new())
                            }
                        }
                        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Session::failed(
                            id,
                            &name,
                            format!("Cannot start {name}: `{program}` isn't installed, or isn't in your PATH.\n\n{INSTALL_HELP}"),
                        ),
                        Err(e) => Session::failed(id, &name, format!("Cannot start {name} (`{command}`): {e}")),
                    },
                }
            }
        };
        self.agents.sessions.push(session);
        self.agents.active = self.agents.sessions.len() - 1;
        self.agents.active
    }

    /// The session the sidebar shows, started if there is none yet.
    pub fn ensure_agent_session(&mut self) -> usize {
        if self.agents.sessions.is_empty() {
            self.new_agent_session(None);
        }
        self.agents.active = self.agents.active.min(self.agents.sessions.len() - 1);
        self.agents.active
    }

    /// Show the chat in the sidebar, with the keyboard in its input.
    pub fn show_agent(&mut self) {
        let i = self.ensure_agent_session();
        self.agents.sessions[i].focus_input = true;
        // Already in a tab, or wanted there: go to the tab.
        let id = self.agents.sessions[i].id;
        if self.config.agent.open_in_tab || self.docs.iter().any(|d| d.agent == Some(id)) {
            return self.agent_open_in_tab();
        }
        self.sidebar_view = crate::app::SidebarView::Agent;
        self.show_sidebar = true;
    }

    /// Ctrl+Shift+I: the chat, or away from it.
    pub fn toggle_agent(&mut self) {
        if self.docs.get(self.active).is_some_and(|d| d.agent.is_some()) {
            // From the session's tab: back to the file you were in.
            if let Some(i) = self.docs.iter().rposition(|d| d.agent.is_none()) {
                self.active = i;
            }
            self.agents.typing = false;
        } else if self.show_sidebar && self.sidebar_view == crate::app::SidebarView::Agent {
            self.show_sidebar = false;
            self.agents.typing = false;
        } else {
            self.show_agent();
        }
    }

    /// A fresh session, shown where the chat is.
    pub fn agent_new_session(&mut self) {
        let i = self.new_agent_session(None);
        self.agents.sessions[i].focus_input = true;
        self.sidebar_view = crate::app::SidebarView::Agent;
        self.show_sidebar = true;
    }

    /// List the agents to start a session with.
    pub fn pick_agent(&mut self) {
        let agents = available(&self.config.agent, in_path);
        if agents.is_empty() {
            return self.agent_new_session();
        }
        self.agents.pick = agents;
        self.open_palette(crate::app::PaletteMode::Agents);
    }

    pub fn agent_session_with(&mut self, i: usize) {
        if let Some(named) = self.agents.pick.get(i).cloned() {
            let s = self.new_agent_session(Some(named));
            self.agents.sessions[s].focus_input = true;
            self.sidebar_view = crate::app::SidebarView::Agent;
            self.show_sidebar = true;
        }
    }

    /// Open the sidebar's session as an editor tab (or go to its tab).
    pub fn agent_open_in_tab(&mut self) {
        let i = self.ensure_agent_session();
        let id = self.agents.sessions[i].id;
        self.agents.sessions[i].focus_input = true;
        match self.docs.iter().position(|d| d.agent == Some(id)) {
            Some(tab) => self.active = tab,
            None => {
                let mut doc = Document::untitled();
                doc.agent = Some(id);
                doc.read_only = true;
                self.docs.push(doc);
                self.active = self.docs.len() - 1;
            }
        }
        self.show_editor_area();
        // One place at a time: the tab has it now.
        if self.sidebar_view == crate::app::SidebarView::Agent {
            self.sidebar_view = crate::app::SidebarView::Explorer;
        }
    }

    /// Close a session and stop its agent; its tab goes too.
    pub fn agent_close_session(&mut self, id: u64) {
        self.docs.retain(|d| d.agent != Some(id));
        if self.docs.is_empty() {
            self.docs.push(Document::untitled());
        }
        self.active = self.active.min(self.docs.len() - 1);
        self.agents.sessions.retain(|s| s.id != id);
        self.agents.active = self.agents.active.min(self.agents.sessions.len().saturating_sub(1));
    }

    /// Stop the turn of the session in front.
    pub fn agent_stop(&mut self) {
        let id = self.docs.get(self.active).and_then(|d| d.agent);
        let session = match id {
            Some(id) => self.agents.by_id(id),
            None => self.agents.current(),
        };
        if let Some(s) = session {
            s.cancel();
        }
    }

    /// Attach a file or folder to the chat and go there (the tree's menu).
    pub fn ask_agent_about(&mut self, path: PathBuf) {
        self.show_agent();
        if let Some(s) = self.agents.current() {
            let a = Attachment::Path(path);
            if !s.attachments.contains(&a) {
                s.attachments.push(a);
            }
        }
    }

    /// Attach the selection — or the file, when nothing is selected — of
    /// the active tab to the chat and go there (the editor's menu).
    pub fn ask_agent_about_selection(&mut self) {
        let attachment = self.docs.get(self.active).and_then(|doc| {
            let path = doc.buffer.path().filter(|_| doc.agent.is_none() && doc.media.is_none())?.to_path_buf();
            let text = doc.buffer.selected_text();
            Some(if text.is_empty() {
                Attachment::Path(path)
            } else {
                let (start, _) = doc.buffer.cursor.selection.ordered();
                Attachment::Excerpt(path, start.line + 1, text.trim_end_matches('\n').to_string())
            })
        });
        self.show_agent();
        match (attachment, self.agents.current()) {
            (Some(a), Some(s)) => {
                if !s.attachments.contains(&a) {
                    s.attachments.push(a);
                }
            }
            (None, _) => self.notify("Open a file to ask the agent about it."),
            _ => {}
        }
    }

    /// Read what the agents sent, every frame.
    pub(crate) fn poll_agents(&mut self) {
        // Set again by the chat's input box if it still has the keyboard.
        self.agents.typing = false;
        for doc in &mut self.docs {
            if let Some(id) = doc.agent {
                let label = self.agents.sessions.iter().find(|s| s.id == id).map(|s| s.label());
                doc.label = Some(label.unwrap_or_else(|| "closed session".into()));
            }
        }
        for i in 0..self.agents.sessions.len() {
            let incoming = match self.agents.sessions[i].agent.as_ref() {
                Some(agent) => agent.poll(),
                None => continue,
            };
            for msg in incoming {
                self.agent_incoming(i, msg);
            }
        }
    }

    fn agent_incoming(&mut self, i: usize, msg: Incoming) {
        let root = self.root.clone();
        match msg {
            Incoming::Notification { method, params } => {
                if method == "session/update" {
                    if let Some((_, update)) = qell_acp::update(&params) {
                        // A finished tool call may have changed files on disk.
                        let finished = match &update {
                            Update::ToolCall(c) | Update::ToolUpdate(c) if c.status == Some(ToolStatus::Completed) => {
                                Some(c.id.clone())
                            }
                            _ => None,
                        };
                        self.agents.sessions[i].apply(update);
                        if let Some(tool_id) = finished {
                            let tool = self.agents.sessions[i].items.iter().rev().find_map(|it| match it {
                                Item::Tool(t) if t.id == tool_id => Some(t.clone()),
                                _ => None,
                            });
                            if let Some(tool) = tool {
                                self.agent_touched(&tool);
                            }
                        }
                    }
                }
            }
            Incoming::Response { id, result } => {
                let s = &mut self.agents.sessions[i];
                if id == s.init_id {
                    match result {
                        Ok(v) => {
                            s.info = qell_acp::agent_info(&v);
                            if let Some(agent) = s.agent.as_mut() {
                                s.new_id = agent.request("session/new", qell_acp::new_session_params(&root));
                            }
                        }
                        Err(e) => s.fail(format!("{} didn't accept the connection: {}", s.agent_name, e.message)),
                    }
                } else if id == s.new_id {
                    match result {
                        Ok(v) => match v.get("sessionId").and_then(Value::as_str) {
                            Some(sid) => {
                                s.acp_id = Some(sid.to_string());
                                s.state = State::Ready;
                                if let Some((text, attachments)) = s.queued.take() {
                                    s.prompt(&text, &attachments);
                                }
                            }
                            None => s.fail(format!("{} didn't open a session.", s.agent_name)),
                        },
                        Err(e) => {
                            let hint = if s.info.auth_methods.is_empty() {
                                String::new()
                            } else {
                                let ways: Vec<String> = s
                                    .info
                                    .auth_methods
                                    .iter()
                                    .map(
                                        |(_, name, desc)| {
                                            if desc.is_empty() {
                                                name.clone()
                                            } else {
                                                format!("{name} — {desc}")
                                            }
                                        },
                                    )
                                    .collect();
                                format!(
                                    "\n\nSign in with the agent itself, in a terminal, then open a session again:\n  {}",
                                    ways.join("\n  ")
                                )
                            };
                            s.fail(format!("{} couldn't open a session: {}{hint}", s.agent_name, e.message));
                        }
                    }
                } else if id == s.prompt_id {
                    s.state = State::Ready;
                    // Whatever was still marked as running has stopped with the turn.
                    for item in &mut s.items {
                        if let Item::Tool(t) = item {
                            if matches!(t.status, ToolStatus::Pending | ToolStatus::InProgress) {
                                t.status = ToolStatus::Failed;
                            }
                        }
                    }
                    s.permission = None;
                    match result {
                        Ok(v) => {
                            if let Some(why) = qell_acp::stop_reason(&v) {
                                s.note(why);
                            }
                        }
                        Err(e) => s.note(format!("The agent reported an error: {}", e.message)),
                    }
                    s.scroll_to_end = true;
                }
            }
            Incoming::Request { id, method, params } => {
                let result = match method.as_str() {
                    "session/request_permission" => {
                        match qell_acp::permission_request(&params) {
                            Some((_, call, options)) => {
                                let s = &mut self.agents.sessions[i];
                                // Show what it's about: the call as known so far, with what the request adds.
                                let mut tool = s
                                    .items
                                    .iter()
                                    .rev()
                                    .find_map(|it| match it {
                                        Item::Tool(t) if t.id == call.id => Some(t.clone()),
                                        _ => None,
                                    })
                                    .unwrap_or_else(|| Tool { id: call.id.clone(), ..Tool::default() });
                                tool.apply(call);
                                s.permission = Some(Permission { rpc: id, tool, options });
                                s.scroll_to_end = true;
                                self.egui_ctx.send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(
                                    egui::UserAttentionType::Informational,
                                ));
                                return; // answered when you choose
                            }
                            None => Err(RpcError { code: -32602, message: "invalid permission request".into() }),
                        }
                    }
                    "fs/read_text_file" => self.agent_read(&params),
                    "fs/write_text_file" => self.agent_write(&params),
                    other => Err(RpcError { code: -32601, message: format!("Qell doesn't support {other}") }),
                };
                if let Some(agent) = self.agents.sessions[i].agent.as_ref() {
                    agent.respond(&id, result);
                }
            }
            Incoming::Exited(stderr) => {
                let s = &mut self.agents.sessions[i];
                let why = exit_reason(&s.agent_name, &stderr);
                s.fail(why);
            }
        }
    }

    /// A tool call finished: bring the open tabs of the files it changed
    /// up to date at once, rather than at the next look at the disk.
    ///
    /// A tab with unsaved edits is reloaded only when the agent's change
    /// was made from exactly that text (its diff starts from what the tab
    /// holds), so nothing the agent didn't see is dropped; otherwise the
    /// tab asks, as for any file changed outside Qell.
    fn agent_touched(&mut self, tool: &Tool) {
        let mut paths: Vec<&str> = tool.diffs.iter().map(|d| d.path.as_str()).collect();
        paths.extend(tool.locations.iter().map(|(p, _)| p.as_str()));
        paths.sort_unstable();
        paths.dedup();
        let mut reloaded = Vec::new();
        let mut changed = false;
        for path in paths {
            let path = Path::new(path);
            let Some(doc) = self.docs.iter_mut().find(|d| d.buffer.path() == Some(path) && d.agent.is_none()) else { continue };
            if doc.disk_change() != Some(crate::document::DiskChange::Modified) {
                continue;
            }
            changed = true;
            let seen = || {
                let text = doc.buffer.text();
                tool.diffs.iter().any(|d| Path::new(&d.path) == path && d.old.as_deref() == Some(text.as_str()))
            };
            if (!doc.buffer.is_dirty() || seen()) && doc.reload().is_ok() {
                doc.conflict = None;
                reloaded.push(doc.buffer.file_name());
            }
        }
        if changed {
            self.git.refresh();
        }
        match reloaded.len() {
            0 => {}
            1 => self.notify(format!("{} updated by the agent", reloaded[0])),
            n => self.notify(format!("{n} files updated by the agent")),
        }
    }

    /// A path the agent names, if it is inside the workspace.
    fn agent_path(&self, params: &Value) -> Result<PathBuf, RpcError> {
        let path = params.get("path").and_then(Value::as_str).map(PathBuf::from);
        let Some(path) = path.filter(|p| p.is_absolute()) else {
            return Err(RpcError { code: -32602, message: "path must be absolute".into() });
        };
        // No `..` to climb out with.
        // Any folder of the window will do.
        let inside =
            self.roots.folder_of(&path).is_some() && !path.components().any(|c| matches!(c, std::path::Component::ParentDir));
        if inside {
            Ok(path)
        } else {
            Err(RpcError {
                code: -32000,
                message: format!("{} is outside the folders open in Qell ({})", path.display(), self.root.display()),
            })
        }
    }

    /// `fs/read_text_file`: the file as it is in the editor, unsaved edits
    /// included, or as it is on disk.
    fn agent_read(&self, params: &Value) -> Result<Value, RpcError> {
        let path = self.agent_path(params)?;
        let text = match self.docs.iter().find(|d| d.buffer.path() == Some(path.as_path()) && d.media.is_none()) {
            Some(doc) => doc.buffer.text(),
            None => std::fs::read_to_string(&path)
                .map_err(|e| RpcError { code: -32002, message: format!("{}: {e}", path.display()) })?,
        };
        let line = params.get("line").and_then(Value::as_u64);
        let limit = params.get("limit").and_then(Value::as_u64);
        Ok(serde_json::json!({ "content": qell_acp::slice_lines(&text, line, limit) }))
    }

    /// `fs/write_text_file`: into the open tab (one undo step) and to disk,
    /// with the version it replaces kept in the local history.
    fn agent_write(&mut self, params: &Value) -> Result<Value, RpcError> {
        let path = self.agent_path(params)?;
        let Some(content) = params.get("content").and_then(Value::as_str) else {
            return Err(RpcError { code: -32602, message: "content is missing".into() });
        };
        let io = |e: std::io::Error| RpcError { code: -32000, message: format!("{}: {e}", path.display()) };
        let before = crate::history::before_write(&path, &self.config.history);
        let open = self.docs.iter().position(|d| d.buffer.path() == Some(path.as_path()) && d.media.is_none() && !d.read_only);
        match open {
            Some(idx) => {
                let doc = &mut self.docs[idx];
                let (start, end, new) = crate::history::edit(&doc.buffer.text(), content);
                if start != end || !new.is_empty() {
                    let (s, e) = (doc.buffer.char_to_pos(start), doc.buffer.char_to_pos(end));
                    doc.buffer.replace_range(s, e, &new);
                }
                doc.buffer.save().map_err(io)?;
                doc.note_disk();
                self.lsp.did_save(&doc.buffer);
            }
            None => {
                if let Some(dir) = path.parent() {
                    std::fs::create_dir_all(dir).map_err(io)?;
                }
                let is_new = !path.exists();
                std::fs::write(&path, content).map_err(io)?;
                if is_new {
                    self.files_changed();
                }
            }
        }
        crate::history::record(path, before, content.to_string(), self.config.history.clone());
        self.git.refresh();
        Ok(Value::Null)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session() -> Session {
        Session { state: State::Working, ..Session::failed(1, "opencode", String::new()) }
    }

    #[test]
    fn splits_command_lines() {
        assert_eq!(split_command("opencode acp"), ["opencode", "acp"]);
        assert_eq!(
            split_command("  npx -y  '@scope/agent acp' --model \"qwen 2.5\" "),
            ["npx", "-y", "@scope/agent acp", "--model", "qwen 2.5"]
        );
        assert_eq!(split_command("a ''"), ["a", ""]);
        assert!(split_command("  ").is_empty());
    }

    #[test]
    fn lists_configured_then_installed_agents_default_first() {
        let mut cfg = AgentConfig::default();
        let only_opencode = |b: &str| b == "opencode";
        assert_eq!(available(&cfg, only_opencode), [("opencode".to_string(), "opencode acp".to_string())]);
        assert!(available(&cfg, |_| false).is_empty());
        cfg.agents.insert("local".into(), "opencode acp --model ollama/qwen".into());
        cfg.agents.insert("opencode".into(), "/opt/opencode acp".into());
        cfg.default = "opencode".into();
        let names: Vec<String> = available(&cfg, |_| true).into_iter().map(|(n, _)| n).collect();
        assert_eq!(names, ["opencode", "local", "claude", "claude (older adapter)"]);
        assert_eq!(available(&cfg, |_| true)[0].1, "/opt/opencode acp");
    }

    #[test]
    fn chunks_join_and_tools_update_in_place() {
        let mut s = session();
        s.apply(Update::Message("Hel".into()));
        s.apply(Update::Message("lo".into()));
        s.apply(Update::ToolCall(ToolCall {
            id: "t1".into(),
            title: Some("Edit cart.go".into()),
            kind: Some(ToolKind::Edit),
            ..Default::default()
        }));
        s.apply(Update::Message("Done".into()));
        s.apply(Update::ToolUpdate(ToolCall { id: "t1".into(), status: Some(ToolStatus::Completed), ..Default::default() }));
        assert_eq!(s.items.len(), 3);
        assert_eq!(s.items[0], Item::Agent("Hello".into()));
        let Item::Tool(t) = &s.items[1] else { panic!() };
        assert_eq!((t.title.as_str(), t.kind, t.status), ("Edit cart.go", ToolKind::Edit, ToolStatus::Completed));
        // An update for a call never announced still shows.
        s.apply(Update::ToolUpdate(ToolCall { id: "t9".into(), title: Some("ls".into()), ..Default::default() }));
        assert!(matches!(&s.items[3], Item::Tool(t) if t.title == "ls"));
    }

    #[test]
    fn one_plan_per_turn() {
        let mut s = session();
        s.apply(Update::Plan(vec![("a".into(), "pending".into())]));
        s.apply(Update::Message("x".into()));
        s.apply(Update::Plan(vec![("a".into(), "completed".into())]));
        assert_eq!(s.items.iter().filter(|i| matches!(i, Item::Plan(_))).count(), 1);
        assert_eq!(s.items[0], Item::Plan(vec![("a".into(), "completed".into())]));
    }

    #[test]
    fn a_prompt_before_the_session_exists_waits() {
        let mut s = Session { state: State::Starting, ..Session::failed(1, "opencode", String::new()) };
        s.input = "  fix the total  ".into();
        s.attachments.push(Attachment::Path("/w/api/cart.go".into()));
        s.send(Path::new("/w"));
        assert_eq!(s.items, [Item::User { text: "fix the total".into(), attached: vec!["api/cart.go".into()] }]);
        assert!(s.input.is_empty() && s.attachments.is_empty());
        assert_eq!(s.queued.as_ref().map(|q| q.0.as_str()), Some("fix the total"));
        assert_eq!(s.label(), "fix the total");
    }

    #[test]
    fn says_why_the_agent_stopped() {
        assert_eq!(exit_reason("opencode", ""), "opencode stopped.");
        assert_eq!(exit_reason("opencode", "a\nb\nc\nd\nError: no API key"), "opencode stopped:\nb\nc\nd\nError: no API key");
    }
}
