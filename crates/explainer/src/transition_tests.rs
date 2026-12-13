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
