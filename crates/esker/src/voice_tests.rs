//! Tests for `voice`, driven through `voice::run` with an explicit config path. The stub
//! provider in tests/fixtures/voice-basic writes a tone and a word list and logs every call,
//! so the tests can count provider calls. Needs ffmpeg; skipped with a message without it.

use crate::doctor;
use crate::project::{Take, Video, take_audio_path, take_words_path};
use crate::voice::{self, VoiceError};
use belay_core::Category;
use std::fs;
use std::path::{Path, PathBuf};

fn fixture() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/voice-basic")
}

fn copy_dir(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for e in fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let dest = to.join(e.file_name());
        if e.file_type().unwrap().is_dir() {
            copy_dir(&e.path(), &dest);
        } else {
            fs::copy(e.path(), dest).unwrap();
        }
    }
}

struct Setup {
    _tmp: tempfile::TempDir,
    dir: PathBuf,
    config: PathBuf,
    log: PathBuf,
}

impl Setup {
    /// A copy of the fixture project plus a config whose voice "stub" runs the stub provider.
    fn new() -> Option<Setup> {
        if doctor::find_on_path("ffmpeg", &crate::runtime_tests::process_env()).is_none() {
            eprintln!("ffmpeg missing: skipping voice test");
            return None;
        }
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("project");
        copy_dir(&fixture(), &dir);
        let s = Setup {
            config: tmp.path().join("config.toml"),
            log: tmp.path().join("calls.log"),
            dir,
            _tmp: tmp,
        };
        s.write_config("voice = \"a\"");
        Some(s)
    }

    fn stub(&self) -> String {
        self.dir.join("stub-provider.sh").display().to_string()
    }

    /// `extra` is spliced into the speech settings, e.g. `voice = "a"` or `fail = true`.
    fn write_config(&self, extra: &str) {
        let (stub, log) = (self.stub(), self.log.display());
        fs::write(
            &self.config,
            format!(
                "[voice.stub]\n\
                 speech = {{ kind = \"command\", run = [\"{stub}\"], call_log = \"{log}\", {extra} }}\n\
                 align = {{ kind = \"command\", run = [\"{stub}\"], call_log = \"{log}\" }}\n"
            ),
        )
        .unwrap();
    }

    fn run(&self, dry_run: bool) -> Result<Vec<(String, String)>, VoiceError> {
        self.run_scene(None, dry_run)
    }

    fn run_scene(
        &self,
        scene: Option<&str>,
        dry_run: bool,
    ) -> Result<Vec<(String, String)>, VoiceError> {
        voice::run(
            &self.dir,
            scene,
            dry_run,
            false,
            &self.config,
            &crate::runtime_tests::process_env(),
            &belay_core::NoProgress,
        )
        .map(|r| r.into_iter().map(|r| (r.scene, r.status)).collect())
    }

    fn calls(&self) -> usize {
        fs::read_to_string(&self.log).map_or(0, |s| s.lines().count())
    }

    fn statuses(&self) -> Vec<String> {
        self.run(true).unwrap().into_iter().map(|r| r.1).collect()
    }

    fn edit(&self, rel: &str, from: &str, to: &str) {
        let p = self.dir.join(rel);
        let s = fs::read_to_string(&p).unwrap();
        assert!(s.contains(from), "{rel} lacks {from}");
        fs::write(p, s.replace(from, to)).unwrap();
    }
}

fn wav_ms(path: &Path) -> u64 {
    let b = fs::read(path).unwrap();
    let data = b.windows(4).position(|w| w == b"data").unwrap();
    let byte_rate = u32::from_le_bytes(b[28..32].try_into().unwrap()) as u64;
    (b.len() - data - 8) as u64 * 1000 / byte_rate
}

