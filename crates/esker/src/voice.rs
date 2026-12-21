//! `esker voice`: turns each scene's narration into `takes/<id>.wav` and
//! `takes/<id>.words.json` through the providers a user config names, and reports which takes
//! are missing or stale.
//!
//! Nothing here runs at render time: `render` and `Video::load` only read the takes this module
//! wrote, so a render never starts a provider and never needs a network.
//!
//! A take records two hashes in its words file.
//! * `text_hash` covers the spoken text of each segment and the silence before it. Captions and
//!   mark names are not in it, so renaming a mark or editing a caption keeps the audio; moving a
//!   mark to another word is picked up when the cues are resolved at load.
//! * `voice_hash` covers the resolved speech and align settings, `kind` included. Settings name
//!   secrets by environment variable and this module never reads their values, so a key cannot
//!   leak into a hash. A `file` provider is hashed by its settings, not by the recordings'
//!   contents.
//!
//! Providers are one enum, `Provider`, with one `call`, so another kind is one more variant.
//! Kinds: `command`, `file`, `openai-speech` (POST /v1/audio/speech) and `audiocpp-align`
//! (POST /v1/audio/alignments). The HTTP kinds name a key by `api_key_env` and read its value
//! only when calling, so it is in neither the voice hash nor an error message.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use belay_core::{Categorize, Category, Env};

use crate::atomic::Staged;
use crate::doctor;
use crate::project::{
    Ms, SceneScript, Script, Segment, Take, TakeWord, take_audio_path, take_words_path,
};

/// A voice failure. `Usage` is the one category for a missing or unusable voice config, a
/// provider kind that cannot do the job, and an unset API key variable: the caller fixes the
/// config. `Unavailable` is a provider or program that cannot be reached or fails.
#[derive(Debug, thiserror::Error)]
#[error("{message}")]
pub struct VoiceError {
    pub category: Category,
    pub message: String,
}

impl Categorize for VoiceError {
    fn category(&self) -> Category {
        self.category
    }
}

fn fail<T>(category: Category, message: impl Into<String>) -> Result<T, VoiceError> {
    Err(VoiceError {
        category,
        message: message.into(),
    })
}

// ---- user config ----

