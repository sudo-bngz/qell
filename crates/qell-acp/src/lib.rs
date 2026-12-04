//! A client for the Agent Client Protocol (ACP, <https://agentclientprotocol.com>):
//! the open protocol coding agents — opencode, Claude Code, Gemini CLI… —
//! speak to editors, as language servers speak LSP.
//!
//! The agent is a program the user installed, started as a child process;
//! the two exchange newline-delimited JSON-RPC over its stdin and stdout.
//! [`Agent`] is that pipe; [`Update`] and friends are what the agent says,
//! parsed leniently: unknown fields and kinds are skipped, not errors, so a
//! newer agent still works.

mod wire;

pub use wire::{Agent, Incoming, RpcError};

use serde_json::{json, Value};

/// The protocol version this client speaks.
pub const PROTOCOL_VERSION: u64 = 1;

/// `initialize`: who we are, and that the agent may read and write files
/// through the editor (so it sees unsaved text, and its edits land in
/// open tabs). No terminals: the agent runs commands itself.
pub fn initialize_params(version: &str) -> Value {
    json!({
        "protocolVersion": PROTOCOL_VERSION,
        "clientCapabilities": {
            "fs": { "readTextFile": true, "writeTextFile": true },
            "terminal": false,
        },
        "clientInfo": { "name": "qell", "title": "Qell", "version": version },
    })
}

/// What `initialize` answered.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AgentInfo {
    pub name: String,
    pub version: String,
    /// Ways to sign in, when the agent needs it: (id, name, description).
    pub auth_methods: Vec<(String, String, String)>,
}

pub fn agent_info(result: &Value) -> AgentInfo {
    let s = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).unwrap_or_default().to_string();
    let info = result.get("agentInfo").cloned().unwrap_or(Value::Null);
    AgentInfo {
        name: Some(s(&info, "title")).filter(|t| !t.is_empty()).unwrap_or_else(|| s(&info, "name")),
        version: s(&info, "version"),
        auth_methods: result
            .get("authMethods")
            .and_then(Value::as_array)
            .map(|a| a.iter().map(|m| (s(m, "id"), s(m, "name"), s(m, "description"))).collect())
            .unwrap_or_default(),
    }
}

/// `session/new` in a folder.
pub fn new_session_params(cwd: &std::path::Path) -> Value {
    json!({ "cwd": cwd, "mcpServers": [] })
}

/// Something attached to a prompt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Attachment {
    /// A file or folder, by path: the agent reads it if it wants to.
    Path(std::path::PathBuf),
    /// Lines of a file, given whole: (path, first line (1-based), text).
    Excerpt(std::path::PathBuf, usize, String),
}

impl Attachment {
    /// How it shows in the chat.
    pub fn label(&self, root: &std::path::Path) -> String {
        let rel = |p: &std::path::Path| p.strip_prefix(root).unwrap_or(p).display().to_string();
        match self {
            Attachment::Path(p) => {
                let r = rel(p);
                if r.is_empty() {
                    ".".into()
                } else {
                    r
                }
            }
            Attachment::Excerpt(p, line, text) => {
                let last = line + text.lines().count().max(1) - 1;
                format!("{}:{line}-{last}", rel(p))
            }
        }
    }
}

/// `session/prompt`: the text, then what is attached.
pub fn prompt_params(session: &str, text: &str, attachments: &[Attachment]) -> Value {
    let mut blocks = vec![json!({ "type": "text", "text": text })];
    for a in attachments {
        match a {
            Attachment::Path(p) => {
                let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| p.display().to_string());
                blocks.push(json!({ "type": "resource_link", "uri": file_uri(p), "name": name }));
            }
            // Every agent takes text; embedded resources are optional.
            Attachment::Excerpt(p, line, text) => blocks.push(json!({
                "type": "text",
                "text": format!("From {} (starting at line {line}):\n```\n{text}\n```", p.display()),
            })),
        }
    }
    json!({ "sessionId": session, "prompt": blocks })
}

fn file_uri(p: &std::path::Path) -> String {
    let mut s = String::from("file://");
    for b in p.to_string_lossy().bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'/' | b'-' | b'_' | b'.' | b'~' => s.push(b as char),
            _ => s.push_str(&format!("%{b:02X}")),
        }
    }
    s
}

/// What a tool call is doing, for its icon.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ToolKind {
    Read,
    Edit,
    Delete,
    Move,
    Search,
    Execute,
    Think,
    Fetch,
    #[default]
    Other,
}

