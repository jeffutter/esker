//! Transitions: the composite of an outgoing and an incoming frame.
//!
//! A transition into scene `s` of `n` frames overlaps the last `n` frames of the outgoing scene
//! with the first `n` of scene `s`. Overlap frame `j` (0-based) is `composite(kind, outgoing,
//! incoming, j, n)`, a pure function of the two PNGs and `(j, n)`, so it is the same under any
//! worker count or visit order.
//!
//! - `progress = (j + 1) / (n + 1)`, so the first overlap frame is not the outgoing scene alone
//!   and the last is not the incoming scene alone.
//! - `Wipe`: the incoming scene is on top, never faded. It is revealed left to right through a
//!   hard edge at `x = round(ease(progress) * width)`; columns `x' < x` come from the incoming
//!   frame, the rest from the outgoing one. `ease` is the pilot's `cubic-bezier(0.45, 0, 0.25, 1)`.
//! - `Crossfade`: every channel is `(a * (256 - w) + b * w + 128) >> 8` with `w =
//!   round(progress * 256)`, `a` outgoing and `b` incoming. Integer arithmetic only.
//!
//! - `Flash`: the first half fades the outgoing frame to white and the second fades white to the
//!   incoming one, with the crossfade blend (`w = round(2 * progress * 256)` in the first half,
//!   `round((2 * progress - 1) * 256)` in the second; white is 255 in RGB). Alpha is the crossfade
//!   of the two frames' alpha.
//! - `Whip`: the outgoing and incoming frames sit side by side and the pair slides left by
//!   `round(ease(progress) * width)` columns. Each row is then box-blurred horizontally (edges
//!   clamped) with radius `round(0.06 * width * 4 * progress * (1 - progress))`, so the blur peaks
//!   mid-slide and vanishes at the ends. Integer prefix sums only.
//! - `Zoom`: with `q = ease(progress)`, the outgoing frame is scaled about the centre by `1 + q/2`
//!   and the incoming frame by `1 + (1 - q)/2` (16.16 fixed point, nearest-neighbour), and the two
//!   are crossfaded with `w = clamp((q - 0.4) / 0.2, 0, 1)` so the swap happens around the middle.
//!
//! Output is 8-bit RGB or RGBA (the colour type of the incoming frame) with fixed encoder
//! settings, so the bytes are stable.

use std::io::Cursor;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Wipe,
    Crossfade,
    Flash,
    Whip,
    Zoom,
}

impl Kind {
    /// Every transition with its name and what it looks like, the one list the parser, the error
    /// message, the schemas and the docs are built from.
    pub const ALL: [(&'static str, Kind, &'static str); 5] = [
        ("wipe", Kind::Wipe, "a hard edge sweeps left to right"),
        ("crossfade", Kind::Crossfade, "a calm blend"),
        ("flash", Kind::Flash, "dip to white, for an emphatic beat"),
        (
            "whip",
            Kind::Whip,
            "a fast sideways slide with motion blur, for quick pacing",
        ),
        (
            "zoom",
            Kind::Zoom,
            "push into the old scene and land in the new one",
        ),
    ];

    pub fn parse(name: &str) -> Option<Kind> {
        Self::ALL
            .iter()
            .find(|(n, ..)| *n == name)
            .map(|&(_, k, _)| k)
    }

    /// Every name, quoted: `"a", "b" or "c"`.
    pub fn name_list() -> String {
        or_list(Self::ALL.iter().map(|(n, ..)| format!("{n:?}")))
    }

    /// Every name with its description: `"a" (..), "b" (..) or "c" (..)`.
    pub fn described_list() -> String {
        or_list(Self::ALL.iter().map(|(n, _, d)| format!("{n:?} ({d})")))
    }

    /// The schema description of a scene's `transition` field.
    pub fn field_description() -> String {
        format!(
            "How this scene comes in. {}. Leave it out for a hard cut (there is no \"cut\" value). \
             Not allowed on the first scene.",
            Self::described_list()
        )
    }

    /// The error for an unknown `transition` value.
    pub fn unknown_message(name: &str) -> String {
        format!(
            "unknown transition {name:?} (expected {}; leave `transition` out for a hard cut)",
            Self::name_list()
        )
    }
}

fn or_list(items: impl Iterator<Item = String>) -> String {
    let mut items: Vec<String> = items.collect();
    let last = items.pop().expect("Kind::ALL is not empty");
    format!("{} or {last}", items.join(", "))
}

/// `(a * (256 - w) + b * w + 128) >> 8`, the crossfade blend of one channel.
fn blend(a: u8, b: u8, w: u32) -> u8 {
    ((a as u32 * (256 - w) + b as u32 * w + 128) >> 8) as u8
}

