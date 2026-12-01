//! Pictures of a picture viewed in a room shallower than the view asks,
//! with a fixed clock and seed. `bun run shot --gallery out/gallery` stands
//! the body on the flattest ground near and builds round it a room of
//! cells 3 m deep, open to the sky, its wall before the body hung with two
//! square pictures [`SIDE_M`] on a side, painted here with a grid, a circle
//! and their diagonals, so a cut or a stretch shows; and, beside the room,
//! a lone wall with one more. Three ways are drawn: the left picture
//! viewed, the step along the wall to the right one, and the one on the
//! lone wall viewed. Each from over the wall behind, from the body's eye
//! as it is offered (or, for the step, viewed), at three frames of the
//! eye's way, and at rest. `gallery.html` lays them out, the card where
//! the prompt hangs, each frame with how far back the eye stands, how near
//! it draws and what the middle of the view meets first.

use std::fmt::Write as _;
use std::path::Path;

use client::{Client, Event, Form, IMAGE_QUAD, Input, PartId, Seat};
use glam::{DAffine3, DMat3, DQuat, DVec3};
use render::{Headless, write_png};
use topology::{BLOCK_M, SurfacePoint};
use voxel::{Gesture, Span};

use crate::animals::{Land, flattest};

/// The room, in cells from the body's column: the wall it faces `FRONT`
/// ahead, the one behind `BACK`, its sides `SIDES` across each way, all
/// `HIGH` cells tall. Inside, 3 m deep and 12.5 m wide.
const FRONT: i32 = 3;
const BACK: i32 = -4;
const SIDES: i32 = 13;
const HIGH: i32 = 12;
/// The lone wall: in line with the room's front, its middle `LONE` cells
/// across from the body's column and `LONE_HALF` each way of it.
pub(crate) const LONE: i32 = 40;
const LONE_HALF: i32 = 8;
/// The pictures: square, metres on a side, their middles across from the
/// body's column, metres, and their feet over the ground.
const SIDE_M: f64 = 5.0;
const HUNG: [f64; 2] = [-2.75, 2.75];
pub(crate) const FEET_M: f64 = 0.5;
/// When the eye's way is drawn, frames at 60 a second after the tap, and
/// when it is at rest.
const WAY: [u32; 3] = [5, 10, 15];
const REST: u32 = 45;
/// Over the wall behind: how far back from the pictures and how high over
/// their middle the eye stands, metres.
const OVER_BACK_M: f64 = 9.0;
const OVER_HIGH_M: f64 = 9.0;
/// How many pixels a picture is painted on a side, at most.
const PAINTED: u32 = 1024;
/// The pictures, as their media say: square.
const SIZES: [[u32; 2]; 3] = [[PAINTED; 2]; 3];

