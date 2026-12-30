//! What looks like a secret in a text about to be sent to somebody. It catches the usual shapes,
//! not everything, and says so to nobody: whoever is refused is told which shape it was.

/// Beginnings that well-known services give their tokens, and this one its invites.
const PREFIXES: [&str; 14] = [
    "ghp_",
    "gho_",
    "ghu_",
    "ghs_",
    "github_pat_",
    "glpat-",
    "sk-",
    "sk_live_",
    "rk_live_",
    "xoxb-",
    "xoxp-",
    "AKIA",
    "AIza",
    "swi1.",
];
/// What follows such a beginning before it is a token and not a word about one.
const TAIL_BYTES: usize = 12;
const NAMES: [&str; 9] = [
    "password",
    "passwd",
    "passphrase",
    "secret",
    "token",
    "api_key",
    "apikey",
    "api-key",
    "private_key",
];
const VALUE_BYTES: usize = 6;
/// A run at least this long, changing between capitals, small letters and digits this often (in
/// percent), is no word, path, or name: those stay in one class for longer.
const RANDOM_BYTES: usize = 24;
const RANDOM_CHANGES: usize = 35;
/// Recovery words: this many plain words of 3 to 8 letters in a row. Prose has shorter ones, a
/// comma, or some of [`COMMON`] sooner.
const PLAIN_WORDS: usize = 12;
const COMMON: [&str; 27] = [
    "the", "and", "for", "are", "not", "but", "all", "any", "can", "has", "was", "from", "with",
    "when", "that", "this", "these", "those", "both", "into", "only", "over", "they", "them",
    "than", "have", "which",
];

/// What in `text` resembles a secret, in words for whoever wrote it.
pub fn resembles_secret(text: &str) -> Option<&'static str> {
    if text.contains("-----BEGIN ") {
        return Some("a key block");
    }
    if text.split(is_end).any(has_known_prefix) {
        return Some("a service's token or an invite");
    }
    if names_a_value(text) {
        return Some("a password or token with its value");
    }
    if text.split(|c: char| !is_token(c)).any(is_random) {
        return Some("a long random string");
    }
    let lower = text.to_ascii_lowercase();
    if lower.contains("code") && text.split(is_end).any(is_sign_in_code) {
        return Some("a sign-in or link code");
    }
    has_recovery_words(text).then_some("recovery words")
}

fn is_end(c: char) -> bool {
    c.is_whitespace()
        || matches!(
            c,
            '"' | '\'' | '`' | ',' | ';' | '(' | ')' | '<' | '>' | '='
        )
}

fn is_token(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '+' | '_')
}

fn has_known_prefix(word: &str) -> bool {
    PREFIXES.iter().any(|p| {
        let tail = word.strip_prefix(p).unwrap_or_default();
        tail.len() >= TAIL_BYTES && tail.bytes().any(|b| b.is_ascii_digit())
    })
}

/// `password=…`, `token: …`: a name, a `=` or `:`, and a value that is no placeholder. Written
/// without a space, `=` gives a value whatever it is; otherwise it can be code or a sentence, and
/// words and plain numbers pass.
fn names_a_value(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    let given = |rest: &str| {
        let tight = rest.strip_prefix('=').filter(|v| !v.starts_with(' '));
        let loose = rest.trim_start_matches(['"', '\'', ' ']);
        let Some(value) = tight.or_else(|| loose.strip_prefix(['=', ':'])) else {
            return false;
        };
        let value = value.trim_start_matches(['"', '\'', ' ']);
        let value = value.split(is_end).next().unwrap_or_default();
        let word = |b: u8| b.is_ascii_alphabetic() || matches!(b, b'.' | b'_');
        let plain = value.bytes().all(word) || value.bytes().all(|b| b.is_ascii_digit());
        let placeholder = value.starts_with(['<', '$', '{', '*', '[']);
        value.len() >= VALUE_BYTES && !placeholder && (tight.is_some() || !plain)
    };
    NAMES.iter().any(|name| {
        let mut found = lower.match_indices(name);
        found.any(|(at, _)| given(&lower[at + name.len()..]))
    })
}

fn is_random(run: &str) -> bool {
    let class = |b: u8| match b {
        b'0'..=b'9' => 0u8,
        b'a'..=b'z' => 1,
        b'A'..=b'Z' => 2,
        _ => 3,
    };
    let classes: Vec<u8> = run.bytes().map(class).collect();
    let all = (0..3).all(|c| classes.contains(&c));
    let changes = classes.windows(2).filter(|w| w[0] != w[1]).count();
    run.len() >= RANDOM_BYTES && all && changes * 100 >= RANDOM_CHANGES * run.len()
}

/// `XXXX-XXXX` in capitals and digits.
fn is_sign_in_code(word: &str) -> bool {
    let word = word.trim_end_matches(['.', '!', '?', ':']);
    let part = |p: &str| {
        let fits = |b: u8| b.is_ascii_uppercase() || b.is_ascii_digit();
        p.len() == 4 && p.bytes().all(fits)
    };
    word.split_once('-')
        .is_some_and(|(a, b)| part(a) && part(b))
}

fn has_recovery_words(text: &str) -> bool {
    let plain = |w: &str| (3..=8).contains(&w.len()) && w.bytes().all(|b| b.is_ascii_lowercase());
    let (mut row, mut common) = (0, 0);
    text.split_whitespace().any(|w| {
        common += usize::from(COMMON.contains(&w));
        if !plain(w) || common > 1 {
            (row, common) = (0, 0);
            return false;
        }
        row += 1;
        row >= PLAIN_WORDS
    })
}