/// Horizontal box blur of every row with clamped edges, by prefix sums.
fn box_blur_rows(data: &mut [u8], width: usize, channels: usize, r: usize) {
    if r == 0 {
        return;
    }
    let row_len = width * channels;
    let mut prefix = vec![0u32; (width + 1) * channels];
    for row in data.chunks_mut(row_len) {
        for x in 0..width {
            for c in 0..channels {
                prefix[(x + 1) * channels + c] =
                    prefix[x * channels + c] + row[x * channels + c] as u32;
            }
        }
        for x in 0..width {
            let (lo, hi) = (x.saturating_sub(r), (x + r + 1).min(width));
            let count = (hi - lo) as u32;
            for c in 0..channels {
                let sum = prefix[hi * channels + c] - prefix[lo * channels + c];
                row[x * channels + c] = ((sum + count / 2) / count) as u8;
            }
        }
    }
}

/// `data` scaled about its centre by `scale` (16.16 fixed point, at least 1.0), nearest-neighbour.
fn scale_about_centre(
    data: &[u8],
    width: usize,
    height: usize,
    channels: usize,
    scale: i64,
) -> Vec<u8> {
    let mut out = vec![0u8; data.len()];
    let src = |d: usize, len: usize| -> usize {
        let half = (2 * d as i64 + 1 - len as i64) * 65536 / scale;
        ((len as i64 + half - 1).div_euclid(2)).clamp(0, len as i64 - 1) as usize
    };
    let xs: Vec<usize> = (0..width).map(|x| src(x, width)).collect();
    for y in 0..height {
        let sy = src(y, height);
        for (x, &sx) in xs.iter().enumerate() {
            let (o, i) = ((y * width + x) * channels, (sy * width + sx) * channels);
            out[o..o + channels].copy_from_slice(&data[i..i + channels]);
        }
    }
    out
}

/// `cubic-bezier(0.45, 0, 0.25, 1)` at `x` in 0..=1, by bisection on the x curve (fixed
/// iteration count, so the result is the same on every run).
pub(crate) fn ease(x: f64) -> f64 {
    const P1: (f64, f64) = (0.45, 0.0);
    const P2: (f64, f64) = (0.25, 1.0);
    let at = |t: f64, a: f64, b: f64| {
        let u = 1.0 - t;
        3.0 * u * u * t * a + 3.0 * u * t * t * b + t * t * t
    };
    let (mut lo, mut hi) = (0.0f64, 1.0f64);
    for _ in 0..60 {
        let mid = (lo + hi) / 2.0;
        if at(mid, P1.0, P2.0) < x {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    at((lo + hi) / 2.0, P1.1, P2.1)
}

pub(crate) struct Raster {
    width: u32,
    height: u32,
    pub(crate) color: png::ColorType,
    data: Vec<u8>,
}

pub(crate) fn decode(bytes: &[u8]) -> Result<Raster, String> {
    let mut decoder = png::Decoder::new(Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::EXPAND);
    let mut reader = decoder.read_info().map_err(|e| e.to_string())?;
    let mut data = vec![0; reader.output_buffer_size().ok_or("frame too large")?];
    let info = reader.next_frame(&mut data).map_err(|e| e.to_string())?;
    if info.bit_depth != png::BitDepth::Eight
        || !matches!(info.color_type, png::ColorType::Rgb | png::ColorType::Rgba)
    {
        return Err(format!(
            "unsupported frame format {:?} {:?}",
            info.color_type, info.bit_depth
        ));
    }
    data.truncate(info.buffer_size());
    Ok(Raster {
        width: info.width,
        height: info.height,
        color: info.color_type,
        data,
    })
}

/// Bring `r` to `color` (an RGB frame gains an opaque alpha; RGBA loses it).
fn to_color(r: &Raster, color: png::ColorType) -> Vec<u8> {
    if r.color == color {
        return r.data.clone();
    }
    match (r.color, color) {
        (png::ColorType::Rgb, png::ColorType::Rgba) => r
            .data
            .as_chunks::<3>()
            .0
            .iter()
            .flat_map(|p| [p[0], p[1], p[2], 255])
            .collect(),
        _ => r
            .data
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|p| [p[0], p[1], p[2]])
            .collect(),
    }
}

pub(crate) fn encode(
    width: u32,
    height: u32,
    color: png::ColorType,
    data: &[u8],
) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let mut enc = png::Encoder::new(&mut out, width, height);
    enc.set_color(color);
    enc.set_depth(png::BitDepth::Eight);
    enc.set_compression(png::Compression::Fast);
    enc.set_filter(png::Filter::Sub);
    let mut w = enc.write_header().map_err(|e| e.to_string())?;
    w.write_image_data(data).map_err(|e| e.to_string())?;
    w.finish().map_err(|e| e.to_string())?;
    Ok(out)
}

