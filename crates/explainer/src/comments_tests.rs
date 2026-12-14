//! Tests for the comment store: ids, file format, the default listing and the lifecycle.

use crate::comments::{CommentsError, Status, add, format_text, load, reopen, resolve, visible};
use crate::project::Video;
use belay_core::{Categorize, Category};
use std::path::Path;

fn video() -> Video {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/check-clean");
    Video::load(&dir).unwrap()
}

#[test]
fn add_assigns_increasing_ids_and_writes_a_sorted_pretty_file() {
    let tmp = tempfile::tempdir().unwrap();
    let v = video();
    for n in 1..=3 {
        let c = add(tmp.path(), &v, "x", n * 100, "text").unwrap();
        assert_eq!(c.id as u64, n);
        assert_eq!(c.status, Status::Open);
    }
    let raw = std::fs::read_to_string(tmp.path().join("comments.json")).unwrap();
    assert!(raw.ends_with("]\n"), "{raw}");
    assert!(raw.contains("\n  {\n    \"id\": 1,"), "{raw}");
    assert!(!raw.contains("note"), "{raw}");
    let ids: Vec<u32> = load(tmp.path()).unwrap().iter().map(|c| c.id).collect();
    assert_eq!(ids, [1, 2, 3]);
}

#[test]
fn load_sorts_by_id_and_a_missing_file_is_empty() {
    let tmp = tempfile::tempdir().unwrap();
    assert!(load(tmp.path()).unwrap().is_empty());
    std::fs::write(
        tmp.path().join("comments.json"),
        r#"[{"id":2,"scene":"x","time_ms":0,"text":"b","status":"open"},
            {"id":1,"scene":"x","time_ms":0,"text":"a","status":"reopened","note":"n"}]"#,
    )
    .unwrap();
    let c = load(tmp.path()).unwrap();
    assert_eq!(c[0].id, 1);
    assert_eq!(c[0].status, Status::Reopened);
    assert_eq!(c[0].note.as_deref(), Some("n"));
}

#[test]
fn default_listing_never_contains_an_addressed_comment() {
    let tmp = tempfile::tempdir().unwrap();
    let v = video();
    for _ in 0..3 {
        add(tmp.path(), &v, "x", 0, "t").unwrap();
    }
    resolve(tmp.path(), 1, Some("fixed".into())).unwrap();
    resolve(tmp.path(), 2, None).unwrap();
    reopen(tmp.path(), 2).unwrap();
    let all = load(tmp.path()).unwrap();
    let default = visible(&all, false);
    assert!(default.iter().all(|c| c.status != Status::Addressed));
    let ids: Vec<u32> = default.iter().map(|c| c.id).collect();
    assert_eq!(ids, [2, 3]);
    assert_eq!(visible(&all, true).len(), 3);
}

#[test]
fn resolve_stores_the_note_and_reopen_keeps_it() {
    let tmp = tempfile::tempdir().unwrap();
    add(tmp.path(), &video(), "x", 5, "t").unwrap();
    let c = resolve(tmp.path(), 1, Some("done it".into())).unwrap();
    assert_eq!(c.status, Status::Addressed);
    assert_eq!(c.note.as_deref(), Some("done it"));
    let c = reopen(tmp.path(), 1).unwrap();
    assert_eq!(c.status, Status::Reopened);
    assert_eq!(c.note.as_deref(), Some("done it"));
    let c = resolve(tmp.path(), 1, Some("again".into())).unwrap();
    assert_eq!(c.status, Status::Addressed);
    assert_eq!(load(tmp.path()).unwrap()[0].note.as_deref(), Some("again"));
}

#[test]
fn ids_are_not_reused_after_a_comment_is_resolved() {
    let tmp = tempfile::tempdir().unwrap();
    let v = video();
    add(tmp.path(), &v, "x", 0, "a").unwrap();
    resolve(tmp.path(), 1, None).unwrap();
    assert_eq!(add(tmp.path(), &v, "x", 0, "b").unwrap().id, 2);
}

#[test]
fn errors_have_the_right_category() {
    let tmp = tempfile::tempdir().unwrap();
    let v = video();
    let e = add(tmp.path(), &v, "nope", 0, "t").unwrap_err();
    assert!(matches!(e, CommentsError::UnknownScene { .. }));
    assert_eq!(e.category(), Category::NotFound);
    assert!(e.to_string().contains("known: x"), "{e}");
    let e = resolve(tmp.path(), 9, None).unwrap_err();
    assert_eq!(e.category(), Category::NotFound);
    let e = reopen(tmp.path(), 9).unwrap_err();
    assert_eq!(e.category(), Category::NotFound);
    let e = add(tmp.path(), &v, "x", 0, "   ").unwrap_err();
    assert_eq!(e.category(), Category::Usage);
    assert!(!tmp.path().join("comments.json").exists());
}

#[test]
fn malformed_file_is_invalid_and_names_the_path() {
    let tmp = tempfile::tempdir().unwrap();
    std::fs::write(tmp.path().join("comments.json"), "{ not json").unwrap();
    let e = load(tmp.path()).unwrap_err();
    assert_eq!(e.category(), Category::Invalid);
    assert!(e.to_string().contains("comments.json"), "{e}");
}

#[test]
fn text_form_has_one_line_per_comment_and_a_note_line() {
    let tmp = tempfile::tempdir().unwrap();
    add(tmp.path(), &video(), "x", 1500, "too fast").unwrap();
    resolve(tmp.path(), 1, Some("slowed".into())).unwrap();
    let all = load(tmp.path()).unwrap();
    assert_eq!(
        format_text(&all, true),
        "#1 [addressed] x @1500ms  too fast\n  note: slowed\n"
    );
    assert_eq!(
        format_text(&visible(&all, false), false),
        "no open comments\n"
    );
}

#[test]
fn concurrent_adds_all_succeed_with_unique_ids() {
    let tmp = tempfile::tempdir().unwrap();
    let v = video();
    let results: Vec<_> = std::thread::scope(|s| {
        let handles: Vec<_> = (0..16)
            .map(|n| {
                let (dir, v) = (tmp.path(), &v);
                s.spawn(move || add(dir, v, "x", n * 10, "text"))
            })
            .collect();
        handles.into_iter().map(|h| h.join().unwrap()).collect()
    });
    let mut ids: Vec<u32> = results.into_iter().map(|r| r.unwrap().id).collect();
    ids.sort();
    assert_eq!(ids, (1..=16).collect::<Vec<u32>>());
    assert_eq!(load(tmp.path()).unwrap().len(), 16);
}
