//! Pictures in reach, at the level of detail each is seen at.
//!
//! A picture is named at three levels, made by its owner's client when it
//! was placed and kept as three files, each named by the hash of its
//! content: a thumb, a low version and the original. Which one a quad shows
//! is picked here, from how tall the quad stands on the screen in texels:
//! far draws the thumb, mid the low version, near and in view the original.
//! A level is asked for over the asset seam when first wanted, as pixels the
//! shell decoded, and dropped when it goes unseen or the budget is full.
//! Nothing comes down before its replacement is up: until the wanted level
//! lands, the quad shows the finest coarser level that has, or the card of a
//! picture not yet landed.
//!
//! A picture that moves (`Media::moves`) is a poster far and mid, and near
//! and in view it plays: its original is not fetched as pixels but opened by
//! the shell ([`Moving`]), which decodes it and writes every frame into a
//! texture the renderer holds, so the engine never sees a frame. Until the
//! first of them, and whenever it does not play, it is its poster. It is a
//! live picture, in the budget it shares with the cabinets' games
//! ([`crate::live`]): a few play at once, the tallest on the screen first;
//! one unwanted for a second is closed, and its poster stays.

use std::collections::HashMap;

use glam::{DAffine3, DVec3};
use part::{ContentId, Media, PictureLevel as Level};
use scene::{Camera, Image, PictureChange, PictureDraw, PictureId};

use crate::assets::Requests;
use crate::live::{Live, Order, Source};
use crate::sound::{Sound, SoundSource};

/// The longest side of a thumb and of a low version, texels, as the owner's
/// client makes them.
pub const THUMB_SIDE: u32 = 128;
pub const LOW_SIDE: u32 = 1024;

/// The longest side a picture is decoded at: what a screen shows of a quad
/// two metres away. The original stays whole in its file; a texture wider
/// than this costs memory no view pays back.
pub const FULL_SIDE: u32 = 2048;

/// How many bytes of pictures stay resident, with their mip chains: a
/// hundred thumbs, a dozen low versions and a few originals at once.
pub const RESIDENT_BYTES: usize = 96 << 20;

/// How many levels may be in flight at once: a gallery walked into asks for
/// the nearest first, not for everything.
const IN_FLIGHT: usize = 4;

/// Frames a level stays resident unseen before it is dropped whatever the
/// budget: ten seconds at sixty.
const UNSEEN_FRAMES: u64 = 600;

/// Frames a level that failed to land waits before it is asked for again:
/// ten seconds at sixty, so a missing file is not fetched every frame.
const RETRY_FRAMES: u64 = 600;

/// How far a video is heard when its reach says "by its size": a screen
/// two metres tall carries twenty four.
const HEARD_BY_SIZE: f64 = 12.0;

/// A picture that moves, as the shell plays it: opened when the client wants
/// it playing, closed when it stops wanting it. The shell decodes the file
/// and writes every frame into the renderer's texture under `picture`; the
/// client never sees a frame.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Moving {
    /// Play this file into `picture`. The shell answers with the frame's size
    /// ([`crate::Client::moving_opened`]), and the renderer gets a texture of
    /// it.
    Open { picture: PictureId, path: String },
    /// Stop playing it and forget it. Also for one not yet answered.
    Close(PictureId),
}

/// A step to a finer level is taken when the quad has outgrown the level it
/// shows by this much, and a step to a coarser one when the coarser level
/// would still have texels to spare: the two edges never meet, so a quad
/// standing still never thrashes.
const OUTGROWN: f64 = 1.15;
const SPARE: f64 = 0.85;

/// The longest side a level is decoded at.
fn side(level: Level) -> u32 {
    match level {
        Level::Thumb => THUMB_SIDE,
        Level::Low => LOW_SIDE,
        Level::Full => FULL_SIDE,
    }
}

/// How many texels tall a level of a picture is, as the file holds it:
/// drawn down to its side, never grown.
pub fn height_texels(media: &Media, level: Level) -> f64 {
    let longest = f64::from(media.width.max(media.height).max(1));
    let height = f64::from(media.height.max(1));
    height * (f64::from(side(level)) / longest).min(1.0)
}

const LEVELS: [Level; 3] = [Level::Thumb, Level::Low, Level::Full];

fn coarser(level: Level) -> Option<Level> {
    match level {
        Level::Thumb => None,
        Level::Low => Some(Level::Thumb),
        Level::Full => Some(Level::Low),
    }
}

/// A picture as its part places it: where the unit quad stands, its size in
/// metres in it, how it is lit, how far it is heard (0 by its size),
/// whether its back is drawn and whether the eye is held on it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Placed {
    pub world_from_quad: DAffine3,
    pub shine: f32,
    pub reach_m: f32,
    pub both_sides: bool,
    /// How loud a video sounds, 0 to 1; 0 is silenced, and not heard.
    pub volume: f32,
    /// Whether the eye is held on its part, by a holder of the controls:
    /// moving, it plays before every other.
    pub eye_on: bool,
}

/// How a view sees: what turns a quad's height in metres into texels on the
/// screen, and what is in front of the eye.
#[derive(Clone, Copy, Debug)]
pub struct Screen {
    pub camera: Camera,
    /// Width over height.
    pub aspect: f64,
    /// The view's height in pixels.
    pub height_px: f64,
    /// How far a picture that moves plays, metres: past it, a still.
    pub play_m: f64,
}

impl Screen {
    /// How tall a quad `height_m` tall at `centre` stands on the screen, in
    /// pixels, and whether any of it is in front of the eye: a quad behind
    /// the eye or off the sides is out of view, one in reach of the edge in.
    pub(crate) fn measure(&self, centre: DVec3, radius_m: f64, height_m: f64) -> (f64, bool) {
        let local = self.camera.rotation.inverse() * (centre - self.camera.position);
        let depth = -local.z;
        let tan = (f64::from(self.camera.fov_y) / 2.0).tan();
        let focal_px = self.height_px / (2.0 * tan);
        let apart = local.length().max(radius_m);
        let px = height_m / apart * focal_px;
        let in_view = depth + radius_m > 0.0
            && local.x.abs() <= (depth + radius_m) * tan * self.aspect + radius_m
            && local.y.abs() <= (depth + radius_m) * tan + radius_m;
        (px, in_view)
    }
}

