//! Opt-in per-phase timing of a render (`explainer render --profile`).
//!
//! Each phase is wall-clock latency of an await, summed over the workers that ran it. It is not
//! CPU time: with N workers the summed total is about N times the elapsed wall time when the
//! workers are busy. Timing only wraps awaits that exist anyway, so frames are unchanged, and
//! when profiling is off nothing here reads the clock.

use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Worker-summed time per phase for one scene (or for the whole render, in `Profile::extra`).
#[derive(Debug, Default, Clone, PartialEq)]
pub struct PhaseTimes {
    /// Output frames this row accounts for.
    pub frames: u32,
    /// Browser start and page load until `__seek` exists (the outgoing scene's too).
    pub load: Duration,
    /// `__seek(ms)` evaluate.
    pub seek: Duration,
    /// Waiting for the next animation frame after the seek.
    pub settle: Duration,
    /// `Page.captureScreenshot` round trip (PNG encode in the browser, transfer).
    pub capture: Duration,
    /// Base64 decode of the screenshot.
    pub decode: Duration,
    /// Transition composite (decode two PNGs, blend, encode PNG).
    pub composite: Duration,
    /// A worker blocked sending a finished frame to the writer (the writer is the bottleneck).
    pub send_wait: Duration,
    /// The writer's `write` of a frame (pipe to ffmpeg's stdin, or a file). Not worker time.
    pub write: Duration,
}

impl PhaseTimes {
    pub fn add(&mut self, o: &PhaseTimes) {
        self.frames += o.frames;
        self.load += o.load;
        self.seek += o.seek;
        self.settle += o.settle;
        self.capture += o.capture;
        self.decode += o.decode;
        self.composite += o.composite;
        self.send_wait += o.send_wait;
        self.write += o.write;
    }

    fn total(&self) -> Duration {
        self.load
            + self.seek
            + self.settle
            + self.capture
            + self.decode
            + self.composite
            + self.send_wait
            + self.write
    }
}

/// A clock that only runs when profiling is on.
#[derive(Clone, Copy)]
pub struct Lap(Option<Instant>);

impl Lap {
    pub fn start(on: bool) -> Lap {
        Lap(on.then(Instant::now))
    }

    /// Time since `start` (zero when off), and restart.
    pub fn lap(&mut self) -> Duration {
        match &mut self.0 {
            Some(t) => {
                let now = Instant::now();
                let d = now - *t;
                *t = now;
                d
            }
            None => Duration::ZERO,
        }
    }
}

/// What the report needs to know about a scene.
pub struct SceneLabel {
    pub name: String,
    pub transition: bool,
}

pub struct Profile {
    scenes: Mutex<Vec<PhaseTimes>>,
    /// Phases that belong to no scene: ffmpeg's finish (wait for exit) in `finish`, the audio
    /// mix in `audio`.
    finish: Mutex<Duration>,
    audio: Mutex<Duration>,
}

impl Profile {
    pub fn new(scenes: usize) -> Profile {
        Profile {
            scenes: Mutex::new(vec![PhaseTimes::default(); scenes]),
            finish: Mutex::new(Duration::ZERO),
            audio: Mutex::new(Duration::ZERO),
        }
    }

    pub fn add(&self, scene: usize, t: &PhaseTimes) {
        self.scenes.lock().expect("profile lock")[scene].add(t);
    }

    pub fn add_finish(&self, d: Duration) {
        *self.finish.lock().expect("profile lock") += d;
    }

    pub fn add_audio(&self, d: Duration) {
        *self.audio.lock().expect("profile lock") += d;
    }

    /// A text table: one row per scene, a totals row, then the phases outside any scene.
    pub fn report(&self, labels: &[SceneLabel], workers: usize, wall: Duration) -> String {
        let scenes = self.scenes.lock().expect("profile lock");
        let ms = |d: Duration| format!("{:.0}", d.as_secs_f64() * 1000.0);
        let mut rows: Vec<[String; 13]> = Vec::new();
        let header = [
            "scene",
            "kind",
            "frames",
            "load",
            "seek",
            "settle",
            "capture",
            "decode",
            "composite",
            "send-wait",
            "write",
            "total",
            "ms/frame",
        ]
        .map(String::from);
        let mut sum = PhaseTimes::default();
        let row = |name: String, kind: &str, t: &PhaseTimes| {
            let per = if t.frames == 0 {
                "-".to_string()
            } else {
                format!("{:.1}", t.total().as_secs_f64() * 1000.0 / t.frames as f64)
            };
            [
                name,
                kind.to_string(),
                t.frames.to_string(),
                ms(t.load),
                ms(t.seek),
                ms(t.settle),
                ms(t.capture),
                ms(t.decode),
                ms(t.composite),
                ms(t.send_wait),
                ms(t.write),
                ms(t.total()),
                per,
            ]
        };
        for (i, t) in scenes.iter().enumerate() {
            let label = &labels[i];
            let kind = if label.transition {
                "transition"
            } else {
                "plain"
            };
            rows.push(row(format!("{i} {}", label.name), kind, t));
            sum.add(t);
        }
        rows.push(row("total".into(), "", &sum));

        let mut width = [0usize; 13];
        for r in std::iter::once(&header).chain(rows.iter()) {
            for (w, c) in width.iter_mut().zip(r) {
                *w = (*w).max(c.chars().count());
            }
        }
        let mut out = String::new();
        for r in std::iter::once(&header).chain(rows.iter()) {
            let line: Vec<String> = r
                .iter()
                .zip(&width)
                .enumerate()
                .map(|(c, (cell, w))| {
                    if c < 2 {
                        format!("{cell:<w$}")
                    } else {
                        format!("{cell:>w$}")
                    }
                })
                .collect();
            out.push_str(line.join("  ").trim_end());
            out.push('\n');
        }
        let worker_total = sum.total() - sum.write;
        out.push_str(&format!(
            "times are ms of wall-clock latency summed over workers, not CPU; write is the single writer's\n\
             wall {:.1}s with {workers} workers; worker-summed {:.1}s ({:.2}x wall); writer {:.1}s\n\
             audio mix {} ms; ffmpeg finish {} ms\n",
            wall.as_secs_f64(),
            worker_total.as_secs_f64(),
            worker_total.as_secs_f64() / wall.as_secs_f64().max(f64::EPSILON),
            sum.write.as_secs_f64(),
            ms(*self.audio.lock().expect("profile lock")),
            ms(*self.finish.lock().expect("profile lock")),
        ));
        out
    }
}
