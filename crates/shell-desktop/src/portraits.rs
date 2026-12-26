//! The picture of each avatar on offer, as the page shows it to choose by:
//! `bun run shot --portraits assets/avatars` writes `<name>.webp` beside
//! each file of the default set. Whole, from its front quarter, in the
//! world's own light and on no background, so it stands on any theme. Run
//! again when the set changes.

use std::path::Path;

use client::{Client, Input};
use image::{RgbaImage, imageops};
use render::Headless;

use crate::shot::{drawn_into, orbit};

/// The side of a picture, and the clear edge round the body in it, pixels.
const SIDE: u32 = 192;
const EDGE: u32 = 8;
/// The side it is drawn at before it is fitted: a small body still has a
/// pixel and more for each of its picture's.
const DRAWN: u32 = 2048;
/// How far the eye stands, metres, and how far round to the front.
const AWAY_M: f64 = 3.4;
const ROUND_DEG: f64 = 158.0;
/// A place and an hour whose sun is on the body's face, under a clear sky.
const PLACE: &str = "4-X1S5Z5R@400,270,-10,6";
const CLOCK_S: f64 = 36_000.0;
const DAY_MIN: u32 = 1440;
/// Long enough to land and stand still, seconds.
const SETTLE_S: f64 = 2.0;
/// A pixel this near the bare sky's, of 255, is the sky.
const SKY: u8 = 2;

/// Writes a portrait into `dir` for each avatar the manifest offers.
pub fn run(client: &mut Client, dir: &Path) -> Result<(), String> {
    client.set_view([DRAWN, DRAWN]);
    client.set_day(DAY_MIN);
    client.command_json(
        r#"{"type":"set_effects","effects":{"trees":false,"shrubs":false,"flowers":false,"grass":false,"clouds":false,"bloom":0}}"#,
    );
    client.go_to(PLACE)?;
    client.pose(0.0, -0.03, AWAY_M);
    let mut headless = Headless::new(DRAWN, DRAWN)?;
    for path in client.offered().to_vec() {
        let name = path.trim_start_matches("avatars/").trim_end_matches(".vrm");
        crate::assets::wear(client, Some(name));
        while crate::assets::serve(client) {}
        let mut input = Input::default();
        for _ in 0..(SETTLE_S * 60.0) as u32 {
            client.update(1.0 / 60.0, &mut input);
        }
        client.set_clock(CLOCK_S);
        let mut frame = drawn_into(client, &mut headless);
        orbit(&mut frame, AWAY_M, ROUND_DEG);
        // The body and the sky, then the sky alone: what differs is the body.
        frame.patches.clear();
        frame.boxes.clear();
        let mut body = headless.render(&frame);
        frame.skinned.clear();
        let sky = headless.render(&frame);
        for (body, sky) in body.chunks_exact_mut(4).zip(sky.chunks_exact(4)) {
            if (0..3).all(|k| body[k].abs_diff(sky[k]) <= SKY) {
                body.fill(0);
            }
        }
        let out = dir.join(format!("{name}.webp"));
        let picture = RgbaImage::from_raw(DRAWN, DRAWN, body).ok_or("a frame of another size")?;
        fitted(&picture)
            .ok_or(format!("{path}: nobody in the picture"))?
            .save(&out)
            .map_err(|e| format!("{}: {e}", out.display()))?;
        log::info!("{path} -> {}", out.display());
    }
    Ok(())
}

/// The body in a picture, as large as [`SIDE`] holds it, in its middle.
/// None where there is none.
fn fitted(picture: &RgbaImage) -> Option<RgbaImage> {
    let (mut min, mut max) = ([u32::MAX; 2], [0; 2]);
    for (x, y, _) in picture.enumerate_pixels().filter(|(_, _, p)| p[3] > 0) {
        min = [min[0].min(x), min[1].min(y)];
        max = [max[0].max(x + 1), max[1].max(y + 1)];
    }
    if max[0] == 0 {
        return None;
    }
    let [w, h] = [max[0] - min[0], max[1] - min[1]];
    let body = imageops::crop_imm(picture, min[0], min[1], w, h).to_image();
    let share = f64::from(SIDE - 2 * EDGE) / f64::from(w.max(h));
    let [w, h] = [w, h].map(|side| ((f64::from(side) * share).round() as u32).max(1));
    let small = imageops::resize(&body, w, h, imageops::FilterType::Triangle);
    let mut out = RgbaImage::new(SIDE, SIDE);
    let [x, y] = [w, h].map(|side| i64::from((SIDE - side) / 2));
    imageops::replace(&mut out, &small, x, y);
    Some(out)
}
