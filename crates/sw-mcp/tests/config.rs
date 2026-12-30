#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // tests fail loudly by design

//! `config.toml` (PCND): every field required, none defaulted, unknown ones refused.

use sw_mcp::config::{Config, ConfigError};

const FULL: &str = r#"
server = "wss://synchronized.work/citadel"
device_slug = "macbook-pro"
sign_in_issuer = "work.avarok.net"
approval_mode_new_controller_hours = 24
ack_timeout_s = 600
reconnect_delay_s = 5
stun_servers = ["stun1.example.net:3478", "stun2.example.net:3478", "stun3.example.net:3478"]
log_level = "info"
harness = "stop_hook"
keystore = "file"

[rate]
per_kid_per_min = 10
pending_max = 50
refusals_per_min_before_pause = 3

[handoff]
working_max = 3
quiet_minutes = 20
no_answer_s = 120
remind_hours = 24
"#;

#[test]
fn the_full_config_parses_and_names_the_device_account() {
    let c = Config::parse(FULL).unwrap();
    assert_eq!(c.rate.per_kid_per_min, 10);
    let fp = sw_model::IdFp::parse("3foriftckvpoy2rh").unwrap();
    assert_eq!(
        c.device_username(&fp, "0a1b2c3d").unwrap(),
        "3foriftckvpoy2rh.macbook-pro-0a1b2c3d@synchronized.work"
    );
    assert_eq!(
        c.legacy_username(&fp).unwrap(),
        "3foriftckvpoy2rh.macbook-pro@synchronized.work"
    );
    let long = format!("device_slug = \"{}\"", "a".repeat(64));
    let c = Config::parse(&FULL.replace("device_slug = \"macbook-pro\"", &long)).unwrap();
    assert!(
        c.device_username(&fp, "0a1b2c3d").is_ok(),
        "the longest slug"
    );
}

#[test]
fn every_missing_field_is_named() {
    assert!(Config::parse(FULL).is_ok());
    for line in FULL.lines().filter(|l| l.contains(" = ")) {
        let field = line.split(" = ").next().unwrap();
        let without = FULL.replace(&format!("{line}\n"), "");
        let Err(ConfigError::Parse(why)) = Config::parse(&without) else {
            panic!("{field} was optional")
        };
        assert!(why.contains(field), "{field}: {why}");
    }
}

/// A file from before hand-offs still works, and says by leaving it out that there are none.
#[test]
fn hand_offs_are_configured_as_a_whole_or_not_at_all() {
    let (before, _) = FULL.split_once("[handoff]").unwrap();
    assert_eq!(Config::parse(before).unwrap().handoff, None);
    assert_eq!(Config::parse(FULL).unwrap().handoff.unwrap().working_max, 3);
    let none = FULL.replace("working_max = 3", "working_max = 0");
    let why = Config::parse(&none).unwrap_err().to_string();
    assert!(why.contains("handoff.working_max"), "{why}");
}

#[test]
fn unknown_fields_insecure_servers_and_zero_limits_are_refused() {
    assert!(Config::parse(&format!("{FULL}\nextra = 1\n")).is_err());
    assert!(
        Config::parse(&FULL.replace(
            "approval_mode_new_controller_hours = 24",
            "approval_mode_new_controller_hours = 24\ncolour = 1"
        ))
        .is_err()
    );
    let ws = FULL.replace("wss://synchronized.work", "ws://synchronized.work");
    assert!(matches!(
        Config::parse(&ws),
        Err(ConfigError::Invalid {
            field: "server",
            ..
        })
    ));
    let spoof = FULL.replace("wss://synchronized.work", "ws://127.0.0.1.evil.example");
    assert!(matches!(
        Config::parse(&spoof),
        Err(ConfigError::Invalid {
            field: "server",
            ..
        })
    ));
    let local = FULL.replace("wss://synchronized.work", "ws://127.0.0.1:8787");
    assert!(
        Config::parse(&local).is_ok(),
        "a loopback node may be plain ws://"
    );
    let zero = FULL.replace("per_kid_per_min = 10", "per_kid_per_min = 0");
    assert!(matches!(
        Config::parse(&zero),
        Err(ConfigError::Invalid {
            field: "rate.per_kid_per_min",
            ..
        })
    ));
    let two = FULL.replace(", \"stun3.example.net:3478\"", "");
    assert!(matches!(
        Config::parse(&two),
        Err(ConfigError::Invalid {
            field: "stun_servers",
            ..
        })
    ));
    let slug = FULL.replace("macbook-pro", "MacBook");
    assert!(matches!(
        Config::parse(&slug),
        Err(ConfigError::Invalid {
            field: "device_slug",
            ..
        })
    ));
}

#[test]
fn a_wss_node_must_verify_its_certificate_and_only_loopback_ws_goes_without() {
    use citadel_sdk::prelude::CertVerification;
    let c = Config::parse(FULL).unwrap();
    assert_eq!(c.cert_verification().unwrap(), CertVerification::Required);
    let local = FULL.replace(
        "wss://synchronized.work/citadel",
        "ws://127.0.0.1:8787/citadel",
    );
    assert_eq!(
        Config::parse(&local).unwrap().cert_verification().unwrap(),
        CertVerification::SelfSignedAccepted
    );
}

/// The config.toml every release ships (and install.sh installs) is one this sw-mcp accepts,
/// once its DEVICE_SLUG is replaced; left as shipped it is refused (the control).
#[test]
fn the_released_config_parses_once_its_device_slug_is_set() {
    let shipped = include_str!("../../../release/config.toml");
    let config = sw_mcp::config::Config::parse(&shipped.replace("DEVICE_SLUG", "laptop")).unwrap();
    assert_eq!(config.server, "wss://synchronized.work/citadel");
    assert_eq!(config.sign_in_issuer, "work.avarok.net");
    assert!(sw_mcp::config::Config::parse(shipped).is_err());
}

/// The published release before hand-offs must still start on a machine set up by this one, and
/// it refuses the section. Turned on, it is complete.
#[test]
fn the_released_config_has_hand_offs_off_and_ready_to_turn_on() {
    let shipped = include_str!("../../../release/config.toml").replace("DEVICE_SLUG", "laptop");
    assert_eq!(Config::parse(&shipped).unwrap().handoff, None);
    let (before, section) = shipped.split_once("#[handoff]").unwrap();
    let on = format!("{before}[handoff]{}", section.replace("\n#", "\n"));
    assert_eq!(Config::parse(&on).unwrap().handoff.unwrap().working_max, 3);
}
