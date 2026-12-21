use crate::transition::*;

fn solid(w: u32, h: u32, rgba: [u8; 4]) -> Vec<u8> {
    let data: Vec<u8> = (0..w * h).flat_map(|_| rgba).collect();
    encode(w, h, png::ColorType::Rgba, &data).unwrap()
}

#[test]
fn ease_is_monotonic_and_pinned_at_the_ends() {
    assert!(ease(0.0).abs() < 1e-9);
    assert!((ease(1.0) - 1.0).abs() < 1e-9);
    let mut last = 0.0;
    for i in 1..=100 {
        let v = ease(i as f64 / 100.0);
        assert!(v >= last, "not monotonic at {i}");
        last = v;
    }
    // cubic-bezier(0.45, 0, 0.25, 1) is slow at first and past the diagonal midway.
    assert!(ease(0.25) < 0.25);
    assert!(ease(0.75) > 0.75);
}

#[test]
fn wipe_takes_incoming_left_of_the_edge_and_outgoing_right_of_it() {
    let (a, b) = (
        solid(40, 4, [255, 0, 0, 255]),
        solid(40, 4, [0, 0, 255, 255]),
    );
    let png = composite(Kind::Wipe, &a, &b, 3, 8).unwrap();
    let (w, h, px) = decode_rgba(&png).unwrap();
    assert_eq!((w, h), (40, 4));
    let edge = wipe_edge(3, 8, 40);
    assert!(edge > 0 && edge < 40);
    for y in 0..h {
        for x in 0..w {
            let p = &px[((y * w + x) * 4) as usize..][..4];
            let want = if x < edge {
                [0, 0, 255, 255]
            } else {
                [255, 0, 0, 255]
            };
            assert_eq!(p, want, "pixel {x},{y}");
        }
    }
}

#[test]
fn wipe_first_frame_is_mostly_outgoing_and_last_mostly_incoming() {
    assert!(wipe_edge(0, 20, 100) < 20);
    assert!(wipe_edge(19, 20, 100) > 80);
}

#[test]
fn crossfade_is_an_integer_blend() {
    let (a, b) = (solid(4, 4, [200, 0, 0, 255]), solid(4, 4, [0, 100, 0, 255]));
    // j = 1, n = 3: progress 0.5, w = 128.
    let (_, _, px) = decode_rgba(&composite(Kind::Crossfade, &a, &b, 1, 3).unwrap()).unwrap();
    assert_eq!(&px[..4], [100, 50, 0, 255]);
}

#[test]
fn composite_is_byte_stable_and_rejects_mismatched_sizes() {
    let (a, b) = (solid(8, 8, [1, 2, 3, 255]), solid(8, 8, [9, 8, 7, 255]));
    let one = composite(Kind::Wipe, &a, &b, 2, 5).unwrap();
    assert_eq!(one, composite(Kind::Wipe, &a, &b, 2, 5).unwrap());
    let small = solid(4, 8, [0, 0, 0, 255]);
    assert!(composite(Kind::Wipe, &a, &small, 0, 2).is_err());
}

#[test]
fn rgb_frames_stay_rgb() {
    let rgb = |c: [u8; 3]| {
        let data: Vec<u8> = (0..16).flat_map(|_| c).collect();
        encode(4, 4, png::ColorType::Rgb, &data).unwrap()
    };
    let out = composite(
        Kind::Crossfade,
        &rgb([0, 0, 0]),
        &rgb([255, 255, 255]),
        0,
        1,
    )
    .unwrap();
    assert_eq!(decode(&out).unwrap().color, png::ColorType::Rgb);
}

/// A 32x16 RGBA frame whose colour varies in x and y, so slides and zooms are visible.
fn gradient(w: u32, h: u32, base: [u8; 3]) -> Vec<u8> {
    let mut data = Vec::new();
    for y in 0..h {
        for x in 0..w {
            data.extend([
                base[0].wrapping_add((x * 7) as u8),
                base[1].wrapping_add((y * 11) as u8),
                base[2].wrapping_add(((x ^ y) * 5) as u8),
                255,
            ]);
        }
    }
    encode(w, h, png::ColorType::Rgba, &data).unwrap()
}

fn fnv(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf29ce484222325, |h, &b| {
        (h ^ b as u64).wrapping_mul(0x100000001b3)
    })
}

#[test]
fn wipe_and_crossfade_bytes_are_pinned() {
    let (a, b) = (
        gradient(32, 16, [10, 20, 30]),
        gradient(32, 16, [200, 100, 50]),
    );
    let got: Vec<u64> = [Kind::Wipe, Kind::Crossfade]
        .iter()
        .flat_map(|&k| (0..5).map(move |j| (k, j)))
        .map(|(k, j)| fnv(&composite(k, &a, &b, j, 5).unwrap()))
        .collect();
    assert_eq!(got, PINNED);
}
const PINNED: [u64; 10] = [
    9053401644919532945,
    12388888519144071440,
    9704347012182817623,
    14711272852400211788,
    10397183419051040164,
    12717836112710958730,
    13131373277350370196,
    3259506268477879886,
    2778209454884124620,
    1070344809864729467,
];

fn px(png: &[u8]) -> Vec<u8> {
    decode_rgba(png).unwrap().2
}

fn distance(a: &[u8], b: &[u8]) -> u64 {
    a.iter().zip(b).map(|(&x, &y)| x.abs_diff(y) as u64).sum()
}

