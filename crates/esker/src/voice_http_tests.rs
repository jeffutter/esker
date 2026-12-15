//! Tests for the `openai-speech` and `audiocpp-align` providers against a mock server on
//! 127.0.0.1. The mock records every request; its speech route returns a tone and its alignment
//! route returns word times for the posted text (300 ms per word). Needs ffmpeg to join the
//! multi-segment scene; skipped with a message without it.

use crate::doctor;
use crate::project::{Video, take_audio_path, take_words_path};
use crate::voice;
use axum::Router;
use axum::body::Bytes;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::routing::post;
use belay_core::Category;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

#[derive(Clone, Debug)]
struct Seen {
    path: &'static str,
    auth: Option<String>,
    content_type: String,
    body: Vec<u8>,
}

impl Seen {
    fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }
}

#[derive(Clone)]
struct Mock {
    seen: Arc<Mutex<Vec<Seen>>>,
    status: StatusCode,
}

/// 16 kHz mono 16-bit WAV of `ms` milliseconds of a square wave.
fn wav(ms: u32) -> Vec<u8> {
    let n = 16 * ms;
    let mut b = Vec::new();
    b.extend(b"RIFF");
    b.extend((36 + n * 2).to_le_bytes());
    b.extend(b"WAVEfmt ");
    b.extend(16u32.to_le_bytes());
    b.extend(1u16.to_le_bytes());
    b.extend(1u16.to_le_bytes());
    b.extend(16000u32.to_le_bytes());
    b.extend(32000u32.to_le_bytes());
    b.extend(2u16.to_le_bytes());
    b.extend(16u16.to_le_bytes());
    b.extend(b"data");
    b.extend((n * 2).to_le_bytes());
    for i in 0..n {
        let v: i16 = if (i / 20) % 2 == 0 { 3000 } else { -3000 };
        b.extend(v.to_le_bytes());
    }
    b
}

fn record(m: &Mock, path: &'static str, h: &HeaderMap, body: &Bytes) {
    m.seen.lock().unwrap().push(Seen {
        path,
        auth: h.get("authorization").map(|v| v.to_str().unwrap().into()),
        content_type: h
            .get("content-type")
            .map(|v| v.to_str().unwrap().into())
            .unwrap_or_default(),
        body: body.to_vec(),
    });
}

/// The value of one multipart text field.
fn field(form: &str, name: &str) -> String {
    let start = form
        .split(&format!("name=\"{name}\""))
        .nth(1)
        .unwrap_or_else(|| panic!("no field {name}"));
    let start = start.split("\r\n\r\n").nth(1).unwrap();
    start.split("\r\n--").next().unwrap().to_string()
}

async fn speech(State(m): State<Mock>, h: HeaderMap, body: Bytes) -> (StatusCode, Vec<u8>) {
    record(&m, "/v1/audio/speech", &h, &body);
    if !m.status.is_success() {
        return (m.status, b"speech exploded".to_vec());
    }
    let req: serde_json::Value = serde_json::from_slice(&body).unwrap();
    let words = req["input"].as_str().unwrap().split_whitespace().count() as u32;
    (StatusCode::OK, wav(words * 300))
}

async fn align(State(m): State<Mock>, h: HeaderMap, body: Bytes) -> (StatusCode, String) {
    record(&m, "/v1/audio/alignments", &h, &body);
    if !m.status.is_success() {
        return (m.status, "align exploded".into());
    }
    let form = String::from_utf8_lossy(&body).into_owned();
    let words: Vec<serde_json::Value> = field(&form, "text")
        .split_whitespace()
        .enumerate()
        .map(|(i, w)| {
            serde_json::json!({
                "word": w,
                "start": i as f64 * 0.3 + 0.0004,
                "end": i as f64 * 0.3 + 0.2806,
            })
        })
        .collect();
    (
        StatusCode::OK,
        serde_json::json!({ "words": words }).to_string(),
    )
}

/// Starts the mock on its own thread and runtime; the providers under test block.
fn serve(status: StatusCode) -> (String, Arc<Mutex<Vec<Seen>>>) {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let mock = Mock {
        seen: seen.clone(),
        status,
    };
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async {
            let app = Router::new()
                .route("/v1/audio/speech", post(speech))
                .route("/v1/audio/alignments", post(align))
                .with_state(mock);
            let listener = tokio::net::TcpListener::from_std(listener).unwrap();
            axum::serve(listener, app).await.unwrap();
        });
    });
    (url, seen)
}

