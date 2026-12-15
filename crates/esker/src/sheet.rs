//! Sheet: tile labelled frames into one PNG.
//!
//! Callers see `compose`, `Tile` and `SheetError`. The tile size, the grid and the way the image
//! is put together are hidden here: the frames and an `index.html` that places them go into a
//! temporary directory, and the browser already used for the frames takes its picture.

use crate::stage::{Stage, StageError};
use belay_core::{Categorize, Category};
use std::fmt::Write as _;
use std::path::Path;

const TILE_WIDTH: u32 = 320;
const CAPTION_HEIGHT: u32 = 24;
const GAP: u32 = 8;
const COLUMNS: u32 = 4;
/// The largest side of a Chrome screenshot (assumed capture limit).
const MAX_SIDE: u32 = 16384;

/// One frame and what it shows.
pub struct Tile<'a> {
    pub scene: &'a str,
    pub at_ms: u64,
    pub png: &'a [u8],
}

#[derive(Debug, thiserror::Error)]
pub enum SheetError {
    #[error(transparent)]
    Stage(#[from] StageError),
    #[error("cannot write the sheet's working files")]
    Io(#[from] std::io::Error),
    #[error(
        "{0} frames do not fit in one {MAX_SIDE}x{MAX_SIDE} sheet: name fewer shots as SCENE@TIME"
    )]
    TooLarge(usize),
}

impl Categorize for SheetError {
    fn category(&self) -> Category {
        match self {
            SheetError::Stage(e) => e.category(),
            SheetError::Io(_) => Category::Storage,
            SheetError::TooLarge(_) => Category::Usage,
        }
    }
}

/// Where everything goes: the sheet's size and the top left corner of each tile.
struct Grid {
    size: (u32, u32),
    tile: (u32, u32),
    at: Vec<(u32, u32)>,
}

/// `runs` is the number of tiles of each scene, in order; every run starts a new row. A sheet
/// that would be too tall gets more columns. `None` when it cannot fit at all.
fn grid(runs: &[usize], (width, height): (u32, u32)) -> Option<Grid> {
    let tile_height = (u64::from(TILE_WIDTH) * u64::from(height) / u64::from(width)).max(1);
    let tile_height = u32::try_from(tile_height).ok()?;
    let cell = (
        TILE_WIDTH + GAP,
        tile_height.checked_add(CAPTION_HEIGHT + GAP)?,
    );
    for columns in COLUMNS.. {
        let sheet_width = GAP + columns * cell.0;
        if sheet_width > MAX_SIDE {
            break;
        }
        let rows: usize = runs.iter().map(|n| n.div_ceil(columns as usize)).sum();
        let sheet_height = u64::from(GAP) + rows as u64 * u64::from(cell.1);
        if sheet_height > u64::from(MAX_SIDE) {
            continue;
        }
        let mut at = Vec::new();
        let mut row = 0;
        for &n in runs {
            for i in 0..n as u32 {
                at.push((
                    GAP + (i % columns) * cell.0,
                    GAP + (row + i / columns) * cell.1,
                ));
            }
            row += (n as u32).div_ceil(columns);
        }
        return Some(Grid {
            size: (sheet_width, sheet_height as u32),
            tile: (TILE_WIDTH, tile_height),
            at,
        });
    }
    None
}

/// The page: it defines `__seek` once every image is decoded, so no tile is captured blank.
fn page(tiles: &[Tile], grid: &Grid) -> String {
    let (w, h) = grid.tile;
    let mut html = format!(
        "<!doctype html><meta charset=\"utf-8\"><style>\
         html,body{{margin:0;background:#333}}\
         img,p{{position:absolute;margin:0;width:{w}px}}\
         img{{height:{h}px}}\
         p{{height:{CAPTION_HEIGHT}px;font:13px/{CAPTION_HEIGHT}px monospace;color:#fff;\
         white-space:nowrap;overflow:hidden}}</style>"
    );
    for (i, (tile, &(x, y))) in tiles.iter().zip(&grid.at).enumerate() {
        let scene = tile
            .scene
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;");
        let _ = write!(
            html,
            "<img src=\"{i}.png\" style=\"left:{x}px;top:{y}px\">\
             <p style=\"left:{x}px;top:{}px\">{scene}@{}ms</p>",
            y + h,
            tile.at_ms
        );
    }
    html.push_str(
        "<script>Promise.all([...document.images].map((i) => i.decode())).then(\
         () => { window.__seek = () => {}; },\
         (e) => { window.__sceneError = `sheet image failed to decode: ${e}`; });</script>",
    );
    html
}

/// The sheet of `tiles`, each a PNG of `frame` pixels, as PNG bytes and the sheet's size. Tiles
/// of one scene that follow each other share rows; each is captioned `scene@<ms>ms`.
pub async fn compose(
    tiles: &[Tile<'_>],
    frame: (u32, u32),
    browser: &Path,
) -> Result<(Vec<u8>, (u32, u32)), SheetError> {
    let runs: Vec<usize> = tiles
        .chunk_by(|a, b| a.scene == b.scene)
        .map(<[_]>::len)
        .collect();
    let grid = grid(&runs, frame).ok_or(SheetError::TooLarge(tiles.len()))?;
    let dir = tempfile::tempdir()?;
    for (i, tile) in tiles.iter().enumerate() {
        std::fs::write(dir.path().join(format!("{i}.png")), tile.png)?;
    }
    std::fs::write(dir.path().join("index.html"), page(tiles, &grid))?;
    let stage = Stage::launch(browser, dir.path(), grid.size).await?;
    let png = stage.frame_at(0.0).await;
    let _ = stage.close().await;
    Ok((png?, grid.size))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_scene_starts_a_new_row_and_full_rows_wrap() {
        let g = grid(&[5, 2], (1280, 720)).unwrap();
        // 320x180 tiles: cells are 328 wide and 212 high.
        assert_eq!(g.tile, (320, 180));
        assert_eq!(g.size, (8 + 4 * 328, 8 + 3 * 212));
        assert_eq!(
            g.at,
            [
                (8, 8),
                (336, 8),
                (664, 8),
                (992, 8),
                (8, 220),
                (8, 432),
                (336, 432),
            ]
        );
    }

    #[test]
    fn a_sheet_past_the_height_limit_gets_more_columns() {
        // 77 rows of 212 fit in 16384, 78 do not.
        let fits = grid(&[77 * 4], (1280, 720)).unwrap();
        assert_eq!(fits.size.0, 8 + 4 * 328);
        let wider = grid(&[77 * 4 + 1], (1280, 720)).unwrap();
        assert_eq!(wider.size.0, 8 + 5 * 328);
        assert!(wider.size.1 <= MAX_SIDE);
        assert_eq!(wider.at.len(), 77 * 4 + 1);
    }

    #[test]
    fn what_cannot_fit_in_the_limit_is_refused() {
        // Every scene needs its own row, however many columns there are.
        assert!(grid(&[1; 78], (1280, 720)).is_none());
        assert!(grid(&[10_000], (1280, 720)).is_none());
    }
}