#[derive(Deserialize)]
struct Config {
    #[serde(default)]
    voice: std::collections::BTreeMap<String, RawVoice>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawVoice {
    speech: toml::Table,
    align: Option<toml::Table>,
}

/// A voice from the user config with its providers built.
pub struct Voice {
    speech: Provider,
    align: Option<Provider>,
    /// SHA-256 of the canonical speech and align settings.
    voice_hash: String,
}

impl Voice {
    pub fn load(name: &str, project_dir: &Path, path: &Path) -> Result<Voice, VoiceError> {
        let text = std::fs::read_to_string(path).map_err(|e| VoiceError {
            category: Category::Usage,
            message: format!("{}: cannot read voice config: {e}", path.display()),
        })?;
        let config: Config = toml::from_str(&text).map_err(|e| VoiceError {
            category: Category::Usage,
            message: format!("{}: {}", path.display(), e.message()),
        })?;
        let Some(raw) = config.voice.get(name) else {
            let known: Vec<&str> = config.voice.keys().map(String::as_str).collect();
            return fail(
                Category::Usage,
                format!(
                    "{}: no voice \"{name}\" (known: {})",
                    path.display(),
                    if known.is_empty() {
                        "none".into()
                    } else {
                        known.join(", ")
                    }
                ),
            );
        };
        let at = |role: &str, e: String| VoiceError {
            category: Category::Usage,
            message: format!("{}: voice \"{name}\" {role}: {e}", path.display()),
        };
        let speech = Provider::from_table(&raw.speech, project_dir).map_err(|e| at("speech", e))?;
        let align = raw
            .align
            .as_ref()
            .map(|t| Provider::from_table(t, project_dir))
            .transpose()
            .map_err(|e| at("align", e))?;
        if matches!(align, Some(Provider::File { .. })) {
            return Err(at("align", "kind \"file\" is a speech provider".into()));
        }
        let settings = json!({
            "speech": canonical(&raw.speech),
            "align": raw.align.as_ref().map(canonical),
        });
        Ok(Voice {
            speech,
            align,
            voice_hash: sha256(serde_json::to_string(&settings).unwrap().as_bytes()),
        })
    }
}

/// A TOML table as JSON with keys sorted at every level.
fn canonical(t: &toml::Table) -> Value {
    fn sort(v: Value) -> Value {
        match v {
            Value::Object(m) => {
                let sorted: std::collections::BTreeMap<_, _> =
                    m.into_iter().map(|(k, v)| (k, sort(v))).collect();
                Value::Object(sorted.into_iter().collect())
            }
            Value::Array(a) => Value::Array(a.into_iter().map(sort).collect()),
            v => v,
        }
    }
    sort(serde_json::to_value(t).expect("a TOML table is valid JSON"))
}

fn sha256(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

// ---- providers ----

#[derive(Clone, Copy, PartialEq, Eq)]
enum Role {
    Speech,
    Align,
}

struct Request<'a> {
    role: Role,
    scene: &'a str,
    /// 1-based position among the scene's segments (used by `file`).
    segment: usize,
    segments_in_scene: usize,
    text: &'a str,
    /// For `Align`: the audio to align.
    audio: Option<&'a Path>,
    /// Where a command may write the audio it produces.
    out: &'a Path,
    /// Where an HTTP provider finds the value of its `api_key_env`.
    env: &'a Env,
}

struct Response {
    audio: PathBuf,
    words: Option<Vec<TakeWord>>,
}

enum Provider {
    /// Runs `run` (argv, no shell) with one JSON request on stdin.
    Command { run: Vec<String>, settings: Value },
    /// Recordings the author supplies.
    File { dir: PathBuf },
    /// `POST {base_url}/v1/audio/speech`; `body` is the JSON sent minus `input`.
    OpenAiSpeech {
        base_url: String,
        body: serde_json::Map<String, Value>,
        api_key_env: Option<String>,
    },
    /// `POST {base_url}/v1/audio/alignments` with a multipart form.
    AudioCppAlign {
        base_url: String,
        model: String,
        language: String,
        api_key_env: Option<String>,
    },
}

fn http_fields(t: &toml::Table) -> Result<(String, String, Option<String>), String> {
    let get = |k: &str| match t.get(k) {
        None => Ok(None),
        Some(v) => v
            .as_str()
            .map(|s| Some(s.to_string()))
            .ok_or(format!("{k} must be a string")),
    };
    let base_url = get("base_url")?.ok_or("needs base_url")?;
    let model = get("model")?.ok_or("needs model")?;
    Ok((
        base_url.trim_end_matches('/').to_string(),
        model,
        get("api_key_env")?,
    ))
}

fn http_client() -> Result<reqwest::blocking::Client, VoiceError> {
    reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(300))
        .build()
        .map_err(|e| VoiceError {
            category: Category::Unavailable,
            message: format!("cannot build an HTTP client: {e}"),
        })
}

/// Sends `req` (with the bearer key when `api_key_env` names one) and returns the body of a 2xx
/// reply. Failures name the URL, and for a bad status the first 200 characters of the body.
fn http_send(
    req: reqwest::blocking::RequestBuilder,
    url: &str,
    api_key_env: &Option<String>,
    env: &Env,
) -> Result<Vec<u8>, VoiceError> {
    let env_err = |message: String| VoiceError {
        category: Category::Unavailable,
        message,
    };
    let req = match api_key_env {
        Some(name) => {
            let key = env.get(name).ok_or_else(|| VoiceError {
                category: Category::Usage,
                message: format!("{url}: environment variable {name} is not set"),
            })?;
            req.bearer_auth(key)
        }
        None => req,
    };
    let resp = req
        .send()
        .map_err(|e| env_err(format!("{url}: request failed: {}", e.without_url())))?;
    let status = resp.status();
    let body = resp.bytes().map_err(|e| {
        env_err(format!(
            "{url}: reading the reply failed: {}",
            e.without_url()
        ))
    })?;
    if !status.is_success() {
        let text = String::from_utf8_lossy(&body);
        let head: String = text.chars().take(200).collect();
        return fail(
            Category::Unavailable,
            format!("{url}: HTTP {status}: {head}"),
        );
    }
    Ok(body.to_vec())
}