/// Frame `j` of an `n`-frame transition, as PNG bytes. Both inputs must be PNGs of one size.
pub fn composite(
    kind: Kind,
    outgoing: &[u8],
    incoming: &[u8],
    j: u32,
    n: u32,
) -> Result<Vec<u8>, String> {
    let progress = (j as f64 + 1.0) / (n as f64 + 1.0);
    let (a, b) = (decode(outgoing)?, decode(incoming)?);
    if (a.width, a.height) != (b.width, b.height) {
        return Err(format!(
            "transition frames differ in size: {}x{} vs {}x{}",
            a.width, a.height, b.width, b.height
        ));
    }
    let color = b.color;
    let channels = color.samples();
    let (a_data, b_data) = (to_color(&a, color), &b.data);
    let mut out = a_data.clone();
    match kind {
        Kind::Wipe => {
            let edge = (ease(progress) * b.width as f64).round() as usize;
            let row = b.width as usize * channels;
            for y in 0..b.height as usize {
                let (from, to) = (y * row, y * row + edge * channels);
                out[from..to].copy_from_slice(&b_data[from..to]);
            }
        }
        Kind::Crossfade => {
            let w = (progress * 256.0).round() as u32;
            for (o, (&x, &y)) in out.iter_mut().zip(a_data.iter().zip(b_data.iter())) {
                *o = blend(x, y, w);
            }
        }
        Kind::Flash => {
            let (width, height) = (b.width as usize, b.height as usize);
            let first_half = progress < 0.5;
            let w = if first_half {
                (progress * 2.0 * 256.0).round() as u32
            } else {
                ((progress * 2.0 - 1.0) * 256.0).round() as u32
            };
            let alpha_w = (progress * 256.0).round() as u32;
            for i in 0..width * height {
                for c in 0..channels {
                    let k = i * channels + c;
                    out[k] = if c == 3 {
                        blend(a_data[k], b_data[k], alpha_w)
                    } else if first_half {
                        blend(a_data[k], 255, w)
                    } else {
                        blend(255, b_data[k], w)
                    };
                }
            }
        }
        Kind::Whip => {
            let (width, height) = (b.width as usize, b.height as usize);
            let offset = (ease(progress) * width as f64).round() as usize;
            let row = width * channels;
            for y in 0..height {
                let (a_row, b_row) = (&a_data[y * row..][..row], &b_data[y * row..][..row]);
                let o = &mut out[y * row..][..row];
                let keep = (width - offset) * channels;
                o[..keep].copy_from_slice(&a_row[offset * channels..]);
                o[keep..].copy_from_slice(&b_row[..offset * channels]);
            }
            let r = (0.06 * width as f64 * 4.0 * progress * (1.0 - progress)).round() as usize;
            box_blur_rows(&mut out, width, channels, r);
        }
        Kind::Zoom => {
            let (width, height) = (b.width as usize, b.height as usize);
            let q = ease(progress);
            let fixed = |s: f64| (s * 65536.0).round() as i64;
            let za = scale_about_centre(&a_data, width, height, channels, fixed(1.0 + q * 0.5));
            let zb = scale_about_centre(
                b_data,
                width,
                height,
                channels,
                fixed(1.0 + (1.0 - q) * 0.5),
            );
            let w = (((q - 0.4) / 0.2).clamp(0.0, 1.0) * 256.0).round() as u32;
            for (o, (&x, &y)) in out.iter_mut().zip(za.iter().zip(zb.iter())) {
                *o = blend(x, y, w);
            }
        }
    }
    encode(b.width, b.height, color, &out)
}

/// Decode a PNG to RGBA pixels, row-major (test helper for the callers' assertions).
#[cfg(test)]
pub fn decode_rgba(bytes: &[u8]) -> Result<(u32, u32, Vec<u8>), String> {
    let r = decode(bytes)?;
    let data = to_color(&r, png::ColorType::Rgba);
    Ok((r.width, r.height, data))
}

/// The wipe edge column for frame `j` of `n` at `width` (test helper).
#[cfg(test)]
pub fn wipe_edge(j: u32, n: u32, width: u32) -> u32 {
    let progress = (j as f64 + 1.0) / (n as f64 + 1.0);
    (ease(progress) * width as f64).round() as u32
}
