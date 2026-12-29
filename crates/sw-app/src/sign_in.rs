//! Where and as whom the App signs in: every value stated, as in [`crate::config`].

use citadel_identity::MlDsa65Pk;
use data_encoding::BASE64URL_NOPAD;
use sw_app_core::talk::SignInConfig;

use crate::config::POLL_HOST;

/// Who vouches for this app's keys. The app does not reach it: a workspace served from this
/// address lets no app send to its own page's host.
pub const ISSUER: &str = "work.avarok.net";
/// The key [`ISSUER`] signs with: the one this repository pins for the node, whose published
/// value `xtask issuer-key` compares.
const ISSUER_KEY: [u8; ISSUER_KEY_CHARS] = toml_text(
    include_bytes!("../../../wrangler.toml"),
    b"\nSW_SIGN_IN_ISSUER_PK = \"",
);
/// An ML-DSA-65 key's 1952 bytes in base64url.
const ISSUER_KEY_CHARS: usize = 2603;
/// Where the sign-in page goes once the code is shown (its allowlist names this address).
pub const SIGN_IN_RETURN: &str = "https://work.avarok.net/sign-in/code";
/// What the member's other devices call this app: added for a page, and for themselves alone.
pub const DEVICE_NAME: &str = "citadel-app";
pub const PERSONAL_DEVICE_NAME: &str = "citadel-app-me";

/// `None`: [`ISSUER_KEY`] is no key, which a test here refuses.
pub fn sign_in_config(personal: bool) -> Option<SignInConfig> {
    let key = BASE64URL_NOPAD.decode(&ISSUER_KEY).ok()?;
    let name = if personal {
        PERSONAL_DEVICE_NAME
    } else {
        DEVICE_NAME
    };
    Some(SignInConfig {
        issuer: ISSUER.to_owned(),
        issuer_key: MlDsa65Pk::from_bytes(&key).ok()?,
        through: POLL_HOST.to_owned(),
        return_url: SIGN_IN_RETURN.to_owned(),
        device_name: name.to_owned(),
    })
}

/// The `N` bytes after `name` and up to a quote. Of the file, only they are in the module; a
/// file without them does not compile.
const fn toml_text<const N: usize>(file: &[u8], name: &[u8]) -> [u8; N] {
    let mut at = 0;
    let mut same = 0;
    while same < name.len() {
        same = if file[at + same] == name[same] {
            same + 1
        } else {
            at += 1;
            0
        };
    }
    let mut text = [0; N];
    let mut n = 0;
    while n < N {
        text[n] = file[at + same + n];
        n += 1;
    }
    assert!(file[at + same + N] == b'"', "a value of another length");
    text
}
