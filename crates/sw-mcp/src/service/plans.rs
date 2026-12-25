//! The login service of each platform, as text and commands.

use std::path::Path;

use super::{Plan, Step};

/// The launchd label and systemd unit's name.
pub const LABEL: &str = "work.synchronized.sw-mcp";
const RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";

fn step(program: &'static str, args: &[&str]) -> Step {
    Step {
        program,
        args: args.iter().map(|a| (*a).to_owned()).collect(),
        optional: false,
    }
}

fn optional(program: &'static str, args: &[&str]) -> Step {
    Step {
        optional: true,
        ..step(program, args)
    }
}

fn xml(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// A LaunchAgent in `dir`, in the login session of user `uid`.
pub fn launchd(exe: &Path, home: &Path, dir: &Path, uid: &str) -> Plan {
    let path = dir.join(format!("{LABEL}.plist"));
    let args: String = [
        &*exe.to_string_lossy(),
        "--home",
        &*home.to_string_lossy(),
        "daemon",
    ]
    .iter()
    .map(|a| format!("    <string>{}</string>\n", xml(a)))
    .collect();
    let text = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key>
  <string>{LABEL}</string>
  <key>ProgramArguments</key>
  <array>
{args}  </array>
  <key>RunAtLoad</key>
  <true/>
  <key>KeepAlive</key>
  <true/>
  <key>ThrottleInterval</key>
  <integer>30</integer>
</dict>
</plist>
"#
    );
    let (domain, target) = (format!("gui/{uid}"), format!("gui/{uid}/{LABEL}"));
    let file = path.to_string_lossy().into_owned();
    Plan {
        file: Some((path, text)),
        install: vec![
            optional("launchctl", &["bootout", &target]),
            step("launchctl", &["bootstrap", &domain, &file]),
        ],
        uninstall: vec![optional("launchctl", &["bootout", &target])],
        status: step("launchctl", &["print", &target]),
        starts_now: true,
        note: "sw-mcp is running and starts at every login.",
    }
}

/// A systemd user unit in `dir`.
pub fn systemd(exe: &Path, home: &Path, dir: &Path) -> Plan {
    // In a unit, `%` starts a specifier and quotes group an argument.
    let quoted = |p: &Path| {
        let text = p.to_string_lossy().replace('\\', r"\\");
        format!("\"{}\"", text.replace('"', "\\\"").replace('%', "%%"))
    };
    let text = format!(
        "[Unit]\nDescription=synchronized.work device (sw-mcp)\n\n[Service]\nExecStart={} --home {} daemon\nRestart=always\nRestartSec=30\n\n[Install]\nWantedBy=default.target\n",
        quoted(exe),
        quoted(home)
    );
    let unit = format!("{LABEL}.service");
    Plan {
        file: Some((dir.join(&unit), text)),
        install: vec![
            step("systemctl", &["--user", "daemon-reload"]),
            step("systemctl", &["--user", "enable", &unit]),
            step("systemctl", &["--user", "restart", &unit]),
        ],
        uninstall: vec![optional(
            "systemctl",
            &["--user", "disable", "--now", &unit],
        )],
        status: step("systemctl", &["--user", "--no-pager", "status", &unit]),
        starts_now: true,
        note: "sw-mcp is running and starts at every login. On a machine nobody logs in to, also run: loginctl enable-linger",
    }
}

/// The user's own Run key: no administrator needed. `conhost --headless` keeps a console
/// window from opening.
pub fn windows(exe: &Path, home: &Path) -> Plan {
    let run = format!(
        "conhost.exe --headless \"{}\" --home \"{}\" daemon",
        exe.display(),
        home.display()
    );
    Plan {
        file: None,
        install: vec![step(
            "reg",
            &[
                "add", RUN_KEY, "/v", LABEL, "/t", "REG_SZ", "/d", &run, "/f",
            ],
        )],
        uninstall: vec![optional("reg", &["delete", RUN_KEY, "/v", LABEL, "/f"])],
        status: step("reg", &["query", RUN_KEY, "/v", LABEL]),
        starts_now: false,
        note: "sw-mcp starts at every sign-in to Windows. To start it now: sw-mcp daemon",
    }
}
