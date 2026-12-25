#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // tests fail loudly by design

//! `sw-mcp sign-in` as a person types at it: a slip is asked for again, a spent code gets a fresh
//! link by itself, and a pipe sees plain text. The issuer's answers are scripted; what is done
//! about each is production code.

mod support;

use std::collections::VecDeque;

use support::typed::Typed;
use sw_mcp::cli_sign_in::{Attempts, grouped, run};
use sw_mcp::signin::{
    AcceptError, AcceptedAssertion, LINKS, PendingSignIn, SignInError, SignInLink, SignedIn,
    TRIES_PER_LINK, normalize_code, start,
};

type Answer = Result<(), SignInError>;

#[derive(Default)]
struct Scripted {
    answers: VecDeque<Answer>,
    links: Vec<String>,
    codes: Vec<(String, [u8; 32])>,
}

impl Scripted {
    fn new(answers: impl IntoIterator<Item = Answer>) -> Self {
        Self {
            answers: answers.into_iter().collect(),
            ..Self::default()
        }
    }
}

impl Attempts for Scripted {
    fn start(&mut self) -> (PendingSignIn, SignInLink) {
        let n = u8::try_from(self.links.len()).unwrap();
        let (pending, link) = start([n; 32], "work.avarok.net", "build-box");
        self.links.push(link.url.clone());
        (pending, link)
    }
    async fn complete(&mut self, p: &PendingSignIn, code: &str) -> Result<SignedIn, SignInError> {
        let code = normalize_code(code).map_err(SignInError::Code)?;
        self.codes.push((code, p.challenge));
        self.answers.pop_front().expect("an answer")?;
        let accepted = AcceptedAssertion {
            blob: vec![],
            identity_pk: vec![],
            device: "build-box#k".into(),
            exp_s: 1,
        };
        Ok(SignedIn {
            accepted,
            daemon: Err("not running".into()),
        })
    }
}

fn refused(reason: &str) -> Answer {
    Err(SignInError::Refused {
        status: 400,
        reason: reason.into(),
    })
}

#[tokio::test]
async fn the_link_stands_alone_at_the_left_edge_and_is_a_link() {
    let mut t = Typed::person(&["K7QM-2XRA"]);
    let mut a = Scripted::new([Ok(())]);
    run(&mut t, &mut a).await.unwrap();
    let line = t.said.lines().find(|l| l.contains("/s#")).unwrap();
    assert_eq!(line, sw_mcp::terminal::hyperlink(&a.links[0]));
    let words = start([0; 32], "work.avarok.net", "x").1.match_words;
    assert!(t.said.contains(&words.join(" ")));
}

#[tokio::test]
async fn a_slip_is_asked_for_again_with_the_same_link() {
    let mut t = Typed::person(&["K7QM-2XR", "K7QM-2XRO", "k7qm 2xrb", "k7qm2xra"]);
    let mut a = Scripted::new([refused("unknown_code"), Ok(())]);
    run(&mut t, &mut a).await.unwrap();
    assert_eq!(a.links.len(), 1);
    let codes: Vec<&str> = a.codes.iter().map(|(c, _)| c.as_str()).collect();
    assert_eq!(
        codes,
        ["K7QM-2XRB", "K7QM-2XRA"],
        "malformed ones never leave"
    );
    assert!(t.said.contains("eight letters and digits"));
    assert!(t.said.contains("0 is a zero"));
    assert!(t.said.contains("does not know that code"));
}

#[tokio::test]
async fn a_spent_code_gets_a_fresh_link_by_itself() {
    for reason in ["code_expired", "code_used"] {
        let mut t = Typed::person(&["K7QM-2XRA", "K7QM-2XRB"]);
        let mut a = Scripted::new([refused(reason), Ok(())]);
        run(&mut t, &mut a).await.unwrap();
        assert_eq!(a.links.len(), 2, "{reason}");
        assert!(t.said.contains(&a.links[1]));
        assert_ne!(
            a.codes[0].1, a.codes[1].1,
            "the second code answers the second link"
        );
    }
}

#[tokio::test]
async fn refused_codes_are_bounded_as_the_issuer_bounds_them() {
    let all = (TRIES_PER_LINK * LINKS) as usize;
    let mut t = Typed::person(&vec!["K7QM-2XRA"; all + 1]);
    let mut a = Scripted::new((0..=all).map(|_| refused("verifier_mismatch")));
    let e = run(&mut t, &mut a).await.unwrap_err();
    assert!(e.contains("too many codes"), "{e}");
    assert_eq!(a.links.len(), LINKS as usize);
    assert_eq!(a.codes.len(), all);
}

#[tokio::test]
async fn a_server_that_does_not_answer_costs_no_try_and_a_bad_assertion_stops() {
    let away = || Err(SignInError::Transport("timed out".into()));
    let many = TRIES_PER_LINK as usize + 2;
    let mut t = Typed::person(&vec!["K7QM-2XRA"; many + 1]);
    let mut a = Scripted::new((0..many).map(|_| away()).chain([Ok(())]));
    run(&mut t, &mut a).await.unwrap();
    assert_eq!(a.links.len(), 1);

    let mut t = Typed::person(&["K7QM-2XRA", "K7QM-2XRA"]);
    let forged = SignInError::Accept(AcceptError::Response("no".into()));
    let mut a = Scripted::new([Err(forged), Ok(())]);
    assert!(run(&mut t, &mut a).await.is_err());
    assert_eq!(a.codes.len(), 1);
}

#[tokio::test]
async fn c_copies_the_link_and_enter_shows_it_again() {
    let mut t = Typed::person(&["c", "", "K7QM-2XRA"]);
    let mut a = Scripted::new([Ok(())]);
    run(&mut t, &mut a).await.unwrap();
    assert_eq!(
        t.copied,
        [a.links[0].clone()],
        "only the link, never a code"
    );
    assert!(t.said.contains("copy: said what it can promise"));
    let shown = t.said.lines().filter(|l| l.contains("/s#")).count();
    assert_eq!(shown, 2);
}

#[tokio::test]
async fn a_pipe_sees_plain_text_and_no_keys() {
    let mut t = Typed {
        person: false,
        ..Typed::person(&["K7QM-2XRA"])
    };
    let mut a = Scripted::new([Ok(())]);
    run(&mut t, &mut a).await.unwrap();
    assert!(!t.said.contains('\u{1b}') && !t.said.contains("Type c"));
    assert!(t.said.lines().any(|l| l == a.links[0]));
    let mut t = Typed::default();
    let e = run(&mut t, &mut Scripted::default()).await.unwrap_err();
    assert!(e.contains("no code was given"), "{e}");
}

#[test]
fn an_account_reads_as_the_page_writes_it() {
    assert_eq!(grouped("3forj6ftckvpoy2r"), "3for-j6ft-ckvp-oy2r");
}
