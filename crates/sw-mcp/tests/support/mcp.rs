//! The shipped binary as its users drive it: `sw-mcp <command>`, and `serve` over MCP.
#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::process::Stdio;
use std::time::Duration;

use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Lines};
use tokio::process::{Child, ChildStdout, Command};

const BIN: &str = env!("CARGO_BIN_EXE_sw-mcp");
/// `sw-mcp --home <home> <args>`, killed with its handle.
pub fn sw(home: &std::path::Path, args: &[&str]) -> Command {
    let mut c = Command::new(BIN);
    c.arg("--home").arg(home).args(args).kill_on_drop(true);
    c
}

/// The shipped `sw-mcp serve`, driven over stdio as a coding agent drives it.
pub struct Mcp {
    pub child: Child,
    lines: Lines<BufReader<ChildStdout>>,
    next_id: u64,
}

impl Mcp {
    /// Starts a session whose working directory is `cwd`; answers with the `initialize` result.
    pub async fn start(
        home: &std::path::Path,
        cwd: &std::path::Path,
        channel: bool,
    ) -> (Self, Value) {
        let args: &[&str] = if channel { &["--channel"] } else { &[] };
        Self::start_as(home, cwd, "wake-test", args).await
    }

    /// The same for a client that calls itself `client`, with more arguments to `serve`.
    pub async fn start_as(
        home: &std::path::Path,
        cwd: &std::path::Path,
        client: &str,
        args: &[&str],
    ) -> (Self, Value) {
        let args = [&["serve"], args].concat();
        let mut child = sw(home, &args)
            .current_dir(cwd)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let lines = BufReader::new(child.stdout.take().unwrap()).lines();
        let mut mcp = Self {
            child,
            lines,
            next_id: 1,
        };
        mcp.send(
            json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
            "protocolVersion": "2025-06-18", "capabilities": {},
            "clientInfo": {"name": client, "version": "0"}}}),
        )
        .await;
        let init = mcp.until(30, |m| m["id"] == json!(1)).await;
        mcp.send(json!({"jsonrpc": "2.0", "method": "notifications/initialized"}))
            .await;
        (mcp, init)
    }

    pub async fn send(&mut self, v: Value) {
        let stdin = self.child.stdin.as_mut().unwrap();
        stdin.write_all(format!("{v}\n").as_bytes()).await.unwrap();
        stdin.flush().await.unwrap();
    }

    pub async fn until(&mut self, secs: u64, want: impl Fn(&Value) -> bool) -> Value {
        tokio::time::timeout(Duration::from_secs(secs), async {
            loop {
                let line = self.lines.next_line().await.unwrap().expect("serve exited");
                let v: Value = serde_json::from_str(&line).unwrap();
                if want(&v) {
                    return v;
                }
            }
        })
        .await
        .expect("no such MCP message in time")
    }

    /// Calls a tool; `Err` holds the text of a tool error.
    pub async fn tool(&mut self, name: &str, args: Value) -> Result<Value, String> {
        self.next_id += 1;
        let id = self.next_id;
        self.send(json!({"jsonrpc": "2.0", "id": id, "method": "tools/call",
            "params": {"name": name, "arguments": args}}))
            .await;
        let answer = self.until(60, |m| m["id"] == json!(id)).await;
        let result = &answer["result"];
        let text = result["content"][0]["text"]
            .as_str()
            .unwrap_or_else(|| panic!("{name}: {answer}"));
        if result["isError"] == json!(true) {
            return Err(text.to_owned());
        }
        Ok(serde_json::from_str(text).unwrap())
    }

    /// Calls a tool until it answers Ok and `done` accepts it.
    pub async fn tool_until(
        &mut self,
        name: &str,
        args: Value,
        done: impl Fn(&Value) -> bool,
    ) -> Value {
        let deadline = std::time::Instant::now() + Duration::from_secs(120);
        loop {
            let last = self.tool(name, args.clone()).await;
            if let Ok(v) = &last
                && done(v)
            {
                return v.clone();
            }
            assert!(std::time::Instant::now() < deadline, "{name}: {last:?}");
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
    }
}

/// Runs a command to its end: exit status and the JSON it printed.
pub async fn run(home: &std::path::Path, args: &[&str]) -> (Option<i32>, Value) {
    let out = sw(home, args).output().await.unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    let v =
        serde_json::from_str(&text).unwrap_or_else(|_| json!(String::from_utf8_lossy(&out.stderr)));
    (out.status.code(), v)
}
