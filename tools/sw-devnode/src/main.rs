//! A test-only synchronized.work node for another repository's CI (never a deployment):
//!
//! `sw-devnode serve <port> [--bind <ip>] [--tcp-port <port>] [--status-port <port>]
//! [--server-seed <hex>]` runs the production sw-node kernel natively on
//! `ws://<bind>:<port>/citadel` (bind 127.0.0.1 unless told), in memory, provisioned with
//! wrangler.toml's `[vars]` and these published test values: the server and OPRF seeds of
//! `tools/onboard-e2e.sh` (or, with `--server-seed`, a server seed of
//! `fixtures/identity-kat.json`, and no other), the C0 KAT sign-in issuer
//! (`fixtures/sign-in-kat.json`), loopback STUN. Each listener's port can be fixed (0 or
//! absent: a free one). It prints `status <addr>`, then `ready ws://<bind>:<port>/citadel`
//! once it accepts sessions.
//!
//! `sw-devnode status <host:port>` prints what the node at that status address holds:
//! `{"accounts":N,"sessions":M}` (registered accounts, C2S sessions in progress).
//!
//! `sw-devnode home <dir> <port> <person-seed-hex> [name]` writes a signed-in sw-mcp home for the
//! Person whose identity seed is the 32 bytes given, pointed at that node; it prints the
//! Person's `id_fp`. The Device is called `dev` unless named. Then the real `sw-mcp --home <dir>` runs against it.
//!
//! `sw-devnode app <port> <person-seed-hex> <net.host hosts>` holds the Citadel App's session to
//! that node on stdin and stdout, for a browser test of the App ([`app`]).

#[cfg(target_arch = "wasm32")]
fn main() {}

#[cfg(not(target_arch = "wasm32"))]
mod app;
#[cfg(not(target_arch = "wasm32"))]
mod fetch;
#[cfg(not(target_arch = "wasm32"))]
mod home;
#[cfg(not(target_arch = "wasm32"))]
mod options;
#[cfg(not(target_arch = "wasm32"))]
mod refusals;
#[cfg(not(target_arch = "wasm32"))]
mod serve;
#[cfg(not(target_arch = "wasm32"))]
mod status;

#[cfg(not(target_arch = "wasm32"))]
fn main() -> std::process::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let outcome = match args
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        ["serve", rest @ ..] => options::serve(rest).and_then(serve::run),
        ["status", addr] => status::read(addr),
        ["home", dir, port, seed] => port_of(port).and_then(|p| home::write(dir, p, seed, "dev")),
        ["home", dir, port, seed, name] => {
            port_of(port).and_then(|p| home::write(dir, p, seed, name))
        }
        ["app", port, seed, hosts] => port_of(port).and_then(|p| app::run(p, seed, hosts)),
        _ => Err(
            "usage: sw-devnode serve <port> [options] | status <host:port> | home <dir> <port> \
             <person-seed-hex> [name] | app <port> <person-seed-hex> <net.host hosts>"
                .into(),
        ),
    };
    match outcome {
        Ok(line) => {
            println!("{line}");
            std::process::ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("sw-devnode: {e}");
            std::process::ExitCode::FAILURE
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn port_of(s: &str) -> Result<u16, String> {
    s.parse().map_err(|e| format!("port {s:?}: {e}"))
}

/// The C0 KAT sign-in issuer: a published test key, never a production one.
#[cfg(not(target_arch = "wasm32"))]
fn kat_issuer() -> Result<citadel_identity::ServerKey, String> {
    let kat: serde_json::Value =
        serde_json::from_str(include_str!("../../../fixtures/sign-in-kat.json"))
            .map_err(|e| e.to_string())?;
    let seed = kat["issuer"]["key"]["seed_hex"]
        .as_str()
        .ok_or("the KAT names no issuer seed")?;
    Ok(citadel_identity::ServerKey::from_seed(&seed32(seed)?))
}

#[cfg(not(target_arch = "wasm32"))]
fn seed32(hex: &str) -> Result<[u8; 32], String> {
    let bytes = data_encoding::HEXLOWER_PERMISSIVE
        .decode(hex.as_bytes())
        .map_err(|e| format!("seed: {e}"))?;
    bytes
        .try_into()
        .map_err(|_| "a seed is 32 bytes (64 hex digits)".into())
}