#[test]
fn three_scene_fixture_gets_takes_through_a_command_provider() {
    let Some(s) = Setup::new() else { return };
    let got = s.run(false).unwrap();
    assert_eq!(
        got,
        [
            ("intro".to_string(), "generated".to_string()),
            ("middle".to_string(), "generated".to_string()),
            ("outro".to_string(), "generated".to_string()),
        ]
    );
    for id in ["intro", "middle", "outro"] {
        assert!(take_audio_path(&s.dir, id).is_file());
        assert!(take_words_path(&s.dir, id).is_file());
    }

    // The takes load as a project and the marks resolve against the aligner's words.
    let v = Video::load(&s.dir).expect("load");
    assert_eq!(v.scenes[0].cues["there"], 300);
    // First segment is "First we measure." (900 ms), then an 800 ms break, then "Then".
    assert_eq!(v.scenes[1].cues["then"], 900 + 800);
    let middle = wav_ms(&take_audio_path(&s.dir, "middle"));
    assert!(
        (2595..=2605).contains(&middle),
        "middle take is {middle} ms"
    );
    // <sub alias> speaks the alias; the caption stays "thanks".
    let outro = &v.scenes[2].words;
    assert_eq!(outro.last().unwrap().caption, "thanks");
    assert!(outro.iter().all(|w| w.start_ms.is_some()));
}

#[test]
fn generating_reports_scenes_done_of_scenes_to_generate() {
    let Some(s) = Setup::new() else { return };
    let progress = crate::runtime_tests::Recorder::default();
    let run = |only: Option<&str>, dry_run: bool, progress: &crate::runtime_tests::Recorder| {
        voice::run(
            &s.dir,
            only,
            dry_run,
            false,
            &s.config,
            &crate::runtime_tests::process_env(),
            progress,
        )
        .unwrap()
    };
    run(None, true, &progress);
    progress.assert_silent();
    run(None, false, &progress);
    progress.assert_completed(3);
    let again = crate::runtime_tests::Recorder::default();
    run(None, false, &again);
    again.assert_silent();
}

#[test]
fn two_runs_on_one_project_started_together_leave_whole_takes() {
    let Some(s) = Setup::new() else { return };
    let start = std::sync::Barrier::new(2);
    std::thread::scope(|scope| {
        let runs: Vec<_> = (0..2)
            .map(|_| {
                scope.spawn(|| {
                    start.wait();
                    s.run(false)
                })
            })
            .collect();
        for run in runs {
            run.join().unwrap().unwrap();
        }
    });
    let mut takes: Vec<String> = fs::read_dir(s.dir.join("takes"))
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    takes.sort();
    assert_eq!(
        takes,
        [
            "intro.wav",
            "intro.words.json",
            "middle.wav",
            "middle.words.json",
            "outro.wav",
            "outro.words.json",
        ]
    );
    for id in ["intro", "middle", "outro"] {
        voice::wav_info(&take_audio_path(&s.dir, id)).unwrap();
        let words = fs::read_to_string(take_words_path(&s.dir, id)).unwrap();
        serde_json::from_str::<Take>(&words).unwrap();
    }
    Video::load(&s.dir).expect("load");
}

#[test]
fn second_run_makes_no_provider_calls() {
    let Some(s) = Setup::new() else { return };
    s.run(false).unwrap();
    // intro, outro: one segment; middle: two.
    assert_eq!(s.calls(), 4);
    let again = s.run(false).unwrap();
    assert!(again.iter().all(|r| r.1 == "fresh"), "{again:?}");
    assert_eq!(s.calls(), 4);
}

#[test]
fn changing_text_or_voice_settings_marks_takes_stale() {
    let Some(s) = Setup::new() else { return };
    assert_eq!(s.statuses(), ["missing", "missing", "missing"]);
    s.run(false).unwrap();
    assert_eq!(s.statuses(), ["fresh", "fresh", "fresh"]);

    // Captions and mark names are not spoken, so they keep the audio.
    s.edit("scenes/intro/narration.xml", "\"there\"", "\"here\"");
    s.edit("scenes/outro/narration.xml", ">thanks<", ">ta<");
    assert_eq!(s.statuses(), ["fresh", "fresh", "fresh"]);

    // Spoken text of one scene.
    s.edit(
        "scenes/middle/narration.xml",
        "Then we compare",
        "Then we compare twice",
    );
    assert_eq!(s.statuses(), ["fresh", "stale", "fresh"]);
    // So does the length of a break.
    s.run(false).unwrap();
    s.edit("scenes/middle/narration.xml", "800ms", "900ms");
    assert_eq!(s.statuses(), ["fresh", "stale", "fresh"]);
    s.run(false).unwrap();

    // One scene regenerates by itself.
    s.edit("scenes/intro/narration.xml", "welcome", "welcomed");
    let before = s.calls();
    let got = s.run_scene(Some("intro"), false).unwrap();
    assert_eq!(got, [("intro".to_string(), "generated".to_string())]);
    assert_eq!(s.calls(), before + 1);

    // A voice setting changes every take.
    s.run(false).unwrap();
    s.write_config("voice = \"b\"");
    assert_eq!(s.statuses(), ["stale", "stale", "stale"]);

    s.run(false).unwrap();
    fs::remove_file(take_audio_path(&s.dir, "outro")).unwrap();
    assert_eq!(s.statuses(), ["fresh", "fresh", "missing"]);
}