impl ToolKind {
    fn parse(s: &str) -> Self {
        match s {
            "read" => Self::Read,
            "edit" => Self::Edit,
            "delete" => Self::Delete,
            "move" => Self::Move,
            "search" => Self::Search,
            "execute" => Self::Execute,
            "think" => Self::Think,
            "fetch" => Self::Fetch,
            _ => Self::Other,
        }
    }

    pub fn word(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::Edit => "edit",
            Self::Delete => "delete",
            Self::Move => "move",
            Self::Search => "search",
            Self::Execute => "run",
            Self::Think => "think",
            Self::Fetch => "fetch",
            Self::Other => "tool",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ToolStatus {
    #[default]
    Pending,
    InProgress,
    Completed,
    Failed,
}

impl ToolStatus {
    fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "pending" => Self::Pending,
            "in_progress" => Self::InProgress,
            "completed" => Self::Completed,
            "failed" => Self::Failed,
            _ => return None,
        })
    }
}

/// A change to a file a tool call shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diff {
    pub path: String,
    /// `None`: a new file.
    pub old: Option<String>,
    pub new: String,
}

/// A tool call, or an update to one: only what was said is `Some`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ToolCall {
    pub id: String,
    pub title: Option<String>,
    pub kind: Option<ToolKind>,
    pub status: Option<ToolStatus>,
    /// Replaces the content when present.
    pub content: Option<(Vec<String>, Vec<Diff>)>,
    /// Files it touches: (path, line).
    pub locations: Option<Vec<(String, Option<u64>)>>,
    /// The command line, when the raw input carries one.
    pub command: Option<String>,
}

fn tool_call(v: &Value) -> ToolCall {
    let str_of = |k: &str| v.get(k).and_then(Value::as_str).map(str::to_string);
    let content = v.get("content").and_then(Value::as_array).map(|items| {
        let mut texts = Vec::new();
        let mut diffs = Vec::new();
        for item in items {
            match item.get("type").and_then(Value::as_str) {
                Some("diff") => diffs.push(Diff {
                    path: item.get("path").and_then(Value::as_str).unwrap_or_default().to_string(),
                    old: item.get("oldText").and_then(Value::as_str).map(str::to_string),
                    new: item.get("newText").and_then(Value::as_str).unwrap_or_default().to_string(),
                }),
                Some("content") => {
                    if let Some(t) = item.get("content").and_then(block_text) {
                        texts.push(t);
                    }
                }
                _ => {}
            }
        }
        (texts, diffs)
    });
    let locations = v.get("locations").and_then(Value::as_array).map(|l| {
        l.iter().filter_map(|x| Some((x.get("path")?.as_str()?.to_string(), x.get("line").and_then(Value::as_u64)))).collect()
    });
    let raw = v.get("rawInput");
    let command = raw.and_then(|r| r.get("command")).and_then(|c| match c {
        Value::String(s) => Some(s.clone()),
        Value::Array(a) => Some(a.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(" ")),
        _ => None,
    });
    ToolCall {
        id: str_of("toolCallId").unwrap_or_default(),
        title: str_of("title"),
        kind: v.get("kind").and_then(Value::as_str).map(ToolKind::parse),
        status: v.get("status").and_then(Value::as_str).and_then(ToolStatus::parse),
        content,
        locations,
        command,
    }
}

/// The text of a content block, or a word for what isn't text.
fn block_text(block: &Value) -> Option<String> {
    match block.get("type").and_then(Value::as_str)? {
        "text" => block.get("text").and_then(Value::as_str).map(str::to_string),
        "resource_link" => block.get("uri").and_then(Value::as_str).map(|u| format!("[{u}]")),
        "resource" => block.get("resource").and_then(|r| r.get("text")).and_then(Value::as_str).map(str::to_string),
        "image" => Some("[image]".into()),
        "audio" => Some("[audio]".into()),
        _ => None,
    }
}

/// A step of the agent's plan: (what, status — pending, in_progress, completed).
pub type PlanEntry = (String, String);

/// A `session/update` notification, as the chat shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Update {
    /// More of the agent's answer.
    Message(String),
    /// More of its reasoning.
    Thought(String),
    /// The user's message, replayed when a session is loaded.
    UserMessage(String),
    ToolCall(ToolCall),
    ToolUpdate(ToolCall),
    Plan(Vec<PlanEntry>),
    /// The session got a title.
    Title(String),
}

