//! Words said of several things, and of when one was.

use citadel_app_sdk_types::calls::conversation::ConversationLine;

/// "last heard" and when, which the page writes as this browser writes times.
pub fn when(text: impl Into<String>, at_ms: u64) -> ConversationLine {
    ConversationLine {
        text: text.into(),
        at_ms: Some(at_ms),
    }
}

/// "a", "a and b", "a, b and c"
pub fn list(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [most @ .., last] => format!("{} and {last}", most.join(", ")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_read_as_a_list() {
        let names: Vec<String> = ["a", "b", "c"].map(String::from).to_vec();
        assert_eq!(list(&names[..1]), "a");
        assert_eq!(list(&names[..2]), "a and b");
        assert_eq!(list(&names), "a, b and c");
    }
}