struct Setup {
    _tmp: tempfile::TempDir,
    dir: PathBuf,
    config: PathBuf,
}

impl Setup {
    fn new(speech: &str, align: &str) -> Option<Setup> {
        if doctor::find_on_path("ffmpeg", &crate::runtime_tests::process_env()).is_none() {
            eprintln!("ffmpeg missing: skipping voice http test");
            return None;
        }
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("project");
        let from = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/voice-basic");
        copy_dir(&from, &dir);
        let config = tmp.path().join("config.toml");
        std::fs::write(
            &config,
            format!("[voice.stub]\nspeech = {{ {speech} }}\nalign = {{ {align} }}\n"),
        )
        .unwrap();
        Some(Setup {
            _tmp: tmp,
            dir,
            config,
        })
    }

    fn run(&self) -> Result<(), voice::VoiceError> {
        self.run_with(&crate::runtime_tests::process_env())
    }

    /// Runs with `env` as the environment API keys are read from.
    fn run_with(&self, env: &belay_core::Env) -> Result<(), voice::VoiceError> {
        voice::run(
            &self.dir,
            None,
            false,
            false,
            &self.config,
            env,
            &belay_core::NoProgress,
        )
        .map(|_| ())
    }

    fn takes(&self) -> usize {
        std::fs::read_dir(self.dir.join("takes")).map_or(0, |d| d.count())
    }
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let dest = to.join(e.file_name());
        if e.file_type().unwrap().is_dir() {
            copy_dir(&e.path(), &dest);
        } else {
            std::fs::copy(e.path(), dest).unwrap();
        }
    }
}

fn kinds(url: &str, extra_speech: &str, extra_align: &str) -> (String, String) {
    (
        format!(
            "kind = \"openai-speech\", base_url = \"{url}/\", model = \"kokoro\", voice = \"af_heart\"{extra_speech}"
        ),
        format!(
            "kind = \"audiocpp-align\", base_url = \"{url}\", model = \"qwen3-align\"{extra_align}"
        ),
    )
}

#[test]
fn speech_and_align_produce_takes_with_words() {
    let (url, seen) = serve(StatusCode::OK);
    let (sp, al) = kinds(&url, ", speed = 1.25", "");
    let Some(s) = Setup::new(&sp, &al) else {
        return;
    };
    s.run().unwrap();

    for id in ["intro", "middle", "outro"] {
        assert!(take_audio_path(&s.dir, id).is_file());
        assert!(take_words_path(&s.dir, id).is_file());
    }
    // Word times arrive in seconds and are stored rounded to milliseconds.
    let v = Video::load(&s.dir).expect("load");
    assert_eq!(v.scenes[0].cues["there"], 300);
    assert!(v.scenes[2].words.iter().all(|w| w.start_ms.is_some()));

    let seen = seen.lock().unwrap();
    let speech: Vec<_> = seen.iter().filter(|r| r.path.ends_with("speech")).collect();
    let aligns: Vec<_> = seen
        .iter()
        .filter(|r| r.path.ends_with("alignments"))
        .collect();
    // intro and outro have one segment, middle two.
    assert_eq!((speech.len(), aligns.len()), (4, 4));

    let body: serde_json::Value = serde_json::from_slice(&speech[0].body).unwrap();
    assert_eq!(body["model"], "kokoro");
    assert_eq!(body["voice"], "af_heart");
    assert_eq!(body["speed"], 1.25, "extra keys pass through");
    assert_eq!(body["response_format"], "wav");
    assert!(body["input"].as_str().unwrap().len() > 3);
    assert!(body.get("base_url").is_none() && body.get("kind").is_none());
    assert!(speech[0].auth.is_none());

    let form = aligns[0].text();
    assert!(aligns[0].content_type.starts_with("multipart/form-data"));
    assert_eq!(field(&form, "model"), "qwen3-align");
    assert_eq!(field(&form, "language"), "en");
    assert_eq!(field(&form, "text"), body["input"].as_str().unwrap());
    assert!(form.contains("name=\"file\"") && form.contains("audio/wav"));
    assert!(aligns[0].body.windows(4).any(|w| w == b"RIFF"));
}

