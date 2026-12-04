//! The pipe to an agent: a child process, newline-delimited JSON-RPC.

use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::{Arc, Mutex, PoisonError};

use crossbeam_channel::{unbounded, Receiver};
use serde_json::{json, Value};

/// A JSON-RPC error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RpcError {
    pub code: i64,
    pub message: String,
}

/// What came from the agent.
#[derive(Debug, Clone, PartialEq)]
pub enum Incoming {
    /// The answer to a request of ours.
    Response {
        id: u64,
        result: Result<Value, RpcError>,
    },
    /// The agent asks something and waits: answer with [`Agent::respond`].
    Request {
        id: Value,
        method: String,
        params: Value,
    },
    Notification {
        method: String,
        params: Value,
    },
    /// The process ended; the last lines of its stderr say why.
    Exited(String),
}

/// A running agent.
pub struct Agent {
    child: Child,
    stdin: Mutex<ChildStdin>,
    incoming: Receiver<Incoming>,
    next_id: u64,
    stderr: Arc<Mutex<VecDeque<String>>>,
}

/// Lines of stderr kept for the "why did it stop" message.
const STDERR_LINES: usize = 12;

impl Agent {
    /// Start `program args…` in `cwd`. `wake` is called (from a reader
    /// thread) whenever something arrives.
    pub fn spawn(
        program: &str,
        args: &[String],
        cwd: &Path,
        env: &[(String, String)],
        wake: impl Fn() + Send + Sync + 'static,
    ) -> std::io::Result<Self> {
        let mut cmd = Command::new(program);
        cmd.args(args).current_dir(cwd).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        for (k, v) in env {
            cmd.env(k, v);
        }
        let mut child = cmd.spawn()?;
        let stdin = child.stdin.take().ok_or_else(|| std::io::Error::other("no stdin"))?;
        let stdout = child.stdout.take().ok_or_else(|| std::io::Error::other("no stdout"))?;
        let stderr_pipe = child.stderr.take().ok_or_else(|| std::io::Error::other("no stderr"))?;

        let stderr = Arc::new(Mutex::new(VecDeque::new()));
        let kept = stderr.clone();
        std::thread::Builder::new().name("qell-acp-stderr".into()).spawn(move || {
            for line in BufReader::new(stderr_pipe).lines().map_while(Result::ok) {
                log::debug!("agent: {line}");
                let mut k = kept.lock().unwrap_or_else(PoisonError::into_inner);
                if k.len() == STDERR_LINES {
                    k.pop_front();
                }
                k.push_back(line);
            }
        })?;

        let (tx, incoming) = unbounded();
        let kept = stderr.clone();
        std::thread::Builder::new().name("qell-acp-reader".into()).spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if line.trim().is_empty() {
                    continue;
                }
                match serde_json::from_str::<Value>(&line) {
                    Ok(v) => {
                        if let Some(msg) = classify(v) {
                            if tx.send(msg).is_err() {
                                return;
                            }
                            wake();
                        }
                    }
                    Err(e) => {
                        log::warn!("agent wrote something that isn't JSON ({e}): {}", line.chars().take(200).collect::<String>())
                    }
                }
            }
            // Give stderr a moment to be read to its end.
            std::thread::sleep(std::time::Duration::from_millis(80));
            let why = kept.lock().unwrap_or_else(PoisonError::into_inner).iter().cloned().collect::<Vec<_>>().join("\n");
            let _ = tx.send(Incoming::Exited(why));
            wake();
        })?;

        Ok(Self { child, stdin: Mutex::new(stdin), incoming, next_id: 1, stderr })
    }

    fn write(&self, msg: &Value) {
        let mut stdin = self.stdin.lock().unwrap_or_else(PoisonError::into_inner);
        // A closed pipe shows up as `Exited` from the reader.
        let _ = writeln!(stdin, "{msg}").and_then(|_| stdin.flush());
    }

    /// Send a request; its answer arrives as [`Incoming::Response`] with this id.
    pub fn request(&mut self, method: &str, params: Value) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        self.write(&json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }));
        id
    }

    pub fn notify(&self, method: &str, params: Value) {
        self.write(&json!({ "jsonrpc": "2.0", "method": method, "params": params }));
    }

    /// Answer a request of the agent's.
    pub fn respond(&self, id: &Value, result: Result<Value, RpcError>) {
        match result {
            Ok(result) => self.write(&json!({ "jsonrpc": "2.0", "id": id, "result": result })),
            Err(e) => self.write(&json!({ "jsonrpc": "2.0", "id": id, "error": { "code": e.code, "message": e.message } })),
        }
    }

    /// What arrived since the last call.
    pub fn poll(&self) -> Vec<Incoming> {
        self.incoming.try_iter().collect()
    }

    /// The last lines the agent wrote to stderr.
    pub fn stderr(&self) -> String {
        self.stderr.lock().unwrap_or_else(PoisonError::into_inner).iter().cloned().collect::<Vec<_>>().join("\n")
    }
}