/// Parse `session/update` params into (session id, update); `None` for
/// kinds this client doesn't show.
pub fn update(params: &Value) -> Option<(String, Update)> {
    let session = params.get("sessionId")?.as_str()?.to_string();
    let u = params.get("update")?;
    let chunk = || u.get("content").and_then(block_text);
    let update = match u.get("sessionUpdate")?.as_str()? {
        "agent_message_chunk" => Update::Message(chunk()?),
        "agent_thought_chunk" => Update::Thought(chunk()?),
        "user_message_chunk" => Update::UserMessage(chunk()?),
        "tool_call" => Update::ToolCall(tool_call(u)),
        "tool_call_update" => Update::ToolUpdate(tool_call(u)),
        "plan" => Update::Plan(
            u.get("entries")?
                .as_array()?
                .iter()
                .filter_map(|e| {
                    Some((
                        e.get("content")?.as_str()?.to_string(),
                        e.get("status").and_then(Value::as_str).unwrap_or("pending").to_string(),
                    ))
                })
                .collect(),
        ),
        "session_info_update" => Update::Title(u.get("title")?.as_str()?.to_string()),
        _ => return None,
    };
    Some((session, update))
}

/// A choice the agent offers when it asks permission.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PermissionOption {
    pub id: String,
    pub name: String,
    /// allow_once, allow_always, reject_once or reject_always.
    pub kind: String,
}

impl PermissionOption {
    pub fn allows(&self) -> bool {
        self.kind.starts_with("allow")
    }
}

/// `session/request_permission`: (session, the tool call, the choices).
pub fn permission_request(params: &Value) -> Option<(String, ToolCall, Vec<PermissionOption>)> {
    let options = params
        .get("options")?
        .as_array()?
        .iter()
        .filter_map(|o| {
            Some(PermissionOption {
                id: o.get("optionId")?.as_str()?.to_string(),
                name: o.get("name")?.as_str()?.to_string(),
                kind: o.get("kind").and_then(Value::as_str).unwrap_or("allow_once").to_string(),
            })
        })
        .collect();
    Some((params.get("sessionId")?.as_str()?.to_string(), tool_call(params.get("toolCall")?), options))
}

/// The answer to a permission request: the option picked, or cancelled.
pub fn permission_result(option: Option<&str>) -> Value {
    match option {
        Some(id) => json!({ "outcome": { "outcome": "selected", "optionId": id } }),
        None => json!({ "outcome": { "outcome": "cancelled" } }),
    }
}

/// Why a turn ended, in words; `None` when it simply finished.
pub fn stop_reason(result: &Value) -> Option<&'static str> {
    match result.get("stopReason").and_then(Value::as_str)? {
        "end_turn" => None,
        "max_tokens" => Some("Stopped: the model's output limit was reached."),
        "max_turn_requests" => Some("Stopped: the agent reached its limit of steps for one turn."),
        "refusal" => Some("The model declined to continue."),
        "cancelled" => Some("Stopped."),
        _ => None,
    }
}