/// The aligner's reply: word times in seconds. The field names follow the Qwen3 aligner's own
/// output (`text`, `start_time`, `end_time`) and the plain `word`, `start`, `end` of the probe.
#[derive(Deserialize)]
struct AlignReply {
    words: Vec<AlignWord>,
}

#[derive(Deserialize)]
struct AlignWord {
    #[serde(alias = "text")]
    word: String,
    #[serde(alias = "start_time")]
    start: f64,
    #[serde(alias = "end_time")]
    end: f64,
}

impl Provider {
    fn from_table(t: &toml::Table, project_dir: &Path) -> Result<Provider, String> {
        let kind = t
            .get("kind")
            .and_then(|k| k.as_str())
            .ok_or("missing kind")?;
        match kind {
            "command" => {
                let run: Vec<String> = t
                    .get("run")
                    .and_then(|r| r.as_array())
                    .map(|a| {
                        a.iter()
                            .map(|v| v.as_str().map(String::from))
                            .collect::<Option<Vec<_>>>()
                    })
                    .unwrap_or(None)
                    .filter(|r| !r.is_empty())
                    .ok_or("kind \"command\" needs run = [\"program\", \"args\"...]")?;
                Ok(Provider::Command {
                    run,
                    settings: canonical(t),
                })
            }
            "file" => {
                let dir = t
                    .get("dir")
                    .and_then(|d| d.as_str())
                    .ok_or("kind \"file\" needs dir")?;
                Ok(Provider::File {
                    dir: project_dir.join(dir),
                })
            }
            "openai-speech" => {
                let (base_url, _, api_key_env) = http_fields(t)?;
                let mut body: serde_json::Map<String, Value> = canonical(t)
                    .as_object()
                    .cloned()
                    .expect("a table is an object");
                for k in ["kind", "base_url", "api_key_env"] {
                    body.remove(k);
                }
                body.entry("response_format").or_insert(json!("wav"));
                Ok(Provider::OpenAiSpeech {
                    base_url,
                    body,
                    api_key_env,
                })
            }
            "audiocpp-align" => {
                let (base_url, model, api_key_env) = http_fields(t)?;
                let language = match t.get("language") {
                    None => "en".to_string(),
                    Some(v) => v.as_str().ok_or("language must be a string")?.to_string(),
                };
                Ok(Provider::AudioCppAlign {
                    base_url,
                    model,
                    language,
                    api_key_env,
                })
            }
            other => Err(format!(
                "unsupported kind \"{other}\" (supported: command, file, openai-speech, audiocpp-align)"
            )),
        }
    }