impl Drop for Agent {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn classify(v: Value) -> Option<Incoming> {
    let method = v.get("method").and_then(Value::as_str).map(str::to_string);
    let id = v.get("id").filter(|i| !i.is_null()).cloned();
    let params = v.get("params").cloned().unwrap_or(Value::Null);
    match (method, id) {
        (Some(method), Some(id)) => Some(Incoming::Request { id, method, params }),
        (Some(method), None) => Some(Incoming::Notification { method, params }),
        (None, Some(id)) => {
            let id = id.as_u64()?;
            let result = match v.get("error") {
                Some(e) if !e.is_null() => Err(RpcError {
                    code: e.get("code").and_then(Value::as_i64).unwrap_or(0),
                    message: e.get("message").and_then(Value::as_str).unwrap_or("error").to_string(),
                }),
                _ => Ok(v.get("result").cloned().unwrap_or(Value::Null)),
            };
            Some(Incoming::Response { id, result })
        }
        (None, None) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tells_responses_requests_and_notifications_apart() {
        assert_eq!(
            classify(json!({"jsonrpc":"2.0","id":3,"result":{"ok":true}})),
            Some(Incoming::Response { id: 3, result: Ok(json!({"ok":true})) })
        );
        assert_eq!(
            classify(json!({"jsonrpc":"2.0","id":4,"error":{"code":-32000,"message":"Authentication required"}})),
            Some(Incoming::Response { id: 4, result: Err(RpcError { code: -32000, message: "Authentication required".into() }) })
        );
        assert_eq!(
            classify(json!({"jsonrpc":"2.0","id":"a1","method":"fs/read_text_file","params":{"path":"/x"}})),
            Some(Incoming::Request { id: json!("a1"), method: "fs/read_text_file".into(), params: json!({"path":"/x"}) })
        );
        assert_eq!(
            classify(json!({"jsonrpc":"2.0","method":"session/update","params":{}})),
            Some(Incoming::Notification { method: "session/update".into(), params: json!({}) })
        );
    }

    #[cfg(unix)]
    #[test]
    fn talks_to_a_process_and_notices_it_ending() {
        // An "agent" that answers one request, then fails.
        let script =
            r#"read line; echo '{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":1}}'; echo 'no API key' >&2; exit 3"#;
        let (tx, rx) = std::sync::mpsc::channel();
        let mut agent = Agent::spawn("sh", &["-c".into(), script.into()], Path::new("."), &[], move || {
            let _ = tx.send(());
        })
        .unwrap();
        assert_eq!(agent.request("initialize", json!({})), 1);
        let mut got = Vec::new();
        while got.len() < 2 {
            rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap();
            got.extend(agent.poll());
        }
        assert_eq!(got[0], Incoming::Response { id: 1, result: Ok(json!({"protocolVersion":1})) });
        assert_eq!(got[1], Incoming::Exited("no API key".into()));
    }

    #[test]
    fn a_missing_program_is_an_error() {
        assert!(Agent::spawn("qell-no-such-agent", &[], Path::new("."), &[], || {}).is_err());
    }
}
