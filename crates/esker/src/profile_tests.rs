//! Tests for the render profile: aggregation per scene and the printed table.

use crate::profile::{Lap, PhaseTimes, Profile, SceneLabel};
use std::time::Duration;

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

fn labels() -> Vec<SceneLabel> {
    vec![
        SceneLabel {
            name: "intro".into(),
            transition: false,
        },
        SceneLabel {
            name: "next".into(),
            transition: true,
        },
    ]
}

#[test]
fn chunks_of_one_scene_add_up_and_scenes_stay_apart() {
    let p = Profile::new(2);
    let chunk = PhaseTimes {
        frames: 10,
        seek: ms(20),
        capture: ms(100),
        ..PhaseTimes::default()
    };
    p.add(0, &chunk);
    p.add(0, &chunk);
    p.add(
        1,
        &PhaseTimes {
            frames: 5,
            composite: ms(50),
            ..PhaseTimes::default()
        },
    );
    p.add(
        1,
        &PhaseTimes {
            write: ms(7),
            ..PhaseTimes::default()
        },
    );
    let table = p.report(&labels(), 2, ms(1000));
    let rows: Vec<Vec<&str>> = table
        .lines()
        .map(|l| l.split_whitespace().collect())
        .collect();
    // header, two scenes, total, then three footer lines
    assert_eq!(rows[0][0], "scene");
    assert_eq!(rows[1][..4], ["0", "intro", "plain", "20"]);
    assert_eq!(rows[2][..4], ["1", "next", "transition", "5"]);
    let total = rows[3].as_slice();
    assert_eq!(total[0], "total");
    assert_eq!(total[1], "25", "frames");
    assert_eq!(total[3], "40", "seek ms");
}

#[test]
fn the_footer_reports_wall_worker_sum_audio_and_finish() {
    let p = Profile::new(2);
    p.add(
        0,
        &PhaseTimes {
            frames: 1,
            capture: ms(2000),
            write: ms(300),
            ..PhaseTimes::default()
        },
    );
    p.add_audio(ms(120));
    p.add_finish(ms(450));
    let table = p.report(&labels(), 4, ms(1000));
    assert!(table.contains("wall 1.0s with 4 workers"), "{table}");
    // The writer's 300 ms is not worker time.
    assert!(table.contains("worker-summed 2.0s (2.00x wall)"), "{table}");
    assert!(table.contains("writer 0.3s"), "{table}");
    assert!(table.contains("audio mix 120 ms"), "{table}");
    assert!(table.contains("ffmpeg finish 450 ms"), "{table}");
}

#[test]
fn a_scene_with_no_frames_prints_a_dash_per_frame() {
    let p = Profile::new(2);
    let table = p.report(&labels(), 1, ms(10));
    assert!(table.lines().nth(1).unwrap().ends_with('-'), "{table}");
}

#[test]
fn a_lap_that_is_off_reads_zero() {
    let mut off = Lap::start(false);
    assert_eq!(off.lap(), Duration::ZERO);
    let mut on = Lap::start(true);
    std::thread::sleep(ms(2));
    assert!(on.lap() >= ms(2));
}