    fn call(&self, req: &Request, project_dir: &Path) -> Result<Response, VoiceError> {
        match self {
            Provider::File { dir } => {
                if req.role == Role::Align {
                    return fail(Category::Usage, "kind \"file\" cannot align");
                }
                let name = if req.segments_in_scene == 1 {
                    format!("{}.wav", req.scene)
                } else {
                    format!("{}.{}.wav", req.scene, req.segment)
                };
                let audio = dir.join(name);
                if !audio.is_file() {
                    return fail(
                        Category::Unavailable,
                        format!("missing recording {}", audio.display()),
                    );
                }
                Ok(Response { audio, words: None })
            }
            Provider::OpenAiSpeech {
                base_url,
                body,
                api_key_env,
            } => {
                if req.role == Role::Align {
                    return fail(
                        Category::Usage,
                        "kind \"openai-speech\" is a speech provider",
                    );
                }
                let url = format!("{base_url}/v1/audio/speech");
                let mut payload = body.clone();
                payload.insert("input".into(), json!(req.text));
                let reply = http_send(
                    http_client()?.post(&url).json(&payload),
                    &url,
                    api_key_env,
                    req.env,
                )?;
                std::fs::write(req.out, reply).map_err(|e| io_err(req.out, e))?;
                if let Err(m) = wav_info(req.out) {
                    return fail(
                        Category::Unavailable,
                        format!(
                            "{url}: the reply is not a WAV file (set response_format = \"wav\"): {m}"
                        ),
                    );
                }
                Ok(Response {
                    audio: req.out.to_path_buf(),
                    words: None,
                })
            }
            Provider::AudioCppAlign {
                base_url,
                model,
                language,
                api_key_env,
            } => {
                let Some(audio) = req.audio else {
                    return fail(
                        Category::Usage,
                        "kind \"audiocpp-align\" needs audio to align",
                    );
                };
                let url = format!("{base_url}/v1/audio/alignments");
                let bytes = std::fs::read(audio).map_err(|e| io_err(audio, e))?;
                let form = reqwest::blocking::multipart::Form::new()
                    .part(
                        "file",
                        reqwest::blocking::multipart::Part::bytes(bytes)
                            .file_name("audio.wav")
                            .mime_str("audio/wav")
                            .expect("a valid mime type"),
                    )
                    .text("model", model.clone())
                    .text("text", req.text.to_string())
                    .text("language", language.clone());
                let reply = http_send(
                    http_client()?.post(&url).multipart(form),
                    &url,
                    api_key_env,
                    req.env,
                )?;
                let parsed: AlignReply = serde_json::from_slice(&reply).map_err(|e| {
                    let text = String::from_utf8_lossy(&reply);
                    VoiceError {
                        category: Category::Unavailable,
                        message: format!(
                            "{url}: unexpected reply ({e}): {}",
                            text.chars().take(200).collect::<String>()
                        ),
                    }
                })?;
                let ms = |s: f64| (s * 1000.0).round().max(0.0) as Ms;
                Ok(Response {
                    audio: audio.to_path_buf(),
                    words: Some(
                        parsed
                            .words
                            .into_iter()
                            .map(|w| TakeWord {
                                word: w.word,
                                start_ms: ms(w.start),
                                end_ms: ms(w.end),
                            })
                            .collect(),
                    ),
                })
            }
            Provider::Command { run, settings } => {
                let request = json!({
                    "role": if req.role == Role::Speech { "speech" } else { "align" },
                    "scene": req.scene,
                    "text": req.text,
                    "audio": req.audio,
                    "out": req.out,
                    "settings": settings,
                });
                let shown = run.join(" ");
                let mut child = Command::new(&run[0])
                    .args(&run[1..])
                    .current_dir(project_dir)
                    .stdin(Stdio::piped())
                    .stdout(Stdio::piped())
                    .stderr(Stdio::piped())
                    .spawn()
                    .map_err(|e| VoiceError {
                        category: Category::Unavailable,
                        message: format!("cannot start `{shown}`: {e}"),
                    })?;
                // The child may exit without reading; a closed pipe is reported by its status.
                let stdin = child.stdin.take().expect("piped");
                let body = request.to_string();
                let writer = std::thread::spawn(move || {
                    use std::io::Write;
                    let mut stdin = stdin;
                    let _ = stdin.write_all(body.as_bytes());
                });
                let output = child.wait_with_output().map_err(|e| VoiceError {
                    category: Category::Unavailable,
                    message: format!("`{shown}`: {e}"),
                })?;
                let _ = writer.join();
                let tail = || {
                    let err = String::from_utf8_lossy(&output.stderr);
                    let lines: Vec<&str> = err.lines().collect();
                    lines[lines.len().saturating_sub(5)..].join("\n")
                };
                if !output.status.success() {
                    return fail(
                        Category::Unavailable,
                        format!("`{shown}` failed ({}): {}", output.status, tail()),
                    );
                }
                #[derive(Deserialize)]
                struct Reply {
                    audio: PathBuf,
                    words: Option<Vec<TakeWord>>,
                }
                let reply: Reply =
                    serde_json::from_slice(&output.stdout).map_err(|e| VoiceError {
                        category: Category::Unavailable,
                        message: format!("`{shown}` printed bad JSON: {e}"),
                    })?;
                let audio = project_dir.join(reply.audio);
                if !audio.is_file() {
                    return fail(
                        Category::Unavailable,
                        format!(
                            "`{shown}` reported audio {} which is missing",
                            audio.display()
                        ),
                    );
                }
                Ok(Response {
                    audio,
                    words: reply.words,
                })
            }
        }
    }
}