struct Resident {
    id: PictureId,
    bytes: usize,
    /// The frame it was last wanted or shown in.
    seen: u64,
    /// Whether the shell is playing into it: a live picture, closed when
    /// [`Live`] says.
    playing: bool,
}

/// One picture as it is being shown: the level it last showed, so a step is
/// a step and not a flicker.
#[derive(Default)]
struct Shown {
    level: Option<Level>,
    seen: u64,
}

/// The pictures this client holds, by the content id of each level.
#[derive(Default)]
pub struct Pictures {
    resident: HashMap<ContentId, Resident>,
    /// Asked for and not yet answered, in the order asked.
    loading: Vec<ContentId>,
    /// Opened by the shell and not yet answered, by the original's id: the
    /// picture it plays into.
    opening: HashMap<ContentId, PictureId>,
    /// The path of each original wanted playing this frame, for its open.
    paths: HashMap<ContentId, String>,
    /// Levels that failed to land, by the frame they failed in.
    failed: HashMap<ContentId, u64>,
    /// What is heard this frame: the playing pictures that carry sound.
    heard: Vec<Sound>,
    /// What each picture shows, by the id of its original.
    shown: HashMap<ContentId, Shown>,
    next_id: u64,
    frame: u64,
    resident_bytes: usize,
    changes: Vec<PictureChange>,
    moving: Vec<Moving>,
}

impl Pictures {
    /// The level a quad shows this frame, and the draw of it. The level
    /// wanted is asked for when it is not resident; a moving original is
    /// wanted live.
    pub(crate) fn draw(
        &mut self,
        media: &Media,
        placed: Placed,
        screen: &Screen,
        requests: &mut Requests,
        live: &mut Live,
    ) -> PictureDraw {
        let Placed {
            world_from_quad,
            shine,
            reach_m,
            both_sides,
            volume,
            eye_on,
        } = placed;
        let transform = world_from_quad;
        let width_m = transform.matrix3.x_axis.length();
        let height_m = transform.matrix3.y_axis.length();
        let radius_m = 0.5 * libm::hypot(width_m, height_m);
        let (px, in_view) = screen.measure(transform.translation, radius_m, height_m);
        // A video is heard within its reach, seen or not: it stays open there.
        let heard_m = if reach_m > 0.0 {
            f64::from(reach_m)
        } else {
            height_m * HEARD_BY_SIZE
        };
        // Past the play distance a moving picture is a still: its poster,
        // and no sound.
        let away = (transform.translation - screen.camera.position).length();
        let moving = media.moves() && away <= screen.play_m;
        let audible = moving && media.sounds() && volume > 0.0 && away <= heard_m;

        let frame = self.frame;
        let shown = self.shown.entry(media.full).or_default();
        shown.seen = frame;
        let showing = shown.level;
        // A picture that moves plays whenever it is in view, or heard, the
        // budget allowing.
        let plays = moving && (in_view || audible);
        // Its original is resident only while the shell plays it.
        let wanted = if plays && self.resident.contains_key(&media.full) {
            Level::Full
        } else if !in_view {
            Level::Thumb
        } else if media.moves() {
            // A still of what moves, or what stands for it until it plays:
            // its posters alone, never the file.
            pick(media, showing, px).min(Level::Low)
        } else {
            pick(media, showing, px)
        };
        if plays {
            match eye_on {
                true => live.want_first(Source::Moving(media.full), px),
                false => live.want(Source::Moving(media.full), px),
            }
            self.paths
                .entry(media.full)
                .or_insert_with(|| media.name(Level::Full));
        }
        let (level, picture) = self.show(media, wanted, requests);
        if let Some(level) = level {
            self.shown
                .get_mut(&media.full)
                .expect("entered above")
                .level = Some(level);
        }
        if level == Some(Level::Full)
            && audible
            && let Some(picture) = picture
        {
            self.heard.push(Sound {
                source: SoundSource::Picture(picture),
                position: transform.translation,
                reach_m: heard_m,
                volume,
            });
        }
        PictureDraw {
            picture,
            transform,
            shine,
            both_sides,
        }
    }

    /// The picture a cabinet's skin shows this frame, `seen` as
    /// [`Screen::measure`] says its body: the thumb out of view, else the
    /// level its height on the screen wants, never past the low version, a
    /// skin's whole side. The level wanted is asked for when it is not
    /// resident; `None` while no level is.
    pub(crate) fn dress(
        &mut self,
        skin: &Media,
        (px, in_view): (f64, bool),
        requests: &mut Requests,
    ) -> Option<PictureId> {
        let frame = self.frame;
        let shown = self.shown.entry(skin.full).or_default();
        shown.seen = frame;
        let wanted = match in_view {
            true => pick(skin, shown.level, px).min(Level::Low),
            false => Level::Thumb,
        };
        let (level, picture) = self.show(skin, wanted, requests);
        if let Some(level) = level {
            self.shown.get_mut(&skin.full).expect("entered above").level = Some(level);
        }
        picture
    }

    /// The level shown for what is wanted: the wanted level when resident,
    /// else the finest coarser one that is, else the coarsest finer one.
    /// Asks for the wanted level when it is not resident and may.
    fn show(
        &mut self,
        media: &Media,
        wanted: Level,
        requests: &mut Requests,
    ) -> (Option<Level>, Option<PictureId>) {
        let frame = self.frame;
        let mut found = None;
        let mut level = Some(wanted);
        while let Some(at) = level {
            if let Some(resident) = self.resident.get_mut(&media.id(at)) {
                resident.seen = frame;
                found = Some((at, resident.id));
                break;
            }
            level = coarser(at);
        }
        // Nothing coarser landed: a finer level that did is better than a card.
        if found.is_none() {
            for at in LEVELS.into_iter().rev().filter(|&at| at > wanted) {
                if let Some(resident) = self.resident.get_mut(&media.id(at)) {
                    resident.seen = frame;
                    found = Some((at, resident.id));
                    break;
                }
            }
        }
        if found.is_none_or(|(at, _)| at != wanted) {
            self.want(media, wanted, requests);
        }
        match found {
            Some((at, id)) => (Some(at), Some(id)),
            None => (None, None),
        }
    }