/// The lines `fs/read_text_file` asks for: from `line` (1-based), at most `limit`.
pub fn slice_lines(text: &str, line: Option<u64>, limit: Option<u64>) -> String {
    if line.is_none() && limit.is_none() {
        return text.to_string();
    }
    let start = line.unwrap_or(1).max(1) as usize - 1;
    let lines = text.split_inclusive('\n').skip(start);
    match limit {
        Some(n) => lines.take(n as usize).collect(),
        None => lines.collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::{Path, PathBuf};

    #[test]
    fn reads_agent_info() {
        let r = json!({"protocolVersion":1,"agentInfo":{"name":"opencode","title":"OpenCode","version":"1.2"},
            "authMethods":[{"id":"login","name":"Log in","description":"Run opencode auth login"}]});
        let info = agent_info(&r);
        assert_eq!((info.name.as_str(), info.version.as_str()), ("OpenCode", "1.2"));
        assert_eq!(info.auth_methods[0].1, "Log in");
        assert_eq!(agent_info(&json!({})), AgentInfo::default());
    }

    #[test]
    fn prompt_carries_text_links_and_excerpts() {
        let p = prompt_params(
            "s1",
            "explain",
            &[
                Attachment::Path(PathBuf::from("/w/my file.go")),
                Attachment::Excerpt(PathBuf::from("/w/a.go"), 10, "x := 1\ny := 2".into()),
            ],
        );
        assert_eq!(p["sessionId"], "s1");
        assert_eq!(p["prompt"][0], json!({"type":"text","text":"explain"}));
        assert_eq!(p["prompt"][1], json!({"type":"resource_link","uri":"file:///w/my%20file.go","name":"my file.go"}));
        assert!(p["prompt"][2]["text"].as_str().unwrap().contains("From /w/a.go (starting at line 10):\n```\nx := 1"));
        let root = Path::new("/w");
        assert_eq!(Attachment::Excerpt(PathBuf::from("/w/a.go"), 10, "x\ny".into()).label(root), "a.go:10-11");
        assert_eq!(Attachment::Path(PathBuf::from("/w/api")).label(root), "api");
        assert_eq!(Attachment::Path(PathBuf::from("/w")).label(root), ".");
    }

    #[test]
    fn parses_message_and_thought_chunks() {
        let n = json!({"sessionId":"s","update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"Hi"}}});
        assert_eq!(update(&n), Some(("s".into(), Update::Message("Hi".into()))));
        let n = json!({"sessionId":"s","update":{"sessionUpdate":"agent_thought_chunk","content":{"type":"text","text":"hm"}}});
        assert_eq!(update(&n).unwrap().1, Update::Thought("hm".into()));
        let n = json!({"sessionId":"s","update":{"sessionUpdate":"usage_update","used":1}});
        assert_eq!(update(&n), None);
    }

    #[test]
    fn parses_tool_calls_and_their_updates() {
        let n = json!({"sessionId":"s","update":{"sessionUpdate":"tool_call","toolCallId":"t1","title":"Edit cart.go",
            "kind":"edit","status":"pending","locations":[{"path":"/w/cart.go","line":12}],
            "content":[{"type":"diff","path":"/w/cart.go","oldText":"a","newText":"b"},
                       {"type":"content","content":{"type":"text","text":"done"}}]}});
        let Update::ToolCall(t) = update(&n).unwrap().1 else { panic!() };
        assert_eq!(t.id, "t1");
        assert_eq!(t.kind, Some(ToolKind::Edit));
        assert_eq!(t.status, Some(ToolStatus::Pending));
        assert_eq!(t.locations, Some(vec![("/w/cart.go".into(), Some(12))]));
        let (texts, diffs) = t.content.unwrap();
        assert_eq!(texts, ["done"]);
        assert_eq!(diffs, [Diff { path: "/w/cart.go".into(), old: Some("a".into()), new: "b".into() }]);

        let n = json!({"sessionId":"s","update":{"sessionUpdate":"tool_call_update","toolCallId":"t1","status":"completed"}});
        let Update::ToolUpdate(t) = update(&n).unwrap().1 else { panic!() };
        assert_eq!((t.status, t.title, t.content), (Some(ToolStatus::Completed), None, None));

        let n = json!({"sessionId":"s","update":{"sessionUpdate":"tool_call","toolCallId":"t2","title":"go test",
            "kind":"execute","rawInput":{"command":"go test ./..."}}});
        let Update::ToolCall(t) = update(&n).unwrap().1 else { panic!() };
        assert_eq!(t.command.as_deref(), Some("go test ./..."));
    }

    #[test]
    fn parses_plans_and_permissions() {
        let n = json!({"sessionId":"s","update":{"sessionUpdate":"plan","entries":[
            {"content":"Read the cart","priority":"high","status":"completed"},{"content":"Fix it","priority":"medium","status":"pending"}]}});
        assert_eq!(
            update(&n).unwrap().1,
            Update::Plan(vec![("Read the cart".into(), "completed".into()), ("Fix it".into(), "pending".into())])
        );
        let p = json!({"sessionId":"s","toolCall":{"toolCallId":"t1","title":"Edit cart.go","kind":"edit"},
            "options":[{"optionId":"once","name":"Allow","kind":"allow_once"},{"optionId":"no","name":"Reject","kind":"reject_once"}]});
        let (s, tool, options) = permission_request(&p).unwrap();
        assert_eq!((s.as_str(), tool.id.as_str(), options.len()), ("s", "t1", 2));
        assert!(options[0].allows() && !options[1].allows());
        assert_eq!(permission_result(Some("once")), json!({"outcome":{"outcome":"selected","optionId":"once"}}));
        assert_eq!(permission_result(None), json!({"outcome":{"outcome":"cancelled"}}));
    }

    #[test]
    fn stop_reasons_and_line_slices() {
        assert_eq!(stop_reason(&json!({"stopReason":"end_turn"})), None);
        assert_eq!(stop_reason(&json!({"stopReason":"cancelled"})), Some("Stopped."));
        let text = "a\nb\nc\nd\n";
        assert_eq!(slice_lines(text, None, None), text);
        assert_eq!(slice_lines(text, Some(2), Some(2)), "b\nc\n");
        assert_eq!(slice_lines(text, Some(4), None), "d\n");
        assert_eq!(slice_lines(text, Some(9), Some(1)), "");
    }
}