// ---- status ----

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum TakeState {
    Fresh,
    Stale,
    Missing,
}

impl TakeState {
    pub fn as_str(self) -> &'static str {
        match self {
            TakeState::Fresh => "fresh",
            TakeState::Stale => "stale",
            TakeState::Missing => "missing",
        }
    }
}

fn text_hash(segments: &[Segment]) -> String {
    let canon: Vec<Value> = segments
        .iter()
        .map(|s| json!([s.pause_before_ms, s.text]))
        .collect();
    sha256(serde_json::to_string(&canon).unwrap().as_bytes())
}

fn scene_state(dir: &Path, scene: &SceneScript, voice: &Voice) -> TakeState {
    let wav = take_audio_path(dir, &scene.id);
    let json = take_words_path(dir, &scene.id);
    if !wav.is_file() || !json.is_file() {
        return TakeState::Missing;
    }
    let take: Option<Take> = std::fs::read_to_string(&json)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok());
    match take {
        Some(t)
            if t.text_hash == text_hash(&scene.segments) && t.voice_hash == voice.voice_hash =>
        {
            TakeState::Fresh
        }
        _ => TakeState::Stale,
    }
}

/// Each scene's take state, for `voice` and for a later `check`.
pub fn take_status(dir: &Path, script: &Script, voice: &Voice) -> Vec<(String, TakeState)> {
    script
        .scenes
        .iter()
        .map(|s| (s.id.clone(), scene_state(dir, s, voice)))
        .collect()
}

// ---- generation ----

/// `(sample_rate, channels, duration_ms)` of a PCM WAV file.
pub fn wav_info(path: &Path) -> Result<(u32, u16, Ms), String> {
    let b = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let bad = || format!("{}: not a PCM WAV file", path.display());
    if b.len() < 12 || &b[0..4] != b"RIFF" || &b[8..12] != b"WAVE" {
        return Err(bad());
    }
    let (mut rate, mut channels, mut byte_rate) = (0u32, 0u16, 0u32);
    let mut pos = 12;
    while pos + 8 <= b.len() {
        let size = u32::from_le_bytes(b[pos + 4..pos + 8].try_into().unwrap()) as usize;
        let body = pos + 8;
        match &b[pos..pos + 4] {
            b"fmt " if body + 16 <= b.len() => {
                channels = u16::from_le_bytes(b[body + 2..body + 4].try_into().unwrap());
                rate = u32::from_le_bytes(b[body + 4..body + 8].try_into().unwrap());
                byte_rate = u32::from_le_bytes(b[body + 8..body + 12].try_into().unwrap());
            }
            b"data" => {
                if byte_rate == 0 {
                    return Err(bad());
                }
                // A streamed WAV can carry a placeholder size; use what is present.
                let len = size.min(b.len() - body) as u64;
                return Ok((rate, channels, len * 1000 / byte_rate as u64));
            }
            _ => {}
        }
        pos = body + size + (size & 1);
    }
    Err(bad())
}

fn io_err(path: &Path, e: std::io::Error) -> VoiceError {
    VoiceError {
        category: Category::Storage,
        message: format!("{}: {e}", path.display()),
    }
}