    /// Asks for a level nobody has asked for yet, while there is room in
    /// flight. A level wanted and not asked for is asked for next frame.
    fn want(&mut self, media: &Media, level: Level, requests: &mut Requests) {
        let id = media.id(level);
        if self
            .failed
            .get(&id)
            .is_some_and(|&failed| self.frame.saturating_sub(failed) < RETRY_FRAMES)
        {
            return;
        }
        if self.loading.len() >= IN_FLIGHT || self.loading.contains(&id) {
            return;
        }
        self.loading.push(id);
        requests.ask_picture(media.name(level), id, side(level));
    }

    /// The answer to a request: pixels, or why there are none. A level that
    /// failed is forgotten, so asking again asks again.
    pub fn arrived(&mut self, id: ContentId, image: Result<Image, String>) -> Result<(), String> {
        self.loading.retain(|loading| *loading != id);
        let image = match image {
            Ok(image) => image,
            Err(message) => {
                self.failed.insert(id, self.frame);
                return Err(message);
            }
        };
        self.next_id += 1;
        let picture = PictureId(self.next_id);
        let (width, height) = (image.width, image.height);
        self.changes
            .push(PictureChange::Add(picture, std::sync::Arc::new(image)));
        self.keep(id, picture, width, height, false);
        Ok(())
    }

    /// The shell's answer to an [`Moving::Open`]: the size of its frames, or
    /// why it does not play. One that failed is asked for again after a
    /// while, and its poster shows meanwhile.
    pub(crate) fn opened(
        &mut self,
        picture: PictureId,
        size: Result<(u32, u32), String>,
        live: &mut Live,
    ) -> Result<(), String> {
        let Some(id) = self
            .opening
            .iter()
            .find_map(|(id, opened)| (*opened == picture).then_some(*id))
        else {
            // Closed before it answered: the shell heard the close.
            return Ok(());
        };
        self.opening.remove(&id);
        let plays = size.is_ok();
        if !live.answered(Source::Moving(id), plays) {
            return Ok(());
        }
        let (width, height) = size?;
        self.changes.push(PictureChange::Live {
            id: picture,
            width,
            height,
            sharp: false,
        });
        self.keep(id, picture, width, height, true);
        Ok(())
    }

    /// A level resident from now on, counted against the budget: four bytes
    /// a texel, and a third again for the mip chain.
    fn keep(&mut self, id: ContentId, picture: PictureId, width: u32, height: u32, playing: bool) {
        let bytes = (width as usize * height as usize * 4) * 4 / 3;
        self.resident_bytes += bytes;
        self.resident.insert(
            id,
            Resident {
                id: picture,
                bytes,
                seen: self.frame,
                playing,
            },
        );
    }

    /// Drops a resident level, and stops the shell playing into it.
    fn drop_level(&mut self, id: ContentId) {
        if let Some(resident) = self.resident.remove(&id) {
            self.resident_bytes -= resident.bytes;
            self.changes.push(PictureChange::Remove(resident.id));
            if resident.playing {
                self.moving.push(Moving::Close(resident.id));
            }
        }
    }

    /// Opens a frame: what was heard last frame is forgotten, and the draws
    /// say it again. Called once every frame before any draw.
    pub fn begin_frame(&mut self) {
        self.heard.clear();
    }

    /// Closes a frame: the moving pictures among the live pictures'
    /// `orders` are opened and closed; what went unseen too long is
    /// dropped, and the least recently seen beyond that while the budget is
    /// blown. Called once every frame after every draw, with the orders of
    /// the live pictures' frame.
    pub(crate) fn end_frame(&mut self, orders: &[Order], live: &mut Live) {
        let frame = self.frame;
        for order in orders {
            match *order {
                Order::Open(Source::Moving(id)) => {
                    let Some(path) = self.paths.get(&id) else {
                        live.closed(Source::Moving(id));
                        continue;
                    };
                    self.next_id += 1;
                    let picture = PictureId(self.next_id);
                    self.opening.insert(id, picture);
                    let path = path.clone();
                    self.moving.push(Moving::Open { picture, path });
                }
                Order::Close(Source::Moving(id)) => {
                    if let Some(picture) = self.opening.remove(&id) {
                        self.moving.push(Moving::Close(picture));
                    }
                    self.drop_level(id);
                }
                Order::Open(Source::Game(..)) | Order::Close(Source::Game(..)) => {}
            }
        }
        self.paths.clear();
        let mut unseen: Vec<(u64, ContentId)> = self
            .resident
            .iter()
            .filter(|(_, resident)| resident.seen != frame)
            .map(|(id, resident)| (resident.seen, *id))
            .collect();
        unseen.sort();
        // A playing level lives as long as its live picture does.
        for &(seen, id) in &unseen {
            if !self.resident[&id].playing && frame.saturating_sub(seen) > UNSEEN_FRAMES {
                self.drop_level(id);
            }
        }
        for (_, id) in unseen {
            if self.resident_bytes <= RESIDENT_BYTES {
                break;
            }
            if self
                .resident
                .get(&id)
                .is_some_and(|resident| resident.playing)
            {
                live.closed(Source::Moving(id));
            }
            self.drop_level(id);
        }
        self.shown
            .retain(|_, shown| frame.saturating_sub(shown.seen) <= UNSEEN_FRAMES);
        self.frame += 1;
    }

