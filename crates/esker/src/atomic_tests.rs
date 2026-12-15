//! Tests for `atomic`.

use crate::atomic::{Staged, write};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

fn entries(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

#[test]
fn concurrent_writes_to_one_path_leave_one_whole_payload() {
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("video.mp4");
    let payloads: Vec<Vec<u8>> = (1u8..=4).map(|n| vec![n; 2_000_000 + n as usize]).collect();
    write(&dest, &payloads[0]).unwrap();
    let done = AtomicBool::new(false);
    std::thread::scope(|s| {
        let reader = s.spawn(|| {
            while !done.load(Ordering::Relaxed) {
                let got = std::fs::read(&dest).unwrap();
                assert!(payloads.contains(&got), "torn read of {} bytes", got.len());
            }
        });
        let writers: Vec<_> = payloads
            .iter()
            .map(|p| {
                let dest = &dest;
                s.spawn(move || {
                    for _ in 0..20 {
                        write(dest, p).unwrap();
                    }
                })
            })
            .collect();
        let results: Vec<_> = writers.into_iter().map(|w| w.join()).collect();
        done.store(true, Ordering::Relaxed);
        results.into_iter().for_each(|r| r.unwrap());
        reader.join().unwrap();
    });
    assert!(payloads.contains(&std::fs::read(&dest).unwrap()));
    assert_eq!(entries(dir.path()), ["video.mp4"]);
}

#[test]
fn a_dropped_stage_leaves_the_old_file_and_nothing_else() {
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("video.mp4");
    std::fs::write(&dest, "old").unwrap();
    let staged = Staged::new(&dest).unwrap();
    let temp = staged.path().to_path_buf();
    let name = temp.file_name().unwrap().to_str().unwrap();
    assert!(
        name.starts_with(".video.mp4.") && name.ends_with(".mp4"),
        "{name}"
    );
    std::fs::write(&temp, "half").unwrap();
    drop(staged);
    assert_eq!(std::fs::read_to_string(&dest).unwrap(), "old");
    assert_eq!(entries(dir.path()), ["video.mp4"]);
}

#[test]
fn a_written_file_has_the_mode_of_a_plain_create() {
    let dir = tempfile::tempdir().unwrap();
    let (plain, staged) = (dir.path().join("plain"), dir.path().join("staged"));
    std::fs::write(&plain, "x").unwrap();
    write(&staged, b"x").unwrap();
    let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode();
    assert_eq!(mode(&staged), mode(&plain));
}

#[test]
fn a_symlink_stays_and_its_target_is_replaced() {
    let dir = tempfile::tempdir().unwrap();
    let (target, link) = (dir.path().join("target"), dir.path().join("link"));
    std::fs::write(&target, "old").unwrap();
    std::os::unix::fs::symlink(&target, &link).unwrap();
    write(&link, b"new").unwrap();
    assert!(link.is_symlink());
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "new");

    std::fs::remove_file(&target).unwrap();
    write(&link, b"created").unwrap();
    assert!(link.is_symlink());
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "created");
}

#[test]
fn a_directory_destination_is_an_error_before_anything_is_written() {
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("out.mp4");
    std::fs::create_dir(&dest).unwrap();
    let err = Staged::new(&dest).err().unwrap();
    assert_eq!(err.kind(), std::io::ErrorKind::IsADirectory);
    assert_eq!(entries(dir.path()), ["out.mp4"]);
}

#[test]
fn devices_and_standard_streams_are_written_in_place() {
    for dest in ["/dev/null", "/dev/stdout", "/dev/fd/1"] {
        let staged = Staged::new(Path::new(dest)).unwrap();
        assert_eq!(staged.path(), Path::new(dest));
        staged.commit().unwrap();
    }
    write(Path::new("/dev/null"), b"gone").unwrap();
}