#[test]
fn bearer_key_is_read_from_the_environment_and_never_hashed() {
    let (url, seen) = serve(StatusCode::OK);
    let key = "ESKER_TEST_KEY_PRESENT";
    let (sp, al) = kinds(&url, &format!(", api_key_env = \"{key}\""), "");
    let Some(s) = Setup::new(&sp, &al) else {
        return;
    };
    // The key lives only in this Env, so no process variable is touched.
    let mut env = crate::runtime_tests::process_env();
    env.vars.insert(key.into(), "s3cret-value".into());
    s.run_with(&env).unwrap();
    let seen = seen.lock().unwrap();
    let speech = seen.iter().find(|r| r.path.ends_with("speech")).unwrap();
    assert_eq!(speech.auth.as_deref(), Some("Bearer s3cret-value"));
    let words = std::fs::read_to_string(take_words_path(&s.dir, "intro")).unwrap();
    assert!(!words.contains("s3cret-value"));
}

#[test]
fn missing_key_variable_is_a_usage_error_naming_it() {
    let (url, seen) = serve(StatusCode::OK);
    let key = "ESKER_TEST_KEY_ABSENT";
    let (sp, al) = kinds(&url, &format!(", api_key_env = \"{key}\""), "");
    let Some(s) = Setup::new(&sp, &al) else {
        return;
    };
    let e = s.run().unwrap_err();
    assert_eq!(e.category, Category::Usage);
    assert!(e.message.contains(key), "{e}");
    assert_eq!(s.takes(), 0);
    assert!(seen.lock().unwrap().is_empty(), "no request without a key");
}

#[test]
fn http_errors_are_unavailable_with_status_and_body_and_write_no_take() {
    let (url, _) = serve(StatusCode::INTERNAL_SERVER_ERROR);
    let (sp, al) = kinds(&url, "", "");
    let Some(s) = Setup::new(&sp, &al) else {
        return;
    };
    let e = s.run().unwrap_err();
    assert_eq!(e.category, Category::Unavailable);
    assert!(
        e.message.contains("500") && e.message.contains("speech exploded"),
        "{e}"
    );
    assert!(e.message.contains("/v1/audio/speech"), "{e}");
    assert_eq!(s.takes(), 0);
}

#[test]
fn align_http_error_names_the_alignment_route() {
    // Speech works against a good server; align points at one that fails.
    let (good, _) = serve(StatusCode::OK);
    let (bad, _) = serve(StatusCode::BAD_GATEWAY);
    let (sp, _) = kinds(&good, "", "");
    let (_, al) = kinds(&bad, "", "");
    let Some(s) = Setup::new(&sp, &al) else {
        return;
    };
    let e = s.run().unwrap_err();
    assert_eq!(e.category, Category::Unavailable);
    assert!(
        e.message.contains("/v1/audio/alignments") && e.message.contains("502"),
        "{e}"
    );
    assert_eq!(s.takes(), 0);
}

#[test]
fn connection_refused_is_unavailable_with_no_take() {
    // Bind and drop to get a port nothing listens on.
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let (sp, al) = kinds(&format!("http://127.0.0.1:{port}"), "", "");
    let Some(s) = Setup::new(&sp, &al) else {
        return;
    };
    let e = s.run().unwrap_err();
    assert_eq!(e.category, Category::Unavailable);
    assert!(e.message.contains(&port.to_string()), "{e}");
    assert_eq!(s.takes(), 0);
}

#[test]
fn bad_table_settings_are_usage() {
    let Some(s) = Setup::new(
        "kind = \"openai-speech\", model = \"m\"",
        "kind = \"audiocpp-align\", base_url = \"http://x\", model = \"m\"",
    ) else {
        return;
    };
    let e = s.run().unwrap_err();
    assert_eq!(e.category, Category::Usage);
    assert!(e.message.contains("base_url"), "{e}");
}

#[test]
fn voice_hash_covers_http_settings() {
    let (url, _) = serve(StatusCode::OK);
    let (sp, al) = kinds(&url, "", "");
    let Some(s) = Setup::new(&sp, &al) else {
        return;
    };
    s.run().unwrap();
    let a = std::fs::read_to_string(take_words_path(&s.dir, "intro")).unwrap();
    let (sp2, al2) = kinds(&url, ", speed = 2.0", "");
    std::fs::write(
        &s.config,
        format!("[voice.stub]\nspeech = {{ {sp2} }}\nalign = {{ {al2} }}\n"),
    )
    .unwrap();
    let states = voice::run(
        &s.dir,
        None,
        true,
        false,
        &s.config,
        &crate::runtime_tests::process_env(),
        &belay_core::NoProgress,
    )
    .unwrap();
    assert!(states.iter().all(|r| r.status == "stale"), "{states:?}");
    assert!(!a.is_empty());
}