    /// Drops every picture: the world they stood in is gone.
    pub fn clear(&mut self) {
        let ids: Vec<ContentId> = self.resident.keys().copied().collect();
        for id in ids {
            self.drop_level(id);
        }
        for (_, picture) in self.opening.drain() {
            self.moving.push(Moving::Close(picture));
        }
        self.paths.clear();
        self.loading.clear();
        self.failed.clear();
        self.shown.clear();
    }

    pub fn drain_changes(&mut self) -> Vec<PictureChange> {
        core::mem::take(&mut self.changes)
    }

    /// What the shell opens and closes, in the order the client decided.
    pub fn drain_moving(&mut self) -> Vec<Moving> {
        core::mem::take(&mut self.moving)
    }

    /// What is heard this frame, from the draws on to the next frame's start.
    pub fn heard(&self) -> &[Sound] {
        &self.heard
    }
}

/// The level a still quad `px` pixels tall wants, given the one it shows:
/// the coarsest with texels enough, stepped to only past the edges.
fn pick(media: &Media, shown: Option<Level>, px: f64) -> Level {
    let enough = LEVELS
        .into_iter()
        .find(|&level| height_texels(media, level) >= px)
        .unwrap_or(Level::Full);
    let Some(current) = shown else {
        return enough;
    };
    if enough > current {
        // Finer wanted: only once the quad has clearly outgrown what it shows.
        if px > height_texels(media, current) * OUTGROWN {
            enough
        } else {
            current
        }
    } else if enough < current {
        // Coarser would do: only once it would do with room to spare.
        if px < height_texels(media, enough) * SPARE {
            enough
        } else {
            current
        }
    } else {
        current
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::live::{ONE_KIND_AT_MOST, OPEN_FRAMES, UNWANTED_FRAMES};
    use glam::{DQuat, DVec3};
    use part::ImageKind;

    /// Pictures as the client holds them, with the live pictures' budget.
    #[derive(Default)]
    struct Held {
        pictures: Pictures,
        live: Live,
    }

    impl Held {
        fn draw(
            &mut self,
            media: &Media,
            placed: Placed,
            screen: &Screen,
            requests: &mut Requests,
        ) -> PictureDraw {
            self.pictures
                .draw(media, placed, screen, requests, &mut self.live)
        }

        fn end_frame(&mut self) {
            let orders = self.live.end_frame();
            self.pictures.end_frame(&orders, &mut self.live);
        }

        fn opened(
            &mut self,
            picture: PictureId,
            size: Result<(u32, u32), String>,
        ) -> Result<(), String> {
            self.pictures.opened(picture, size, &mut self.live)
        }
    }

    impl core::ops::Deref for Held {
        type Target = Pictures;
        fn deref(&self) -> &Pictures {
            &self.pictures
        }
    }

    impl core::ops::DerefMut for Held {
        fn deref_mut(&mut self) -> &mut Pictures {
            &mut self.pictures
        }
    }

    fn id(byte: u8) -> ContentId {
        ContentId([byte; 32])
    }

    fn media() -> Media {
        Media {
            width: 3000,
            height: 2000,
            millis: 0,
            thumb: id(1),
            low: id(2),
            full: id(3),
            kind: ImageKind::Jpg,
        }
    }

    fn screen(height_px: f64) -> Screen {
        Screen {
            camera: Camera {
                position: DVec3::ZERO,
                rotation: DQuat::IDENTITY,
                fov_y: core::f32::consts::FRAC_PI_2,
                near: 0.1,
            },
            aspect: 16.0 / 9.0,
            height_px,
            play_m: 128.0,
        }
    }

    /// A quad a metre tall in the picture's aspect, `apart` metres in front
    /// of the eye.
    fn ahead(apart: f64) -> DAffine3 {
        DAffine3::from_translation(DVec3::new(0.0, 0.0, -apart))
            * DAffine3::from_scale(DVec3::new(1.5, 1.0, 1.0))
    }

    /// A quad five metres behind the eye: out of view.
    fn behind() -> DAffine3 {
        DAffine3::from_translation(DVec3::new(0.0, 0.0, 5.0))
    }

    /// A quad placed by `world_from_quad`, lit, heard `reach_m` far, one sided.
    fn placed(world_from_quad: DAffine3, reach_m: f32) -> Placed {
        Placed {
            world_from_quad,
            shine: 0.0,
            reach_m,
            both_sides: false,
            volume: 1.0,
            eye_on: false,
        }
    }

    fn pixels(width: u32, height: u32) -> Image {
        Image {
            width,
            height,
            rgba: vec![0; (width * height * 4) as usize],
        }
    }

    #[test]
    fn levels_are_as_tall_as_their_files() {
        let m = media();
        assert!((height_texels(&m, Level::Thumb) - 128.0 * 2.0 / 3.0).abs() < 1e-9);
        assert!((height_texels(&m, Level::Low) - 1024.0 * 2.0 / 3.0).abs() < 1e-9);
        assert!((height_texels(&m, Level::Full) - 2048.0 * 2.0 / 3.0).abs() < 1e-9);
        let small = Media {
            width: 64,
            height: 32,
            ..media()
        };
        assert_eq!(
            height_texels(&small, Level::Full),
            32.0,
            "a small picture is never upsized"
        );
    }

    #[test]
    fn far_wants_the_thumb_and_near_the_original() {
        let m = media();
        assert_eq!(pick(&m, None, 50.0), Level::Thumb);
        assert_eq!(pick(&m, None, 400.0), Level::Low);
        assert_eq!(pick(&m, None, 900.0), Level::Full);
        assert_eq!(pick(&m, None, 5000.0), Level::Full);
    }

    #[test]
    fn a_step_waits_past_the_edge() {
        let m = media();
        // Low is 682 texels tall. Just past it stays; well past it steps up.
        assert_eq!(pick(&m, Some(Level::Low), 700.0), Level::Low);
        assert_eq!(pick(&m, Some(Level::Low), 800.0), Level::Full);
        // Back down only when the thumb (85 texels) has room to spare.
        assert_eq!(pick(&m, Some(Level::Low), 80.0), Level::Low);
        assert_eq!(pick(&m, Some(Level::Low), 60.0), Level::Thumb);
    }

    #[test]
    fn a_quad_is_measured_on_the_screen() {
        let s = screen(1000.0);
        // A quad a metre tall at a right angle of view fills the height at
        // half a metre: a metre away it is half the screen.
        let (px, in_view) = s.measure(DVec3::new(0.0, 0.0, -1.0), 0.5, 1.0);
        assert!((px - 500.0).abs() < 1e-3, "{px}");
        assert!(in_view);
        let (_, behind) = s.measure(DVec3::new(0.0, 0.0, 2.0), 0.5, 1.0);
        assert!(!behind);
        let (_, aside) = s.measure(DVec3::new(10.0, 0.0, -1.0), 0.5, 1.0);
        assert!(!aside);
    }

    #[test]
    fn nothing_lands_before_it_is_asked_and_a_card_shows_meanwhile() {
        let mut pictures = Held::default();
        let mut requests = Requests::default();
        let m = media();
        let draw = pictures.draw(&m, placed(ahead(2.0), 0.0), &screen(1000.0), &mut requests);
        assert_eq!(draw.picture, None, "a card until a level lands");
        let asked = requests.drain();
        assert_eq!(asked.len(), 1);
        assert_eq!(
            asked[0].path,
            m.name(Level::Low),
            "two metres away a metre tall is 250 px: the low version"
        );
        assert_eq!(
            asked[0].form,
            crate::assets::Form::Picture { max_side: LOW_SIDE }
        );
    }

    #[test]
    fn the_finest_coarser_level_shows_until_the_wanted_lands() {
        let mut pictures = Held::default();
        let mut requests = Requests::default();
        let m = media();
        pictures.arrived(m.thumb, Ok(pixels(128, 85))).unwrap();
        let near = ahead(1.0);
        let draw = pictures.draw(&m, placed(near, 0.0), &screen(1000.0), &mut requests);
        let thumb = pictures.resident[&m.thumb].id;
        assert_eq!(draw.picture, Some(thumb), "the thumb stands in");
        let asked = requests.drain();
        assert_eq!(
            asked.iter().map(|r| r.path.clone()).collect::<Vec<_>>(),
            [m.name(Level::Low)]
        );
        pictures.arrived(m.low, Ok(pixels(1024, 682))).unwrap();
        let draw = pictures.draw(&m, placed(near, 0.0), &screen(1000.0), &mut requests);
        assert_eq!(draw.picture, Some(pictures.resident[&m.low].id));
        assert!(
            requests.drain().is_empty(),
            "the wanted level is resident: nothing more asked"
        );
    }

    #[test]
    fn out_of_view_wants_the_thumb_alone() {
        let mut pictures = Held::default();
        let mut requests = Requests::default();
        let m = media();
        let behind = DAffine3::from_translation(DVec3::new(0.0, 0.0, 5.0));
        pictures.draw(&m, placed(behind, 0.0), &screen(1000.0), &mut requests);
        let asked = requests.drain();
        assert_eq!(
            asked.iter().map(|r| r.path.clone()).collect::<Vec<_>>(),
            [m.name(Level::Thumb)]
        );
    }

    /// A skin climbs the ladder a picture does, as tall as its body stands,
    /// to the low version and never past it; out of view, its thumb.
    #[test]
    fn a_skin_is_seen_as_a_picture_up_to_its_low_version() {
        let mut pictures = Held::default();
        let mut requests = Requests::default();
        let skin = Media {
            width: 512,
            height: 512,
            kind: ImageKind::Png,
            ..media()
        };
        assert_eq!(pictures.dress(&skin, (5000.0, true), &mut requests), None);
        let asked: Vec<_> = requests.drain().into_iter().map(|r| r.path).collect();
        assert_eq!(
            asked,
            [skin.name(Level::Low)],
            "however near, the low version"
        );
        pictures.arrived(skin.low, Ok(pixels(512, 512))).unwrap();
        let low = pictures.resident[&skin.low].id;
        assert_eq!(
            pictures.dress(&skin, (5000.0, true), &mut requests),
            Some(low)
        );
        assert!(requests.drain().is_empty());

        let mut far = Held::default();
        far.dress(&skin, (40.0, false), &mut requests);
        let asked: Vec<_> = requests.drain().into_iter().map(|r| r.path).collect();
        assert_eq!(asked, [skin.name(Level::Thumb)], "out of view, the thumb");
    }

    #[test]
    fn unseen_levels_are_dropped_and_the_budget_holds() {
        let mut pictures = Held::default();
        pictures.arrived(id(7), Ok(pixels(4, 4))).unwrap();
        let a = pictures.resident[&id(7)].id;
        for _ in 0..=UNSEEN_FRAMES {
            pictures.end_frame();
        }
        assert!(pictures.resident.contains_key(&id(7)), "kept to the edge");
        pictures.end_frame();
        assert!(!pictures.resident.contains_key(&id(7)));
        assert!(matches!(
            pictures.drain_changes().as_slice(),
            [PictureChange::Add(x, _), PictureChange::Remove(y)] if x == y && *x == a
        ));

        // Over budget, the least recently seen unseen level goes first.
        let big = (RESIDENT_BYTES as f64 / 4.0 / 4.0 * 3.0).sqrt() as u32 + 1;
        pictures.arrived(id(8), Ok(pixels(big, big))).unwrap();
        pictures.end_frame();
        pictures.arrived(id(9), Ok(pixels(big, big))).unwrap();
        pictures.end_frame();
        assert!(!pictures.resident.contains_key(&id(8)));
        assert!(
            pictures.resident.contains_key(&id(9)),
            "what was seen this frame stays"
        );
    }

    #[test]
    fn a_level_that_failed_waits_before_it_is_asked_again() {
        let mut pictures = Held::default();
        let mut requests = Requests::default();
        let m = media();
        pictures.draw(&m, placed(ahead(2.0), 0.0), &screen(1000.0), &mut requests);
        assert_eq!(requests.drain().len(), 1);
        pictures.arrived(m.low, Err("HTTP 404".into())).unwrap_err();
        pictures.end_frame();
        pictures.draw(&m, placed(ahead(2.0), 0.0), &screen(1000.0), &mut requests);
        assert!(requests.drain().is_empty(), "not asked again at once");
        for _ in 0..RETRY_FRAMES {
            pictures.end_frame();
        }
        pictures.draw(&m, placed(ahead(2.0), 0.0), &screen(1000.0), &mut requests);
        assert_eq!(requests.drain().len(), 1, "asked again after a while");
    }

    fn moving() -> Media {
        Media {
            millis: 3000,
            kind: ImageKind::Gif,
            ..media()
        }
    }

    #[test]
    fn a_video_is_heard_within_its_reach_seen_or_not() {
        let mut pictures = Held::default();
        let mut requests = Requests::default();
        let video = Media {
            kind: ImageKind::Mp4,
            ..moving()
        };
        // Behind the eye, five metres away: within the reach a two metre
        // screen has by its size, so it opens, and is heard there.
        pictures.draw(
            &video,
            placed(behind(), 0.0),
            &screen(1000.0),
            &mut requests,
        );
        pictures.end_frame();
        let opened = pictures.drain_moving();
        let [Moving::Open { picture, .. }] = opened.as_slice() else {
            panic!("opened though unseen");
        };
        pictures.opened(*picture, Ok((320, 240))).unwrap();
        pictures.draw(
            &video,
            placed(behind(), 0.0),
            &screen(1000.0),
            &mut requests,
        );
        let [heard] = pictures.heard() else {
            panic!("one sound");
        };
        assert_eq!(heard.source, SoundSource::Picture(*picture));
        assert_eq!(heard.position, DVec3::new(0.0, 0.0, 5.0));
        assert!(
            (heard.reach_m - 12.0).abs() < 1e-9,
            "a metre tall, heard twelve"
        );
        pictures.end_frame();
        assert_eq!(
            pictures.heard().len(),
            1,
            "heard until the next frame opens"
        );
        pictures.begin_frame();
        assert!(pictures.heard().is_empty(), "heard is a frame's");
        // A reach of its own, shorter than the distance: a poster, unheard.
        let mut far = Held::default();
        far.draw(
            &video,
            placed(behind(), 3.0),
            &screen(1000.0),
            &mut requests,
        );
        far.end_frame();
        assert!(far.drain_moving().is_empty());
        // A GIF carries no sound: behind the eye it is a poster.
        let mut gif = Held::default();
        gif.draw(
            &moving(),
            placed(behind(), 0.0),
            &screen(1000.0),
            &mut requests,
        );
        gif.end_frame();
        assert!(gif.drain_moving().is_empty());
    }

    #[test]
    fn a_silenced_video_is_not_heard_and_plays_for_the_eye_alone() {
        let mut pictures = Held::default();
        let mut requests = Requests::default();
        let video = Media {
            kind: ImageKind::Mp4,
            ..moving()
        };
        let silenced = Placed {
            volume: 0.0,
            ..placed(behind(), 0.0)
        };
        // Behind the eye and silenced: nothing to hear, so nothing opens.
        pictures.draw(&video, silenced, &screen(1000.0), &mut requests);
        pictures.end_frame();
        assert!(pictures.drain_moving().is_empty());
        // In view and silenced: it plays, and is not in what is heard.
        let silenced = Placed {
            volume: 0.0,
            ..placed(ahead(0.5), 0.0)
        };
        pictures.draw(&video, silenced, &screen(2000.0), &mut requests);
        pictures.end_frame();
        let opened = pictures.drain_moving();
        let [Moving::Open { picture, .. }] = opened.as_slice() else {
            panic!("plays for the eye");
        };
        pictures.opened(*picture, Ok((320, 240))).unwrap();
        pictures.begin_frame();
        pictures.draw(&video, silenced, &screen(2000.0), &mut requests);
        assert!(pictures.heard().is_empty());
        // Half as loud: heard at half.
        let half = Placed {
            volume: 0.5,
            ..placed(ahead(0.5), 0.0)
        };
        pictures.begin_frame();
        pictures.draw(&video, half, &screen(2000.0), &mut requests);
        assert_eq!(pictures.heard()[0].volume, 0.5);
    }

    /// Four films in view and room for three: the one left out is its
    /// poster, and so is each of the others until its first frame.
    #[test]
    fn a_film_that_does_not_play_shows_its_poster() {
        let films: Vec<Media> = (0..4u8)
            .map(|n| Media {
                thumb: id(100 + n),
                low: id(110 + n),
                full: id(120 + n),
                kind: ImageKind::Mp4,
                ..moving()
            })
            .collect();
        let mut pictures = Held::default();
        let mut requests = Requests::default();
        // The first is the farthest, so the one with no place.
        let draw = |pictures: &mut Held, requests: &mut Requests| -> Vec<Option<PictureId>> {
            let shown = (films.iter().zip([2.3, 2.0, 2.0, 2.0]))
                .map(|(film, apart)| {
                    let placed = placed(ahead(apart), 0.0);
                    pictures
                        .draw(film, placed, &screen(1000.0), requests)
                        .picture
                })
                .collect();
            pictures.end_frame();
            shown
        };
        assert_eq!(draw(&mut pictures, &mut requests), [None; 4]);
        let asked: Vec<_> = requests.drain().into_iter().map(|r| r.path).collect();
        assert_eq!(
            asked,
            films.iter().map(|f| f.name(Level::Low)).collect::<Vec<_>>(),
            "the poster of each, and no film as pixels"
        );
        for film in &films {
            pictures.arrived(film.low, Ok(pixels(1024, 682))).unwrap();
        }
        let posters: Vec<_> = (films.iter())
            .map(|film| Some(pictures.resident[&film.low].id))
            .collect();
        assert_eq!(draw(&mut pictures, &mut requests), posters, "on their way");

        let opened = pictures.drain_moving();
        assert_eq!(opened.len(), 3);
        for order in opened {
            let Moving::Open { picture, .. } = order else {
                panic!("none closes");
            };
            pictures.opened(picture, Ok((320, 240))).unwrap();
        }
        let shown = draw(&mut pictures, &mut requests);
        assert_eq!(shown[0], posters[0], "with no place, still its poster");
        for (film, shown) in films.iter().zip(&shown).skip(1) {
            assert_eq!(*shown, Some(pictures.resident[&film.full].id), "it plays");
        }
        assert!(requests.drain().is_empty(), "nothing is asked for twice");
    }

    #[test]
    fn past_the_play_distance_a_moving_picture_is_a_still() {
        let mut pictures = Held::default();
        let mut requests = Requests::default();
        // In view, two hundred metres off: its poster is asked for, nothing opens.
        pictures.draw(
            &moving(),
            placed(ahead(200.0), 0.0),
            &screen(1000.0),
            &mut requests,
        );
        pictures.end_frame();
        assert!(pictures.drain_moving().is_empty());
        assert_eq!(requests.drain()[0].path, moving().name(Level::Thumb));
        // A video with a long reach, past the play distance: not heard either.
        let video = Media {
            kind: ImageKind::Mp4,
            ..moving()
        };
        let mut far = Held::default();
        far.draw(
            &video,
            placed(ahead(200.0), 1000.0),
            &screen(1000.0),
            &mut requests,
        );
        far.end_frame();
        assert!(far.drain_moving().is_empty());
        assert!(far.heard().is_empty());
    }

    #[test]
    fn a_moving_picture_plays_whenever_it_is_in_view_however_small() {
        let mut pictures = Held::default();
        let mut requests = Requests::default();
        let small = Media {
            width: 320,
            height: 240,
            ..moving()
        };
        // Far, but in view: a still this small would show its thumb.
        pictures.draw(
            &small,
            placed(ahead(40.0), 0.0),
            &screen(600.0),
            &mut requests,
        );
        pictures.end_frame();
        let asked: Vec<_> = requests.drain().into_iter().map(|r| r.path).collect();
        assert_eq!(asked, [small.name(Level::Thumb)], "its poster meanwhile");
        assert!(matches!(
            pictures.drain_moving().as_slice(),
            [Moving::Open { .. }]
        ));
    }

    #[test]
    fn a_moving_picture_plays_near_and_is_a_poster_far() {
        let mut pictures = Held::default();
        let mut requests = Requests::default();
        let m = moving();
        // Out of view: the thumb, a poster, fetched as pixels like any level.
        pictures.draw(&m, placed(behind(), 0.0), &screen(1000.0), &mut requests);
        pictures.end_frame();
        assert_eq!(requests.drain()[0].path, m.name(Level::Thumb));
        assert!(pictures.drain_moving().is_empty());
        // Near: the original is opened, not fetched, and a poster as fine as
        // it is seen stands for it meanwhile.
        pictures.draw(&m, placed(ahead(0.5), 0.0), &screen(2000.0), &mut requests);
        let asked: Vec<_> = requests.drain().into_iter().map(|r| r.path).collect();
        assert_eq!(
            asked,
            [m.name(Level::Low)],
            "the original is never asked as pixels"
        );
        assert!(
            pictures.drain_moving().is_empty(),
            "opened at the frame's end"
        );
        pictures.end_frame();
        let opened = pictures.drain_moving();
        let [Moving::Open { picture, path }] = opened.as_slice() else {
            panic!("one open");
        };
        assert_eq!(*path, m.name(Level::Full));
        let picture = *picture;
        // Open: the renderer gets a live texture of the frame's size, and
        // the quad shows it.
        pictures.opened(picture, Ok((640, 480))).unwrap();
        assert!(matches!(
            pictures.drain_changes().as_slice(),
            [PictureChange::Live { id, width: 640, height: 480, sharp: false }] if *id == picture
        ));
        let draw = pictures.draw(&m, placed(ahead(0.5), 0.0), &screen(2000.0), &mut requests);
        assert_eq!(draw.picture, Some(picture));
        pictures.end_frame();
        // Turned away, the poster up: a second unseen and it is closed. Until
        // the poster lands it stands in for it, as any finer level does.
        pictures.arrived(m.thumb, Ok(pixels(128, 85))).unwrap();
        pictures.drain_changes();
        for _ in 0..UNWANTED_FRAMES {
            pictures.draw(&m, placed(behind(), 0.0), &screen(1000.0), &mut requests);
            pictures.end_frame();
        }
        assert!(pictures.drain_moving().is_empty(), "kept to the edge");
        pictures.draw(&m, placed(behind(), 0.0), &screen(1000.0), &mut requests);
        pictures.end_frame();
        assert_eq!(pictures.drain_moving(), [Moving::Close(picture)]);
        assert!(matches!(
            pictures.drain_changes().as_slice(),
            [PictureChange::Remove(id)] if *id == picture
        ));
    }

    #[test]
    fn a_picture_that_does_not_open_is_tried_again_later() {
        let mut pictures = Held::default();
        let mut requests = Requests::default();
        let m = moving();
        pictures.draw(&m, placed(ahead(0.5), 0.0), &screen(2000.0), &mut requests);
        pictures.end_frame();
        let opened = pictures.drain_moving();
        let [Moving::Open { picture, .. }] = opened.as_slice() else {
            panic!("one open");
        };
        pictures
            .opened(*picture, Err("no decoder".into()))
            .unwrap_err();
        for _ in 0..crate::live::RETRY_FRAMES {
            pictures.draw(&m, placed(ahead(0.5), 0.0), &screen(2000.0), &mut requests);
            pictures.end_frame();
        }
        assert!(pictures.drain_moving().is_empty());
        pictures.draw(&m, placed(ahead(0.5), 0.0), &screen(2000.0), &mut requests);
        pictures.end_frame();
        assert_eq!(pictures.drain_moving().len(), 1);
    }

    #[test]
    fn an_open_never_answered_is_given_up_and_its_place_freed() {
        let mut pictures = Held::default();
        let mut requests = Requests::default();
        let m = moving();
        pictures.draw(&m, placed(ahead(0.5), 0.0), &screen(2000.0), &mut requests);
        pictures.end_frame();
        let opened = pictures.drain_moving();
        let [Moving::Open { picture, .. }] = opened.as_slice() else {
            panic!("one open");
        };
        for _ in 0..OPEN_FRAMES {
            pictures.draw(&m, placed(ahead(0.5), 0.0), &screen(2000.0), &mut requests);
            pictures.end_frame();
        }
        assert!(pictures.drain_moving().is_empty(), "waited for");
        pictures.draw(&m, placed(ahead(0.5), 0.0), &screen(2000.0), &mut requests);
        pictures.end_frame();
        assert_eq!(pictures.drain_moving(), [Moving::Close(*picture)]);
        // A late answer is nothing; the picture is asked for again after a while.
        pictures.opened(*picture, Ok((1, 1))).unwrap();
        assert!(pictures.drain_changes().is_empty());
        for _ in 1..crate::live::RETRY_FRAMES {
            pictures.draw(&m, placed(ahead(0.5), 0.0), &screen(2000.0), &mut requests);
            pictures.end_frame();
        }
        assert!(pictures.drain_moving().is_empty());
        pictures.draw(&m, placed(ahead(0.5), 0.0), &screen(2000.0), &mut requests);
        pictures.end_frame();
        assert!(matches!(
            pictures.drain_moving().as_slice(),
            [Moving::Open { .. }]
        ));
    }

    #[test]
    fn a_few_play_at_once_the_nearest_first() {
        let mut pictures = Held::default();
        let mut requests = Requests::default();
        let near = |i: u8| Media {
            thumb: id(10 + i),
            low: id(30 + i),
            full: id(50 + i),
            ..moving()
        };
        // Drawn farthest first, so the order of opening is the screen's, not the draw's.
        for i in (0..8u8).rev() {
            pictures.draw(
                &near(i),
                placed(ahead(1.0 + f64::from(i) * 0.15), 0.0),
                &screen(3000.0),
                &mut requests,
            );
        }
        pictures.end_frame();
        let opened: Vec<String> = pictures
            .drain_moving()
            .into_iter()
            .map(|moving| match moving {
                Moving::Open { path, .. } => path,
                Moving::Close(_) => panic!("nothing to close"),
            })
            .collect();
        assert_eq!(opened.len(), ONE_KIND_AT_MOST, "a place left for a game");
        assert_eq!(
            opened,
            (0..ONE_KIND_AT_MOST as u8)
                .map(|i| near(i).name(Level::Full))
                .collect::<Vec<_>>()
        );
        // Nothing more opens while they play, or wait to be answered.
        pictures.draw(
            &near(7),
            placed(ahead(0.5), 0.0),
            &screen(1000.0),
            &mut requests,
        );
        pictures.end_frame();
        assert!(pictures.drain_moving().is_empty());
        // Gone: a close for each, answered or not.
        pictures.clear();
        assert_eq!(pictures.drain_moving().len(), ONE_KIND_AT_MOST);
    }

    #[test]
    fn a_video_the_eye_is_held_on_plays_though_three_taller_hold_the_places() {
        let mut pictures = Held::default();
        let mut requests = Requests::default();
        let gif = |i: u8| Media {
            thumb: id(10 + i),
            low: id(30 + i),
            full: id(50 + i),
            ..moving()
        };
        let video = Media {
            kind: ImageKind::Mp4,
            ..gif(3)
        };
        // Three GIFs nearer than the video, so taller on the screen.
        let frame = |pictures: &mut Held, requests: &mut Requests, eye_on: bool| {
            pictures.begin_frame();
            for i in 0..3u8 {
                let near = placed(ahead(1.0 + f64::from(i) * 0.1), 0.0);
                pictures.draw(&gif(i), near, &screen(3000.0), requests);
            }
            let held = Placed {
                eye_on,
                ..placed(ahead(2.0), 0.0)
            };
            pictures.draw(&video, held, &screen(3000.0), requests);
            pictures.end_frame();
            pictures.drain_moving()
        };
        let opens = |orders: &[Moving]| -> Vec<String> {
            orders
                .iter()
                .filter_map(|order| match order {
                    Moving::Open { path, .. } => Some(path.clone()),
                    Moving::Close(_) => None,
                })
                .collect()
        };
        let first = frame(&mut pictures, &mut requests, false);
        assert_eq!(
            opens(&first),
            (0..3).map(|i| gif(i).name(Level::Full)).collect::<Vec<_>>()
        );
        assert!(
            frame(&mut pictures, &mut requests, false).is_empty(),
            "the video waits"
        );
        // The eye held on it: it plays, in the place of the shortest GIF.
        let held = frame(&mut pictures, &mut requests, true);
        assert_eq!(opens(&held), [video.name(Level::Full)]);
        let closed = |orders: &[Moving]| {
            orders
                .iter()
                .filter(|order| matches!(order, Moving::Close(_)))
                .count()
        };
        assert_eq!(closed(&held), 1);
        for _ in 0..UNWANTED_FRAMES * 2 {
            assert!(
                frame(&mut pictures, &mut requests, true).is_empty(),
                "no churn"
            );
        }
    }

    #[test]
    fn at_most_a_few_levels_fly_at_once() {
        let mut pictures = Held::default();
        let mut requests = Requests::default();
        for i in 0..10u8 {
            let m = Media {
                thumb: id(10 + i),
                low: id(30 + i),
                full: id(50 + i),
                ..media()
            };
            pictures.draw(
                &m,
                placed(ahead(100.0), 0.0),
                &screen(1000.0),
                &mut requests,
            );
        }
        assert_eq!(requests.drain().len(), IN_FLIGHT);
    }
}
