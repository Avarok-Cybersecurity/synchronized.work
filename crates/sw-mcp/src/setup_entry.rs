//! One server's entry in an agent's JSON settings (pure): whether it is there, and the text with
//! it added. Adding inserts and changes nothing else, not even the spacing.

use serde_json::{Map, Value, json};

/// `text` without comments and trailing commas, which some agents allow in their settings.
fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text.chars().peekable();
    let (mut quoted, mut escaped) = (false, false);
    while let Some(c) = rest.next() {
        if quoted {
            out.push(c);
            quoted = escaped || c != '"';
            escaped = !escaped && c == '\\';
            continue;
        }
        match (c, rest.peek()) {
            ('/', Some('/')) => {
                rest.by_ref().take_while(|c| *c != '\n').for_each(drop);
                out.push('\n');
            }
            ('/', Some('*')) => {
                let mut last = ' ';
                rest.next();
                for c in rest.by_ref() {
                    if (last, c) == ('*', '/') {
                        break;
                    }
                    last = c;
                }
                out.push(' ');
            }
            ('}' | ']', _) => {
                let kept = out.trim_end();
                if kept.ends_with(',') {
                    out.truncate(kept.len() - 1);
                }
                out.push(c);
            }
            _ => {
                quoted = c == '"';
                out.push(c);
            }
        }
    }
    out
}

/// Whether the settings `text` have an entry `name` under `section`.
pub fn has(text: &str, section: &str, name: &str) -> Result<bool, String> {
    if text.trim().is_empty() {
        return Ok(false);
    }
    let v: Value = serde_json::from_str(&plain(text)).map_err(|e| e.to_string())?;
    let all = v.as_object().ok_or("it is not a JSON object")?;
    Ok(all.get(section).is_some_and(|s| s.get(name).is_some()))
}

/// The entry that starts `server`, a program and its arguments.
pub fn stdio(server: &[String]) -> Value {
    let (program, args) = server.split_first().map_or(("", &[][..]), |(p, a)| (p, a));
    json!({ "type": "stdio", "command": program, "args": args })
}

/// Where the value of `key` begins in the outermost object of the JSON `text`.
fn value_of(text: &str, key: &str) -> Option<usize> {
    let (mut depth, mut quote, mut escaped) = (0u32, None, false);
    let mut last: Option<&str> = None;
    for (i, c) in text.char_indices() {
        if let Some(from) = quote {
            if !escaped && c == '"' {
                last = text.get(from..i);
                quote = None;
            }
            escaped = !escaped && c == '\\';
            continue;
        }
        match c {
            '"' => quote = Some(i + 1),
            ':' if depth == 1 && last == Some(key) => return Some(i + 1),
            '{' | '[' => depth += 1,
            '}' | ']' => depth = depth.saturating_sub(1),
            _ => {}
        }
        if !c.is_whitespace() {
            last = None;
        }
    }
    None
}

/// The JSON `text` with `entry` as `name` under `section`. Refuses a text it cannot add to
/// without changing something else.
pub fn with(text: &str, section: &str, name: &str, entry: &Value) -> Result<String, String> {
    let empty = text.trim().is_empty();
    let text = if empty { "{}\n" } else { text };
    let before: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let all = before.as_object().ok_or("it is not a JSON object")?;
    let there = match all.get(section) {
        None => None,
        Some(s) => Some(
            s.as_object()
                .ok_or(format!("its {section:?} is not an object"))?,
        ),
    };
    let from = if there.is_some() {
        value_of(text, section).ok_or("it is written in an unusual way")?
    } else {
        0
    };
    let brace = text[from..]
        .find('{')
        .ok_or("it is written in an unusual way")?;
    let (head, tail) = text.split_at(from + brace + 1);
    let shown = |v: &Value| serde_json::to_string(v).map_err(|e| e.to_string());
    let (added, beside) = match there {
        Some(s) => (
            format!("\n    \"{name}\": {}", shown(entry)?),
            !s.is_empty(),
        ),
        None => {
            let inner = format!("\n    \"{name}\": {}\n  ", shown(entry)?);
            (format!("\n  \"{section}\": {{{inner}}}"), !all.is_empty())
        }
    };
    let end = match (beside, tail.starts_with(['\n', '\r']), there.is_some()) {
        (true, _, _) => ",",
        (false, true, _) => "",
        (false, false, true) => "\n  ",
        (false, false, false) => "\n",
    };
    let after = format!("{head}{added}{end}{tail}");
    let mut expected = before.clone();
    let expected_all = expected.as_object_mut().ok_or("it is not a JSON object")?;
    let servers = expected_all
        .entry(section)
        .or_insert_with(|| Value::Object(Map::new()));
    servers[name] = entry.clone();
    let now: Value = serde_json::from_str(&after).map_err(|e| e.to_string())?;
    if now != expected {
        return Err("it is written in an unusual way".into());
    }
    Ok(after)
}
