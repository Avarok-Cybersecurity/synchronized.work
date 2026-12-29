//! `xtask issuer-key <document>`: the key wrangler.toml pins for work.avarok.net
//! (`SW_SIGN_IN_ISSUER_PK`) is the one its `/.well-known/citadel` publishes. The node and the app
//! take sign-ins from that key alone, so when it changes this fails before a person's sign-in does.

use std::path::Path;

use serde_json::Value;
use toml::Table;

use crate::plan::WRANGLER;

const ISSUER: &str = "work.avarok.net";
const PINNED: &str = "SW_SIGN_IN_ISSUER_PK";

pub fn run(root: &Path, args: &[String]) -> Result<String, String> {
    let [document] = args else {
        return Err(format!(
            "usage: xtask issuer-key <a file with https://{ISSUER}/.well-known/citadel>"
        ));
    };
    let read =
        |path: &Path| std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()));
    check(&read(&root.join(WRANGLER))?, &read(Path::new(document))?)
}

fn check(wrangler: &str, document: &str) -> Result<String, String> {
    let wrangler: Table = wrangler.parse().map_err(|e| format!("{WRANGLER}: {e}"))?;
    let pinned = wrangler
        .get("vars")
        .and_then(|v| v.get(PINNED)?.as_str())
        .ok_or_else(|| format!("{WRANGLER}: no {PINNED}"))?;
    let document: Value =
        serde_json::from_str(document).map_err(|e| format!("the published document: {e}"))?;
    if document["canonical_domain"] != ISSUER {
        return Err(format!("the published document is not {ISSUER}'s"));
    }
    if document["server_key"]["pk"] != pinned {
        return Err(format!(
            "{ISSUER} publishes another key than {PINNED}: pin the new one here, deploy the node \
             and release the app"
        ));
    }
    Ok(format!("issuer-key: PASS ({ISSUER} publishes {PINNED})"))
}

#[cfg(test)]
mod tests {
    use super::check;

    const WRANGLER: &str = "[vars]\nSW_SIGN_IN_ISSUER_PK = \"abc\"\n";

    fn document(domain: &str, key: &str) -> String {
        serde_json::json!({ "canonical_domain": domain, "server_key": { "pk": key } }).to_string()
    }

    #[test]
    fn the_published_key_is_the_pinned_one() {
        assert!(check(WRANGLER, &document("work.avarok.net", "abc")).is_ok());
    }

    #[test]
    fn another_key_another_host_and_no_pin_fail() {
        assert!(check(WRANGLER, &document("work.avarok.net", "abd")).is_err());
        assert!(check(WRANGLER, &document("evil.example", "abc")).is_err());
        assert!(check("[vars]\n", &document("work.avarok.net", "abc")).is_err());
        assert!(check(WRANGLER, "<!doctype html>").is_err());
    }
}
