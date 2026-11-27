#![cfg(target_os = "linux")]

use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

const BIN: &str = env!("CARGO_BIN_EXE_local-llm-notebook");

struct Client {
    child: Child,
    input: Option<ChildStdin>,
    output: Receiver<String>,
}

impl Client {
    fn start(data: &Path) -> Self {
        let mut child = Command::new(BIN)
            .arg("mcp")
            .env("XDG_DATA_HOME", data)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let input = child.stdin.take();
        let stdout = child.stdout.take().unwrap();
        let (sender, output) = mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if sender.send(line).is_err() {
                    return;
                }
            }
        });
        Self {
            child,
            input,
            output,
        }
    }

    fn request(&mut self, request: Value) -> Value {
        let input = self.input.as_mut().unwrap();
        writeln!(input, "{request}").unwrap();
        let response = self.output.recv_timeout(Duration::from_secs(8)).unwrap();
        let response: Value = serde_json::from_str(&response).unwrap();
        assert_eq!(response["id"], request["id"]);
        assert!(response.get("error").is_none(), "{response}");
        response
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn connected(data: &Path) -> Value {
    let output = Command::new(BIN)
        .args(["agents", "--json"])
        .env("XDG_DATA_HOME", data)
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    serde_json::from_slice(&output.stdout).unwrap()
}

#[test]
fn lists_legacy_and_modern_clients_and_ignores_a_killed_session() {
    let data = tempfile::tempdir().unwrap();
    let mut legacy = Client::start(data.path());
    assert_eq!(connected(data.path()), json!([]));
    legacy.request(json!({
        "jsonrpc":"2.0", "id":1, "method":"initialize",
        "params":{"protocolVersion":"2025-11-25","capabilities":{},
                  "clientInfo":{"name":"Claude de teste","version":"1.2"}}
    }));
    writeln!(
        legacy.input.as_mut().unwrap(),
        "{}",
        json!({"jsonrpc":"2.0","method":"notifications/initialized"})
    )
    .unwrap();
    legacy.request(json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}));

    let mut modern = Client::start(data.path());
    modern.request(json!({
        "jsonrpc":"2.0","id":3,"method":"tools/list",
        "params":{"_meta":{
            "io.modelcontextprotocol/protocolVersion":"2026-07-28",
            "io.modelcontextprotocol/clientInfo":{"name":"Codex de teste","version":"2.1"},
            "io.modelcontextprotocol/clientCapabilities":{}
        }}
    }));
    let agents = connected(data.path());
    assert_eq!(agents.as_array().unwrap().len(), 2);
    assert_eq!(agents[0]["name"], "Claude de teste");
    assert_eq!(agents[0]["version"], "1.2");
    assert_eq!(agents[1]["name"], "Codex de teste");

    modern.child.kill().unwrap();
    modern.child.wait().unwrap();
    assert_eq!(connected(data.path()).as_array().unwrap().len(), 1);
    drop(legacy);
    assert_eq!(connected(data.path()), json!([]));
}
