#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // tests fail loudly by design

//! The notes over a real folder in memory, with what another member may have put there.

use citadel_app_data::fs::{Filesystem, KvFs, MemKv};
use futures::executor::block_on;
use sw_app::notes::{KEPT, add, list};
use sw_app_core::panel::{MAX_TYPED, Note};

fn texts(notes: &[Note]) -> Vec<&str> {
    notes.iter().map(|n| n.text.as_str()).collect()
}

#[test]
fn notes_come_back_in_order_with_who_wrote_them_and_each_project_has_its_own() {
    block_on(async {
        let folder = KvFs::new(MemKv::default());
        assert_eq!(list(&folder, "p1").await.unwrap(), []);
        add(&folder, "p1", "alice", "first").await.unwrap();
        add(&folder, "p1", "bob", "second").await.unwrap();
        add(&folder, "p/../2", "../eve", "elsewhere").await.unwrap();
        let notes = list(&folder, "p1").await.unwrap();
        assert_eq!(texts(&notes), ["first", "second"]);
        assert_eq!(
            (notes[0].from.as_str(), notes[1].from.as_str()),
            ("alice", "bob")
        );
        let other = list(&folder, "p/../2").await.unwrap();
        assert_eq!(
            (texts(&other), other[0].from.as_str()),
            (vec!["elsewhere"], "___eve")
        );
    });
}

#[test]
fn only_the_newest_are_read() {
    block_on(async {
        let folder = KvFs::new(MemKv::default());
        for i in 0..KEPT + 5 {
            add(&folder, "p1", "alice", &format!("note {i}"))
                .await
                .unwrap();
        }
        let notes = list(&folder, "p1").await.unwrap();
        assert_eq!(notes.len(), KEPT);
        assert_eq!(notes[KEPT - 1].text, format!("note {}", KEPT + 4));
    });
}

#[test]
fn a_members_odd_files_are_left_out_or_cleaned() {
    block_on(async {
        let folder = KvFs::new(MemKv::default());
        add(&folder, "p1", "alice", "mine").await.unwrap();
        let put = async |name: &str, bytes: Vec<u8>| {
            folder
                .write(format!("notes/p1/{name}"), bytes)
                .await
                .unwrap();
        };
        put("readme.txt", b"no number".to_vec()).await;
        put("000002 big.md", vec![b'x'; 1 << 20]).await;
        put("000003 bob.md", "a\u{202e}b\nc\u{1b}[31m".into()).await;
        put("000004 bob.md", vec![0xff, b'o', b'k']).await;
        put("000005 bob.md", "é".repeat(MAX_TYPED + 9).into_bytes()).await;
        folder.create_dir("notes/p1/000006 dir.md").await.unwrap();
        let notes = list(&folder, "p1").await.unwrap();
        let long = "é".repeat(MAX_TYPED);
        assert_eq!(texts(&notes), ["mine", "ab c [31m", "\u{fffd}ok", &long]);
        put(&format!("{} eve.md", u64::MAX), b"last".to_vec()).await;
        assert!(add(&folder, "p1", "alice", "one more").await.is_err());
        assert_eq!(
            list(&folder, "p1").await.unwrap().last().unwrap().text,
            "last"
        );
    });
}