#[test]
fn file_provider_takes_recordings_and_aligns_with_a_command() {
    let Some(s) = Setup::new() else { return };
    let rec = s.dir.join("rec");
    fs::create_dir_all(&rec).unwrap();
    for (name, secs) in [
        ("intro.wav", "1.5"),
        ("middle.1.wav", "0.9"),
        ("middle.2.wav", "0.9"),
        ("outro.wav", "1.2"),
    ] {
        let status = std::process::Command::new("ffmpeg")
            .args(["-y", "-loglevel", "error", "-f", "lavfi", "-i"])
            .arg(format!(
                "sine=frequency=330:sample_rate=16000:duration={secs}"
            ))
            .args(["-ac", "1", "-c:a", "pcm_s16le"])
            .arg(rec.join(name))
            .status()
            .unwrap();
        assert!(status.success());
    }
    fs::write(
        &s.config,
        format!(
            "[voice.stub]\n\
             speech = {{ kind = \"file\", dir = \"rec\" }}\n\
             align = {{ kind = \"command\", run = [\"{}\"], call_log = \"{}\" }}\n",
            s.stub(),
            s.log.display()
        ),
    )
    .unwrap();
    s.run(false).unwrap();
    // One align call per segment; the file provider logs nothing.
    assert_eq!(s.calls(), 4);
    let v = Video::load(&s.dir).expect("load");
    assert_eq!(v.scenes[1].cues["then"], 900 + 800);

    // A missing recording is named.
    fs::remove_file(rec.join("outro.wav")).unwrap();
    fs::remove_file(take_audio_path(&s.dir, "outro")).unwrap();
    let e = s.run(false).unwrap_err();
    assert_eq!(e.category, Category::Unavailable);
    assert!(e.message.contains("rec/outro.wav"), "{e}");
}

#[test]
fn speech_without_words_needs_an_align_provider() {
    let Some(s) = Setup::new() else { return };
    s.write_config("no_words = true");
    s.run(false).unwrap();
    // Each speech call is followed by an align call.
    assert_eq!(s.calls(), 8);
    Video::load(&s.dir).expect("load");
}

#[test]
fn provider_failure_is_unavailable_and_writes_no_take() {
    let Some(s) = Setup::new() else { return };
    s.write_config("fail = true");
    let e = s.run(false).unwrap_err();
    assert_eq!(e.category, Category::Unavailable);
    assert!(e.message.contains("stub failure"), "{e}");
    assert!(
        !s.dir.join("takes").exists() || fs::read_dir(s.dir.join("takes")).unwrap().count() == 0
    );
}

#[test]
fn bad_config_is_usage_naming_file_and_voice() {
    let Some(s) = Setup::new() else { return };
    s.edit("video.toml", "voice = \"stub\"", "voice = \"nope\"");
    let e = s.run(false).unwrap_err();
    assert_eq!(e.category, Category::Usage);
    assert!(
        e.message.contains("config.toml")
            && e.message.contains("\"nope\"")
            && e.message.contains("stub"),
        "{e}"
    );
    let e = voice::run(
        &s.dir,
        None,
        true,
        false,
        &s.dir.join("absent.toml"),
        &crate::runtime_tests::process_env(),
        &belay_core::NoProgress,
    )
    .unwrap_err();
    assert_eq!(e.category, Category::Usage);
    assert!(e.message.contains("absent.toml"), "{e}");
}