/// Generates one scene's take: speech and words per segment, joined with the break silences.
fn generate(dir: &Path, scene: &SceneScript, voice: &Voice, env: &Env) -> Result<(), VoiceError> {
    let scratch = tempfile::tempdir().map_err(|e| io_err(Path::new("tempdir"), e))?;
    let n = scene.segments.len();

    struct Done {
        audio: PathBuf,
        duration: Ms,
        words: Vec<TakeWord>,
    }
    let mut done: Vec<Done> = Vec::new();
    for (i, seg) in scene.segments.iter().enumerate() {
        let out = scratch.path().join(format!("speech-{i}.wav"));
        let spoken = voice.speech.call(
            &Request {
                role: Role::Speech,
                scene: &scene.id,
                segment: i + 1,
                segments_in_scene: n,
                text: &seg.text,
                audio: None,
                out: &out,
                env,
            },
            dir,
        )?;
        let words = match spoken.words {
            Some(w) => w,
            None => {
                let Some(align) = &voice.align else {
                    return fail(
                        Category::Usage,
                        format!(
                            "scene \"{}\": the speech provider returns no word times and the voice has no align provider",
                            scene.id
                        ),
                    );
                };
                let aligned = align.call(
                    &Request {
                        role: Role::Align,
                        scene: &scene.id,
                        segment: i + 1,
                        segments_in_scene: n,
                        text: &seg.text,
                        audio: Some(&spoken.audio),
                        out: &scratch.path().join(format!("align-{i}.wav")),
                        env,
                    },
                    dir,
                )?;
                aligned.words.ok_or_else(|| VoiceError {
                    category: Category::Unavailable,
                    message: format!(
                        "scene \"{}\": the align provider returned no words",
                        scene.id
                    ),
                })?
            }
        };
        let (_, _, duration) = wav_info(&spoken.audio).map_err(|m| VoiceError {
            category: Category::Unavailable,
            message: m,
        })?;
        done.push(Done {
            audio: spoken.audio,
            duration,
            words,
        });
    }

    // Offset each segment's words by where it starts in the joined audio.
    let mut offset: Ms = 0;
    let mut words = Vec::new();
    for (seg, d) in scene.segments.iter().zip(&done) {
        offset += seg.pause_before_ms;
        words.extend(d.words.iter().map(|w| TakeWord {
            word: w.word.clone(),
            start_ms: w.start_ms + offset,
            end_ms: w.end_ms + offset,
        }));
        offset += d.duration;
    }

    let takes = dir.join("takes");
    std::fs::create_dir_all(&takes).map_err(|e| io_err(&takes, e))?;
    // Both files are written in full before either replaces the old take.
    let wav_path = take_audio_path(dir, &scene.id);
    let wav = Staged::new(&wav_path).map_err(|e| io_err(&wav_path, e))?;
    if done.len() == 1 && scene.segments[0].pause_before_ms == 0 {
        std::fs::copy(&done[0].audio, wav.path()).map_err(|e| io_err(&wav_path, e))?;
    } else {
        let (rate, channels, _) = wav_info(&done[0].audio).map_err(|m| VoiceError {
            category: Category::Unavailable,
            message: m,
        })?;
        let Some(ffmpeg) = doctor::find_on_path("ffmpeg", env) else {
            return fail(
                Category::Unavailable,
                "joining segments needs ffmpeg on PATH; run `esker doctor`",
            );
        };
        let layout = if channels == 1 { "mono" } else { "stereo" };
        let mut cmd = Command::new(ffmpeg);
        cmd.args(["-y", "-loglevel", "error", "-nostdin"]);
        let mut inputs = 0;
        for (seg, d) in scene.segments.iter().zip(&done) {
            if seg.pause_before_ms > 0 {
                cmd.args(["-f", "lavfi", "-t"])
                    .arg(format!("{:.3}", seg.pause_before_ms as f64 / 1000.0))
                    .arg("-i")
                    .arg(format!("anullsrc=r={rate}:cl={layout}"));
                inputs += 1;
            }
            cmd.arg("-i").arg(&d.audio);
            inputs += 1;
        }
        let labels: String = (0..inputs).map(|i| format!("[{i}:a]")).collect();
        cmd.arg("-filter_complex")
            .arg(format!("{labels}concat=n={inputs}:v=0:a=1[out]"))
            .args(["-map", "[out]", "-c:a", "pcm_s16le", "-f", "wav"]);
        let out = cmd
            .arg(wav.path())
            .output()
            .map_err(|e| io_err(&wav_path, e))?;
        if !out.status.success() {
            return fail(
                Category::Unavailable,
                format!(
                    "scene \"{}\": ffmpeg could not join the segments: {}",
                    scene.id,
                    String::from_utf8_lossy(&out.stderr).trim()
                ),
            );
        }
    }

    let take = Take {
        text_hash: text_hash(&scene.segments),
        voice_hash: voice.voice_hash.clone(),
        words,
    };
    let json_path = take_words_path(dir, &scene.id);
    let json = Staged::new(&json_path).map_err(|e| io_err(&json_path, e))?;
    let body = serde_json::to_string_pretty(&take).unwrap();
    std::fs::write(json.path(), body).map_err(|e| io_err(&json_path, e))?;

    // Another run on this project must not commit between the two renames, or one run's audio
    // would sit beside the other's word times under matching hashes. The lock is on the
    // directory itself, so it adds no file to the project, and drops with the handle.
    let lock = std::fs::File::open(&takes).map_err(|e| io_err(&takes, e))?;
    lock.lock().map_err(|e| io_err(&takes, e))?;
    wav.commit().map_err(|e| io_err(&wav_path, e))?;
    json.commit().map_err(|e| io_err(&json_path, e))
}

