//! The machine `sw-mcp setup` works on: the platform's service tools, `claude`, and the daemon.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio as Pipe};
use std::time::Duration;

use serde_json::Value;

use crate::cli_sign_in::{Issuer, account_of, grouped};
use crate::config::Config;
use crate::home::Home;
use crate::ipc::{Request, call_async};
use crate::setup::{ClaudeCode, Host, Listed, MCP_NAME, Machines};
use crate::signin::sign_in_of;
use crate::terminal::{Stdio, Terminal};

#[derive(Debug)]
struct ThisMachine {
    home: Home,
    config: Config,
    /// `--home`, when the person gave one: what they start must use it too.
    explicit_home: bool,
}

fn quiet(program: impl AsRef<OsStr>, args: &[String]) -> std::io::Result<Output> {
    Command::new(program)
        .args(args)
        .stdin(Pipe::null())
        .output()
}

fn strings(args: &[&str]) -> Vec<String> {
    args.iter().map(|a| (*a).to_owned()).collect()
}

impl ThisMachine {
    fn claude() -> Option<PathBuf> {
        let home = std::env::home_dir();
        let path = std::env::var_os("PATH");
        crate::programs::claude(path.as_deref(), home.as_deref(), Path::is_file)
    }

    /// `claude mcp add ...` for this binary by its full path, so that it works whatever `PATH` a
    /// session has.
    fn claude_args(&self) -> Result<Vec<String>, String> {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let mut args = strings(&["mcp", "add", "--scope", "user", MCP_NAME, "--"]);
        args.push(exe.to_string_lossy().into_owned());
        if self.explicit_home {
            let home = std::path::absolute(self.home.root()).map_err(|e| e.to_string())?;
            args.extend(["--home".into(), home.to_string_lossy().into_owned()]);
        }
        args.extend(strings(&["serve", "--channel"]));
        Ok(args)
    }
}

impl Host for ThisMachine {
    fn account(&mut self) -> Option<String> {
        use sw_protocol::ports::IdentityPort as _;
        let keys = crate::store::load_keys(&self.home).ok()?;
        let signed_in = sign_in_of(&self.home, &keys, crate::daemon::now_ms()).ok()?;
        let id = crate::adapters::CitadelIdentity
            .id_fp(&signed_in.identity_pk)
            .ok()?;
        Some(grouped(id.as_str()))
    }

    async fn sign_in(&mut self, t: &mut impl Terminal) -> Result<String, String> {
        let mut issuer = Issuer {
            home: &self.home,
            config: &self.config,
        };
        account_of(&crate::cli_sign_in::run(t, &mut issuer).await?)
    }

    fn service_installed(&mut self) -> Result<bool, String> {
        crate::service::installed(self.home.root())
    }

    async fn runs_another_build(&mut self) -> bool {
        let asked = call_async(self.home.ipc().clone(), Request::Devices, 0).await;
        // One that does not answer is starting or stopped, which the last step reports.
        asked.is_ok_and(|v| v.get("version").and_then(Value::as_str) != Some(crate::VERSION))
    }

    fn install_service(&mut self) -> Result<bool, String> {
        crate::service::install(self.home.root())
    }

    fn lingers(&mut self) -> Option<bool> {
        if !cfg!(target_os = "linux") {
            return None;
        }
        let user = std::env::var("USER").ok()?;
        let asked = strings(&["show-user", &user, "--property=Linger", "--value"]);
        let out = quiet("loginctl", &asked).ok()?;
        match String::from_utf8_lossy(&out.stdout).trim() {
            "yes" => Some(true),
            "no" => Some(false),
            _ => None,
        }
    }

    fn linger(&mut self) -> Result<(), String> {
        let out = quiet("loginctl", &strings(&["enable-linger"])).map_err(|e| e.to_string())?;
        if out.status.success() {
            return Ok(());
        }
        Err("this needs an administrator: sudo loginctl enable-linger $USER".into())
    }

    fn claude_code(&mut self) -> ClaudeCode {
        let Some(claude) = Self::claude() else {
            return ClaudeCode::Missing;
        };
        match quiet(claude, &strings(&["mcp", "get", MCP_NAME])) {
            Err(_) => ClaudeCode::Missing,
            Ok(out) if out.status.success() => ClaudeCode::Added,
            Ok(_) => ClaudeCode::NotAdded,
        }
    }

    fn add_to_claude_code(&mut self) -> Result<(), String> {
        let claude = Self::claude().ok_or("there is no `claude` command here")?;
        let out = quiet(claude, &self.claude_args()?).map_err(|e| e.to_string())?;
        if out.status.success() {
            return Ok(());
        }
        Err(String::from_utf8_lossy(&out.stderr).trim().to_owned())
    }

    fn claude_command(&self) -> String {
        let quoted = |a: String| match a.contains(' ') {
            true => format!("\"{a}\""),
            false => a,
        };
        match self.claude_args() {
            Ok(args) => {
                let args: Vec<String> = args.into_iter().map(quoted).collect();
                let claude = Self::claude().unwrap_or_else(|| "claude".into());
                format!(
                    "{} {}",
                    quoted(claude.display().to_string()),
                    args.join(" ")
                )
            }
            Err(e) => e,
        }
    }

    async fn machines(&mut self) -> Result<Machines, String> {
        let v = call_async(self.home.ipc().clone(), Request::Devices, 0).await?;
        let device = |d: &Value| {
            Some(Listed {
                name: d.get("name")?.as_str()?.to_owned(),
                this: d.get("this_device")?.as_bool()?,
                app: d.get("kind").and_then(Value::as_str) == Some("app"),
            })
        };
        let devices = v.get("devices").and_then(Value::as_array);
        Ok(Machines {
            online: v.get("online").and_then(Value::as_bool) == Some(true),
            devices: devices.into_iter().flatten().filter_map(device).collect(),
        })
    }

    async fn pause(&mut self) {
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
}

pub async fn setup(
    home: Home,
    config: Config,
    explicit_home: bool,
    yes: bool,
) -> Result<(), String> {
    let mut machine = ThisMachine {
        home,
        config,
        explicit_home,
    };
    crate::setup::run(&mut Stdio { to_stderr: false }, &mut machine, yes).await
}