#[test]
fn every_name_parses_and_the_unknown_message_lists_them_all() {
    for (name, kind, _) in Kind::ALL {
        assert_eq!(Kind::parse(name), Some(kind));
    }
    assert_eq!(Kind::ALL.len(), 5);
    assert_eq!(Kind::parse("spin"), None);
    assert_eq!(Kind::parse("cut"), None);
    let msg = Kind::unknown_message("spin");
    for (name, ..) in Kind::ALL {
        assert!(msg.contains(&format!("{name:?}")), "{msg}");
    }
    assert!(
        msg.contains("leave `transition` out for a hard cut"),
        "{msg}"
    );
}

#[test]
fn flash_whip_and_zoom_first_middle_and_last_frames() {
    let (a, b) = (
        gradient(32, 16, [10, 20, 30]),
        gradient(32, 16, [200, 100, 50]),
    );
    let (pa, pb) = (px(&a), px(&b));
    let n = 9;
    for kind in [Kind::Flash, Kind::Whip, Kind::Zoom] {
        let frame = |j| composite(kind, &a, &b, j, n).unwrap();
        let (first, mid, last) = (frame(0), frame(n / 2), frame(n - 1));
        for f in [&first, &mid, &last] {
            let r = decode(f).unwrap();
            assert_eq!(r.color, png::ColorType::Rgba, "{kind:?}");
            assert_eq!(decode_rgba(f).unwrap().0, 32);
            assert_eq!(decode_rgba(f).unwrap().1, 16);
        }
        let (f0, f2) = (px(&first), px(&last));
        assert!(
            distance(&f0, &pa) < distance(&f0, &pb),
            "{kind:?} first is outgoing-ish"
        );
        assert!(
            distance(&f2, &pb) < distance(&f2, &pa),
            "{kind:?} last is incoming-ish"
        );
        assert_ne!(px(&mid), pa, "{kind:?} middle");
        assert_ne!(px(&mid), pb, "{kind:?} middle");
        assert_eq!(mid, frame(n / 2), "{kind:?} is byte-stable");
    }
}

#[test]
fn flash_peaks_at_white_and_keeps_rgb() {
    let rgb = |c: [u8; 3]| {
        let data: Vec<u8> = (0..16).flat_map(|_| c).collect();
        encode(4, 4, png::ColorType::Rgb, &data).unwrap()
    };
    let (a, b) = (rgb([0, 0, 0]), rgb([0, 0, 0]));
    // j = 1, n = 3: progress 0.5, the start of the second half, w = 0: pure white.
    let out = composite(Kind::Flash, &a, &b, 1, 3).unwrap();
    assert_eq!(decode(&out).unwrap().color, png::ColorType::Rgb);
    assert_eq!(&px(&out)[..4], [255, 255, 255, 255]);
}

#[test]
fn whip_slides_the_pair_left() {
    let (a, b) = (
        solid(40, 4, [255, 0, 0, 255]),
        solid(40, 4, [0, 0, 255, 255]),
    );
    let out = px(&composite(Kind::Whip, &a, &b, 0, 1).unwrap());
    // Mid-slide: red on the far left, blue on the far right.
    assert!(out[0] > out[2]);
    let last = (39 * 4) as usize;
    assert!(out[last + 2] > out[last]);
}

#[test]
fn zoom_pushes_into_the_outgoing_frame() {
    // A bright centre pixel block on black grows when zoomed.
    let (w, h) = (40u32, 40u32);
    let mut data = vec![0u8; (w * h * 4) as usize];
    for y in 0..h {
        for x in 0..w {
            let i = ((y * w + x) * 4) as usize;
            data[i + 3] = 255;
            if (16..24).contains(&x) && (16..24).contains(&y) {
                data[i] = 255;
            }
        }
    }
    let a = encode(w, h, png::ColorType::Rgba, &data).unwrap();
    let black = solid(w, h, [0, 0, 0, 255]);
    let lit = |f: &[u8]| px(f).chunks(4).filter(|p| p[0] > 128).count();
    let first = lit(&composite(Kind::Zoom, &a, &black, 0, 8).unwrap());
    let later = lit(&composite(Kind::Zoom, &a, &black, 2, 8).unwrap());
    assert!(later > first && first >= 64, "{first} {later}");
}

/// Release-build timing per transition frame: `cargo test --release -p esker -- --ignored
/// --nocapture transition_timing`. Includes the PNG decode and encode.
#[test]
#[ignore]
#[allow(clippy::disallowed_macros)]
fn transition_timing_at_1080p() {
    let (w, h) = (1920u32, 1080u32);
    let (a, b) = (gradient(w, h, [10, 20, 30]), gradient(w, h, [200, 100, 50]));
    for (name, kind, _) in Kind::ALL {
        let start = std::time::Instant::now();
        for j in 0..20 {
            composite(kind, &a, &b, j, 20).unwrap();
        }
        eprintln!(
            "TIMING {name}: {:.1} ms/frame",
            start.elapsed().as_secs_f64() * 50.0
        );
    }
}

/// Writes the middle frame of each kind to /private/tmp/esker-transitions for a person to look at:
/// `cargo test -p esker -- --ignored write_transition_samples`.
#[test]
#[ignore]
fn write_transition_samples() {
    let dir = std::path::Path::new("/private/tmp/esker-transitions");
    std::fs::create_dir_all(dir).unwrap();
    let (a, b) = (
        gradient(320, 180, [10, 20, 30]),
        gradient(320, 180, [200, 100, 50]),
    );
    for (name, kind, _) in Kind::ALL {
        for j in [0, 4, 9] {
            let png = composite(kind, &a, &b, j, 10).unwrap();
            std::fs::write(dir.join(format!("{name}-{j}.png")), png).unwrap();
        }
    }
}
