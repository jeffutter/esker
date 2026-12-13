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
//! Output is 8-bit RGB or RGBA (the colour type of the incoming frame) with fixed encoder
//! settings, so the bytes are stable.

use std::io::Cursor;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Wipe,
    Crossfade,
}

impl Kind {
    pub fn parse(name: &str) -> Option<Kind> {
        match name {
            "wipe" => Some(Kind::Wipe),
            "crossfade" => Some(Kind::Crossfade),
            _ => None,
        }
    }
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
                *o = ((x as u32 * (256 - w) + y as u32 * w + 128) >> 8) as u8;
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
