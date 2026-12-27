//! Finding a Task by what it is about: what is asked and what is answered. `sw-search` answers;
//! what may be found is what the asker already sees.

use crate::embedding::tokens;

/// A Task as the index takes it. One whose title the viewer may not see is not handed over.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub id: String,
    pub title: String,
    pub parent: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub id: String,
    pub title: String,
    /// The titles of the Tasks it is in, the outermost first.
    pub path: Vec<String>,
}

/// Whether `title` has a word of `question`. Every Task has a nearest one, and the hashed
/// embedding gives unrelated words a little in common; this is what tells those apart.
pub fn shares_a_word(question: &str, title: &str) -> bool {
    let asked = tokens(question);
    tokens(title).iter().any(|word| asked.contains(word))
}