/// Writes the frames and `gallery.html` into `dir`; `boom_m` is how far
/// behind the body its eye hangs.
pub fn run(client: &mut Client, size: [u32; 2], boom_m: f64, dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let mut input = Input::default();
    let room = Room::on_flattest(client, &mut input, boom_m, &SIZES)?;
    let refused = || "--gallery: a picture was refused".to_owned();
    let square = |client: &mut Client, input: &mut Input, index: usize, across_m: f64| {
        room.hang(
            client,
            input,
            (index, SIZES[index]),
            [across_m, FEET_M],
            [SIDE_M; 2],
        )
        .ok_or_else(refused)
    };
    let left = square(client, &mut input, 0, HUNG[0])?;
    let right = square(client, &mut input, 1, HUNG[1])?;
    let lone = square(client, &mut input, 2, f64::from(LONE) * BLOCK_M)?;
    client.command_json(r#"{"type":"items.edit","on":false}"#);
    tick(client, &mut input, 2);

    let mut page = Page {
        headless: Headless::new(size[0], size[1])?,
        size,
        dir,
        ways: Vec::new(),
    };
    // In the room, the left picture offered and viewed.
    page.way("The room: the left picture viewed");
    let gone = || "--gallery: a picture is gone".to_owned();
    let over_room = over(client, [left, right]).ok_or_else(gone)?;
    page.frame(
        client,
        "room-outside",
        "from over the wall behind",
        Some(over_room),
        left,
    )?;
    let offered = offer(client, &mut input);
    page.offered(client, "room-offer", offered, left)?;
    client.command_json(r#"{"type":"act"}"#);
    page.eased(client, &mut input, "room", left)?;
    // Along the wall to the right one.
    page.way("The step along the wall to the right picture");
    page.frame(
        client,
        "step-outside",
        "from over the wall behind",
        Some(over_room),
        right,
    )?;
    page.frame(client, "step-viewed", "the left one viewed", None, right)?;
    client.command_json(r#"{"type":"items.view","step":1}"#);
    page.eased(client, &mut input, "step", right)?;
    // The lone wall, nothing behind the eye.
    page.way("The lone wall: nothing behind the eye");
    client.command_json(r#"{"type":"leave"}"#);
    tick(client, &mut input, REST);
    let generator = client.generator().clone();
    let grid = generator.sphere().blocks();
    let mut pose = client.here();
    pose.column = grid.column_of(room.column(0, LONE));
    client.go_to(&pose.text(grid))?;
    client.pose(0.0, 0.0, boom_m);
    tick(client, &mut input, 2);
    let over_lone = over(client, [lone, lone]).ok_or_else(gone)?;
    page.frame(
        client,
        "lone-outside",
        "from over its back",
        Some(over_lone),
        lone,
    )?;
    let offered = offer(client, &mut input);
    page.offered(client, "lone-offer", offered, lone)?;
    client.command_json(r#"{"type":"act"}"#);
    page.eased(client, &mut input, "lone", lone)?;

    let out = dir.join("gallery.html");
    std::fs::write(&out, page.html()).map_err(|e| format!("{}: {e}", out.display()))?;
    log::info!("a picture viewed in a room -> {}", out.display());
    Ok(())
}

/// Ticks the world `frames` frames at 60 a second, the pictures it asks
/// for answered.
fn tick(client: &mut Client, input: &mut Input, frames: u32) {
    ticked(client, input, frames, &SIZES);
}

/// The same for pictures of `sizes`, the `index`th of `sizes[index]`
/// pixels, painted no larger than that on its longest side.
pub(crate) fn ticked(client: &mut Client, input: &mut Input, frames: u32, sizes: &[[u32; 2]]) {
    for _ in 0..frames {
        client.update(1.0 / 60.0, input);
        serve(client, sizes);
    }
}

/// Answers what the world asks for: a picture of this scene painted, as
/// large as asked and its size allows, any other read from disk.
fn serve(client: &mut Client, sizes: &[[u32; 2]]) {
    for request in client.drain_asset_requests() {
        let index = (0..sizes.len()).find(|&index| request.path.contains(&painted_name(index)));
        match (index, &request.form) {
            (Some(index), Form::Picture { max_side }) => {
                let [width, height] = sizes[index];
                let scale = (f64::from(*max_side) / f64::from(width.max(height))).min(1.0);
                let size = [width, height].map(|n| ((f64::from(n) * scale) as u32).max(1));
                client.picture_loaded(request.id, Ok(painted(index, size)));
            }
            _ => crate::assets::answer(client, request),
        }
    }
}

/// The name of the `index`th picture painted, a world's file named as if
/// by its hash.
fn painted_name(index: usize) -> String {
    format!("{:02x}", 0xa0 + index).repeat(32)
}

/// The `index`th picture, `[width, height]` pixels: its colour lighter to
/// the top, a yellow border and circle, and a dark grid of eight a side
/// and its diagonals, so a cut or a stretch shows. The border is a colour
/// no wall of the room is, so where the picture ends shows against one.
fn painted(index: usize, [width, height]: [u32; 2]) -> scene::Image {
    let hues = [
        [214, 96, 52],
        [46, 140, 168],
        [92, 150, 64],
        [150, 84, 170],
        [200, 110, 150],
        [60, 96, 176],
    ];
    let hue = hues[index % hues.len()];
    let [w, h] = [width, height].map(f64::from);
    let thin = 3.0 / w.min(h);
    let aspect = w / h;
    let mut rgba = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height {
        for x in 0..width {
            let [fx, fy] = [(f64::from(x) + 0.5) / w, (f64::from(y) + 0.5) / h];
            // Across in heights, so the circle is round and the lines even.
            let [ax, ay] = [fx * aspect.max(1.0), fy / aspect.min(1.0)];
            let edge = (fx.min(1.0 - fx) * w).min(fy.min(1.0 - fy) * h) / w.min(h);
            let grid = |f: f64| ((f * 8.0).round() - f * 8.0).abs() < thin * 4.0;
            let [cx, cy] = [aspect.max(1.0) / 2.0, 0.5 / aspect.min(1.0)];
            let ring = (((ax - cx).powi(2) + (ay - cy).powi(2)).sqrt() - 0.4).abs() < thin;
            let diagonal = (fx - fy).abs() < thin || (fx + fy - 1.0).abs() < thin;
            let lit = 0.7 + 0.3 * (1.0 - fy);
            let [r, g, b] = if edge < 0.03 || ring {
                [250, 204, 40]
            } else if grid(ax) || grid(ay) || diagonal {
                [24, 24, 28]
            } else {
                hue.map(|c: u8| (f64::from(c) * lit) as u8)
            };
            rgba.extend_from_slice(&[r, g, b, 255]);
        }
    }
    scene::Image {
        width,
        height,
        rgba,
    }
}

/// The room round the body: its cells' axes and where its wall stands.
pub(crate) struct Room {
    seat: Seat,
    sector: topology::Sector,
    /// The body's column, and the ways ahead and across to its right, in
    /// cells of the grid.
    column: [i32; 2],
    ahead: [i32; 2],
    across: [i32; 2],
    /// The ground under the body, blocks over the datum.
    ground: f64,
}

impl Room {
    /// Stands the body on the flattest ground near, its eye `boom_m` behind
    /// it, and builds the room round it, the pictures of `sizes` answered
    /// as the world settles.
    pub(crate) fn on_flattest(
        client: &mut Client,
        input: &mut Input,
        boom_m: f64,
        sizes: &[[u32; 2]],
    ) -> Result<Room, String> {
        let generator = client.generator().clone();
        let grid = generator.sphere().blocks();
        let here = client.host("shot").body().position;
        let flat = flattest(&Land(&generator), here).point;
        let mut pose = client.here();
        pose.column = grid.column_of(grid.surface_point(flat.to_array()));
        pose.h = None;
        client.go_to(&pose.text(grid))?;
        client.pose(0.0, 0.0, boom_m);
        ticked(client, input, 2, sizes);
        Room::round(client)
    }

    /// Builds the room round the body and the lone wall beside it, open
    /// to the sky.
    fn round(client: &mut Client) -> Result<Room, String> {
        let mut host = client.host("shot");
        let feet = host.feet();
        let body = host.body();
        // Ahead is the way of the cells nearest the body's facing.
        let towards = host.feet_at(body.position + body.facing).point;
        let [du, dv] = [towards.u - feet.point.u, towards.v - feet.point.v];
        let ahead = match du.abs() > dv.abs() {
            true => [du.signum() as i32, 0],
            false => [0, dv.signum() as i32],
        };
        let room = Room {
            seat: feet.seat,
            sector: feet.point.sector,
            column: [feet.point.u, feet.point.v].map(|n| n.floor() as i32),
            ahead,
            // To the right, up being out of the ground.
            across: [ahead[1], -ahead[0]],
            ground: host.ground(feet.seat, feet.point),
        };
        let floor = room.ground.floor() as i32;
        let wall = |[a0, s0]: [i32; 2], [a1, s1]: [i32; 2]| {
            let ([x0, y0], [x1, y1]) = (room.cell(a0, s0), room.cell(a1, s1));
            Gesture::Create {
                span: Span::between([x0, y0, floor], [x1, y1, floor + HIGH]),
                paint: 0,
            }
        };
        let walls = [
            wall([FRONT, -SIDES], [FRONT, SIDES]),
            wall([BACK, -SIDES], [BACK, SIDES]),
            wall([BACK, -SIDES], [FRONT, -SIDES]),
            wall([BACK, SIDES], [FRONT, SIDES]),
            wall([FRONT, LONE - LONE_HALF], [FRONT, LONE + LONE_HALF]),
        ];
        let corners = [
            [BACK, -SIDES],
            [BACK, SIDES],
            [FRONT, -SIDES],
            [FRONT, SIDES],
            [FRONT, LONE - LONE_HALF],
            [FRONT, LONE + LONE_HALF],
        ];
        for [a, s] in corners {
            host.open(room.seat, room.column(a, s))
                .map_err(|e| format!("--gallery: {e:?}"))?;
        }
        host.apply(room.seat, &walls)
            .map_err(|e| format!("--gallery: {e:?}"))?;
        Ok(room)
    }

    /// The cell `a` ahead of the body's column and `s` across.
    fn cell(&self, a: i32, s: i32) -> [i32; 2] {
        [0, 1].map(|i| self.column[i] + a * self.ahead[i] + s * self.across[i])
    }

    /// The middle of that cell's column.
    fn column(&self, a: i32, s: i32) -> SurfacePoint {
        let [u, v] = self.cell(a, s).map(|n| f64::from(n) + 0.5);
        SurfacePoint::new(self.sector, u, v)
    }

    /// Hangs the `index`th picture painted, of `px` pixels, on the face of
    /// the front wall, `size_m` metres across and up, its middle `across_m`
    /// from the body's column and its foot `feet_m` over the ground, its
    /// back on the wall: its name, or `None` refused.
    pub(crate) fn hang(
        &self,
        client: &mut Client,
        input: &mut Input,
        (index, [width, height]): (usize, [u32; 2]),
        [across_m, feet_m]: [f64; 2],
        [wide_m, tall_m]: [f64; 2],
    ) -> Option<PartId> {
        let before = client.parts().all().count();
        let name = painted_name(index);
        let media = format!(
            r#"{{"width":{width},"height":{height},"thumb":"asset://{name}.png","low":"asset://{name}.png","full":"asset://{name}.png"}}"#
        );
        client.command_json(&format!(
            r#"{{"type":"items.take","item":"picture","media":{media},"ahead":true}}"#
        ));
        client.update(1.0 / 60.0, input);
        let deep = 0.02;
        let [a, s] = [f64::from(FRONT) - 0.5 - deep / 2.0, across_m / BLOCK_M];
        let [u, v] = [0, 1].map(|i| {
            f64::from(self.column[i])
                + 0.5
                + a * f64::from(self.ahead[i])
                + s * f64::from(self.across[i])
        });
        let h = self.ground + feet_m / BLOCK_M;
        // A picture's front is its -y, turned to face the room.
        let turn = f64::from(-self.ahead[0])
            .atan2(f64::from(self.ahead[1]))
            .to_degrees();
        let [wide, tall] = [wide_m, tall_m].map(|n| n / BLOCK_M);
        client.command_json(&format!(
            r#"{{"type":"items.set","at":[{u},{v},{h}],"rotation":[0,0,{turn}],"scale":[{wide},{deep},{tall}]}}"#
        ));
        client.update(1.0 / 60.0, input);
        let newest = client.parts().all().map(|(id, ..)| id).max()?;
        (client.parts().all().count() > before).then_some(newest)
    }
}

/// The eye over the wall behind `pictures`, looking down at them.
fn over(client: &mut Client, pictures: [PartId; 2]) -> Option<(DVec3, DQuat)> {
    let [a, b] = pictures.map(|id| quad_of(client, id));
    let (a, b) = (a?, b?);
    let middle = (a.translation + b.translation) / 2.0;
    let up = middle.normalize();
    let eye = middle + out_of(&a) * OVER_BACK_M + up * OVER_HIGH_M;
    Some((eye, looking(middle - eye, up)))
}

/// Where a picture shows, `x` across it and `y` up, its middle the
/// translation.
pub(crate) fn quad_of(client: &mut Client, id: PartId) -> Option<DAffine3> {
    Some(client.host("shot").part_transform(id)? * IMAGE_QUAD)
}

/// The way a picture faces, out of its wall.
fn out_of(quad: &DAffine3) -> DVec3 {
    quad.matrix3.x_axis.cross(quad.matrix3.y_axis).normalize()
}

/// The rotation of an eye looking along `ahead`, `up` up.
fn looking(ahead: DVec3, up: DVec3) -> DQuat {
    let back = -ahead.normalize();
    let right = up.cross(back).normalize();
    DQuat::from_mat3(&DMat3::from_cols(right, back.cross(right), back))
}

/// Waits for the prompt to offer what is before the body: its words, and
/// where on the view the card hangs, fractions from the top left. The
/// prompt is said when it changes, so every event since the last asked is
/// read, the last prompt said the one offered.
fn offer(client: &mut Client, input: &mut Input) -> Option<(String, [f32; 2])> {
    let (mut said, mut at) = (None, None);
    for turn in 0..30 {
        tick(client, input, 1);
        for event in client.drain_events() {
            match event {
                Event::Prompt { prompt } => {
                    said = prompt.map(|p| format!("{} [E] {}", p.thing, p.tap.unwrap_or("")));
                    at = None;
                }
                Event::PromptAt { x, y, .. } => at = Some([x, y]),
                Event::Rejected { message } => log::warn!("--gallery: {message}"),
                _ => {}
            }
        }
        if turn > 0 && said.is_some() && at.is_some() {
            break;
        }
    }
    said.zip(at)
}

/// The frames drawn, a way at a time, and what each shows.
struct Page<'a> {
    headless: Headless,
    size: [u32; 2],
    dir: &'a Path,
    ways: Vec<(String, Vec<Drawn>)>,
}

struct Drawn {
    file: String,
    caption: String,
    card: Option<(String, [f32; 2])>,
}

impl Page<'_> {
    fn way(&mut self, title: &str) {
        self.ways.push((title.to_owned(), Vec::new()));
    }

    /// Draws a frame named `name`: from the body's eye, or from `from`;
    /// its caption says what the middle of the view meets, measured off
    /// the plane of `picture`.
    fn frame(
        &mut self,
        client: &mut Client,
        name: &str,
        said: &str,
        from: Option<(DVec3, DQuat)>,
        picture: PartId,
    ) -> Result<(), String> {
        self.drawn(client, name, said, from, picture, None)
    }

    fn offered(
        &mut self,
        client: &mut Client,
        name: &str,
        card: Option<(String, [f32; 2])>,
        picture: PartId,
    ) -> Result<(), String> {
        let said = match &card {
            Some((words, _)) => format!("offered: \"{words}\""),
            None => "nothing offered".to_owned(),
        };
        self.drawn(client, name, &said, None, picture, card)
    }

    /// Three frames of the eye's way and one at rest, from the tap.
    fn eased(
        &mut self,
        client: &mut Client,
        input: &mut Input,
        name: &str,
        picture: PartId,
    ) -> Result<(), String> {
        let mut at = 0;
        for (n, frame) in WAY.into_iter().chain([REST]).enumerate() {
            tick(client, input, frame - at);
            at = frame;
            let ms = frame * 1000 / 60;
            let said = match frame == REST {
                true => format!("at rest, {ms} ms"),
                false => format!("on its way, {ms} ms"),
            };
            let name = match frame == REST {
                true => format!("{name}-rest"),
                false => format!("{name}-way-{}", n + 1),
            };
            self.drawn(client, &name, &said, None, picture, None)?;
        }
        Ok(())
    }

    fn drawn(
        &mut self,
        client: &mut Client,
        name: &str,
        said: &str,
        from: Option<(DVec3, DQuat)>,
        picture: PartId,
        card: Option<(String, [f32; 2])>,
    ) -> Result<(), String> {
        let mut frame = crate::shot::drawn_into(client, &mut self.headless);
        let caption = match from {
            Some((position, rotation)) => {
                frame.camera.position = position;
                frame.camera.rotation = rotation;
                said.to_owned()
            }
            None => format!("{said}; {}", measured(client, &frame.camera, picture)),
        };
        let pixels = self.headless.render(&frame);
        let file = format!("{name}.png");
        write_png(&self.dir.join(&file), self.size[0], self.size[1], &pixels)?;
        log::info!("{file}: {caption}");
        let (_, drawn) = self.ways.last_mut().ok_or("--gallery: no way begun")?;
        drawn.push(Drawn {
            file,
            caption,
            card,
        });
        Ok(())
    }

    fn html(&self) -> String {
        let mut out = String::from(
            "<!doctype html><meta charset=utf-8><title>A picture viewed</title>\
             <style>body{font:14px system-ui;background:#111;color:#ddd;margin:16px}\
             .row{display:flex;flex-wrap:wrap;gap:8px}figure{margin:0;width:32%;min-width:320px}\
             .at{position:relative}.at img{width:100%;display:block}\
             .card{position:absolute;transform:translate(-50%,-50%);background:#fff;color:#111;\
             padding:2px 6px;border-radius:4px;font-weight:600;white-space:nowrap}\
             figcaption{padding:4px 0 12px}</style>\n",
        );
        for (title, drawn) in &self.ways {
            let _ = writeln!(out, "<h2>{title}</h2><div class=row>");
            for one in drawn {
                let card = one.card.as_ref().map_or(String::new(), |(words, [x, y])| {
                    format!(
                        "<span class=card style=\"left:{:.1}%;top:{:.1}%\">{words}</span>",
                        x * 100.0,
                        y * 100.0
                    )
                });
                let _ = writeln!(
                    out,
                    "<figure><div class=at><img src=\"{}\">{card}</div><figcaption>{}</figcaption></figure>",
                    one.file, one.caption
                );
            }
            out.push_str("</div>\n");
        }
        out
    }
}

/// How far back from the picture's plane the eye stands, how near it
/// draws, and what the middle of its view meets first of what it draws.
pub(crate) fn measured(client: &mut Client, camera: &scene::Camera, picture: PartId) -> String {
    let Some(quad) = quad_of(client, picture) else {
        return "the picture is gone".into();
    };
    let out = out_of(&quad);
    let off = |at: DVec3| (at - quad.translation).dot(out);
    let toward = camera.rotation * DVec3::NEG_Z;
    let near_m = f64::from(camera.near);
    let from = camera.position + toward * near_m;
    let host = client.host("shot");
    let part = host.seen(from, toward);
    let reach_m = part.map_or(1e4, |(_, away_m)| away_m);
    let clear_m = host.clear_m(from, toward, reach_m);
    let met = match part {
        Some((id, _)) if id == picture && clear_m >= reach_m => "the picture".to_owned(),
        Some((_, away_m)) if clear_m >= away_m => {
            format!(
                "another part, {:.2} m off its plane",
                off(from + toward * away_m)
            )
        }
        _ if clear_m < reach_m => {
            let built = host.cells().hides_m(from, toward, reach_m);
            let what = match built.is_some_and(|built_m| built_m <= clear_m) {
                true => "a cell",
                false => "the ground",
            };
            format!("{what} {:.2} m off its plane", off(from + toward * clear_m))
        }
        _ => "nothing".to_owned(),
    };
    format!(
        "the eye {:.2} m off the picture's plane, drawing from {:.2} m; the middle meets {met}",
        off(camera.position),
        near_m
    )
}