/// What `esker voice` did for one scene.
#[derive(Debug, serde::Serialize, schemars::JsonSchema)]
pub struct SceneReport {
    pub scene: String,
    /// `generated` after a run; `fresh`, `stale` or `missing` for a dry run or an untouched take;
    /// `silent` for a silent scene named by `--scene`, which has nothing to voice.
    pub status: String,
}

/// Brings the takes up to date, or with `dry_run` only reports their state. `force` makes a
/// fresh take again too.
pub fn run(
    dir: &Path,
    only_scene: Option<&str>,
    dry_run: bool,
    force: bool,
    config: &Path,
    env: &Env,
    progress: &dyn belay_core::Progress,
) -> Result<Vec<SceneReport>, VoiceError> {
    let script = Script::load(dir).map_err(|e| VoiceError {
        category: Category::Invalid,
        message: e.to_string(),
    })?;
    if let Some(id) = only_scene
        && !script.scenes.iter().any(|s| s.id == id)
    {
        // Answered before the voice is looked up: a silent scene needs none.
        if script.silent.iter().any(|s| s == id) {
            return Ok(vec![SceneReport {
                scene: id.to_string(),
                status: "silent".into(),
            }]);
        }
        return fail(
            Category::NotFound,
            format!("no scene \"{id}\" in video.toml"),
        );
    }
    // Only silent scenes (or none): there is no speech to voice.
    if script.scenes.is_empty() {
        return Ok(Vec::new());
    }
    let Some(name) = script.voice.as_deref() else {
        return fail(Category::Usage, "video.toml names no voice");
    };
    let voice = Voice::load(name, dir, config)?;
    let mut report = Vec::new();
    let states: Vec<_> = script
        .scenes
        .iter()
        .zip(take_status(dir, &script, &voice))
        .filter(|(scene, _)| only_scene.is_none_or(|id| id == scene.id))
        .collect();
    let wanted = |state: &TakeState| !dry_run && (force || *state != TakeState::Fresh);
    let total = states
        .iter()
        .filter(|(_, (_, state))| wanted(state))
        .count() as u64;
    let mut generated = 0;
    if total > 0 {
        progress.report(0, Some(total), "scenes");
    }
    for (scene, (_, state)) in states {
        let status = if wanted(&state) {
            generate(dir, scene, &voice, env)?;
            generated += 1;
            progress.report(generated, Some(total), &scene.id);
            "generated"
        } else {
            state.as_str()
        };
        report.push(SceneReport {
            scene: scene.id.clone(),
            status: status.into(),
        });
    }
    Ok(report)
}

/// One warning for each take in `dir` that no scene names, for the caller to report.
pub fn orphan_warnings(dir: &Path) -> Vec<String> {
    let Ok(script) = Script::load(dir) else {
        return Vec::new();
    };
    let ids: Vec<String> = script
        .scenes
        .iter()
        .map(|s| s.id.clone())
        .chain(script.silent)
        .collect();
    crate::project::orphan_takes(dir, &ids)
        .iter()
        .map(|t| crate::project::orphan_warning(t))
        .collect()
}
