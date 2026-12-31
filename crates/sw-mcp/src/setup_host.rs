//! The machine `sw-mcp setup` works on: the platform's service tools, `claude`, and the daemon.

use std::ffi::OsStr;
use std::process::{Command, Output, Stdio as Pipe};
use std::time::Duration;

use serde_json::Value;

use crate::cli_sign_in::{Issuer, account_of, grouped};
use crate::config::Config;
use crate::home::Home;
use crate::ipc::{Request, call_async};
use crate::setup::{Host, Listed, Machines};
use crate::setup_agents::{Agent, Standing};
use crate::setup_agents_host::{Place, pasteable};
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
    fn place() -> Result<Place, String> {
        Ok(Place {
            home: std::env::home_dir().ok_or("this user has no home directory")?,
            path: std::env::var_os("PATH"),
            others: crate::programs::for_everyone(),
        })
    }

    /// What starts the server for `agent`: this binary by its full path, so that it works
    /// whatever `PATH` a session has.
    fn server(&self, agent: Agent) -> Result<Vec<String>, String> {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let mut program = vec![exe.to_string_lossy().into_owned()];
        if self.explicit_home {
            let home = std::path::absolute(self.home.root()).map_err(|e| e.to_string())?;
            program.extend(["--home".into(), home.to_string_lossy().into_owned()]);
        }
        Ok(agent.server(&program))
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

    async fn agent(&mut self, agent: Agent) -> Standing {
        match Self::place() {
            Ok(place) => place.standing(agent).await,
            Err(e) => Standing::Unclear(e),
        }
    }

    async fn add_to(&mut self, agent: Agent) -> Result<(), String> {
        let server = self.server(agent)?;
        Self::place()?.add(agent, &server).await
    }

    fn by_hand(&self, agent: Agent) -> String {
        let said = || {
            let server = self.server(agent)?;
            let Some(args) = agent.add_args(&server) else {
                return Ok(format!(
                    "put this {}",
                    agent.entry(&server).unwrap_or_default()
                ));
            };
            let program = Self::place()?.program(agent);
            let program = program.map_or_else(|| agent.program().into(), |p| p.typed);
            Ok(pasteable(program.as_os_str(), &args))
        };
        said().unwrap_or_else(|e: String| e)
    }

    fn has_grok_bot(&self) -> bool {
        Self::place().is_ok_and(|p| p.has_grok_bot())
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
            offline_because: v
                .get("offline_because")
                .and_then(Value::as_str)
                .map(str::to_owned),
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
