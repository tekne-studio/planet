//! Pictures of a picture seen close, with a fixed clock and seed. `bun run
//! shot --close out/close` builds the gallery's room round the body
//! ([`crate::gallery`]) and hangs on its front wall three pictures painted
//! with a grid, a circle and their diagonals, so a cut or a stretch shows:
//! one square, one wide, one tall. Each is viewed whole, near about its
//! middle, and as near as it comes slid to its top left corner, as an
//! agent asks; the square one is also clicked near and back whole, neared
//! by the wheel about a point and slid by a drag, as a shell hands them.
//! Beside the room, the lone wall is hung as a gallery, two rows of three
//! of mixed shapes: one is viewed whole with its neighbours in view and
//! neared; a click on a neighbour brings it back whole, and, whole, goes
//! to the neighbour; and from near, a step goes to the next one whole.
//! Every frame is drawn in the desktop's shape and in an upright phone's,
//! its clear part over where the pad stands, and between the two the view
//! turns with a detail held. `close.html` lays them out, the clear part
//! outlined and the pointer ringed, each frame with how near and where the
//! view says it holds the picture.

use std::fmt::Write as _;
use std::path::Path;

use client::{Client, Event, Input, PartId};
use glam::DVec3;
use render::{Headless, write_png};
use topology::BLOCK_M;

use crate::gallery::{FEET_M, LONE, Room, quad_of, ticked};

/// A picture hung: its name on the page, its pixels, the metres it hangs
/// across and up, and where: its middle across from the body's column and
/// its foot over the ground, metres.
struct Painted {
    name: &'static str,
    px: [u32; 2],
    size_m: [f64; 2],
    at_m: [f64; 2],
}

/// The pictures on the room's wall, the first the one the pointer handles.
const PICTURES: [Painted; 3] = [
    Painted {
        name: "square",
        px: [1024, 1024],
        size_m: [2.0, 2.0],
        at_m: [-4.0, FEET_M],
    },
    Painted {
        name: "wide",
        px: [2048, 1024],
        size_m: [3.0, 1.5],
        at_m: [0.0, FEET_M],
    },
    Painted {
        name: "tall",
        px: [1024, 2048],
        size_m: [1.25, 2.5],
        at_m: [4.0, FEET_M],
    },
];
/// The lone wall's middle across from the body's column, metres.
const LONE_M: f64 = LONE as f64 * BLOCK_M;
/// The gallery on the lone wall: two rows 1.2 m tall, 0.4 m apart and
/// each picture 0.4 m from the next, as the eye sees them from the left.
/// The top row's middle one is the one viewed.
const WALL: [Painted; 6] = [
    Painted {
        name: "top wide",
        px: [1536, 1024],
        size_m: [1.8, 1.2],
        at_m: [LONE_M - 1.4, 2.1],
    },
    Painted {
        name: "top tall",
        px: [640, 960],
        size_m: [0.8, 1.2],
        at_m: [LONE_M + 0.3, 2.1],
    },
    Painted {
        name: "top square",
        px: [1024, 1024],
        size_m: [1.2, 1.2],
        at_m: [LONE_M + 1.7, 2.1],
    },
    Painted {
        name: "bottom panorama",
        px: [2048, 1024],
        size_m: [2.4, 1.2],
        at_m: [LONE_M - 1.45, FEET_M],
    },
    Painted {
        name: "bottom square",
        px: [1024, 1024],
        size_m: [1.2, 1.2],
        at_m: [LONE_M + 0.75, FEET_M],
    },
    Painted {
        name: "bottom portrait",
        px: [768, 1024],
        size_m: [0.9, 1.2],
        at_m: [LONE_M + 2.2, FEET_M],
    },
];
/// Every picture's pixels, the room's wall first, by the index each is
/// painted with.
const SIZES: [[u32; 2]; 9] = [
    PICTURES[0].px,
    PICTURES[1].px,
    PICTURES[2].px,
    WALL[0].px,
    WALL[1].px,
    WALL[2].px,
    WALL[3].px,
    WALL[4].px,
    WALL[5].px,
];
/// A shape of the view: its name, its pixels, and the part of it left
/// clear, fractions from its top left, or `None` for the shell's margin
/// round the middle.
struct Shape {
    name: &'static str,
    size: [u32; 2],
    clear: Option<[f64; 4]>,
}

/// The desktop's, and an upright phone's, all clear but the foot where the
/// pad stands while a picture is viewed: the cross and leave, 196 of a
/// phone's 844 points high.
const SHAPES: [Shape; 2] = [
    Shape {
        name: "desktop",
        size: [1280, 800],
        clear: None,
    },
    Shape {
        name: "phone",
        size: [600, 1300],
        clear: Some([0.0, 0.0, 1.0, 0.77]),
    },
];
/// Frames at 60 a second for a move that eases to come to rest.
const REST: u32 = 45;
/// Where the square picture is clicked and wheeled, fractions of the clear
/// part from its top left; how many lines the wheel turns; how far the
/// drag goes, fractions of the view.
const POINTED: [f64; 2] = [0.62, 0.3];
const LINES: f32 = 6.0;
const DRAG: [f32; 2] = [-0.12, 0.08];
/// The detail held as the view turns: how near, and its middle.
const TURNED: (f64, [f64; 2]) = (2.5, [0.3, 0.35]);
/// How many lines the wheel nears a picture of the gallery by, about the
/// clear part's middle.
const WALL_LINES: f32 = 3.0;

/// Writes the frames and `close.html` into `dir`; `boom_m` is how far
/// behind the body its eye hangs.
pub fn run(client: &mut Client, boom_m: f64, dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let mut input = Input::default();
    let room = Room::on_flattest(client, &mut input, boom_m, &SIZES)?;
    let mut hung = Vec::new();
    for (index, picture) in PICTURES.iter().chain(&WALL).enumerate() {
        let at = (index, picture.px);
        let id = room.hang(client, &mut input, at, picture.at_m, picture.size_m);
        hung.push(id.ok_or("--close: a picture was refused")?);
    }
    let (hung, wall) = hung.split_at(PICTURES.len());
    client.command_json(r#"{"type":"items.edit","on":false}"#);

    let [wide, tall] = SHAPES[0].size;
    let mut page = Page {
        dir,
        input,
        headless: Headless::new(wide, tall)?,
        rows: Vec::new(),
        viewed: None,
        held: String::new(),
        at: None,
        names: PICTURES
            .iter()
            .chain(&WALL)
            .zip(hung.iter().chain(wall))
            .map(|(picture, id)| (*id, picture.name))
            .collect(),
    };
    page.tick(client, 2);
    let (near, [x, y]) = TURNED;
    for (n, shape) in SHAPES.iter().enumerate() {
        let stage = Stage::new(client, shape, &mut page.headless);
        if n > 0 {
            page.tick(client, 1);
            page.drawn(client, &stage, "after", "the view turned", None)?;
        }
        for (index, (picture, id)) in PICTURES.iter().zip(hung).enumerate() {
            let title = format!("{}: the {} picture", shape.name, picture.name);
            page.row(picture.name, title);
            page.viewed(client, &stage, *id, index == 0)?;
        }
        page.row("wall", format!("{}: a gallery wall", shape.name));
        page.walked(client, &stage, wall)?;
        if n + 1 < SHAPES.len() {
            let title = format!(
                "{} turned {}, a detail held",
                shape.name,
                SHAPES[n + 1].name
            );
            page.row("turn", title);
            let asked = format!(r#""part":{},"near":{near},"middle":[{x},{y}]"#, hung[0].0);
            page.ask(client, &asked);
            page.drawn(client, &stage, "before", "before the view turns", None)?;
        }
    }
    let out = dir.join("close.html");
    std::fs::write(&out, page.html()).map_err(|e| format!("{}: {e}", out.display()))?;
    log::info!("a picture seen close -> {}", out.display());
    Ok(())
}

/// The view in one shape, and the part of it left clear, fractions from
/// its top left.
struct Stage {
    shape: &'static str,
    size: [u32; 2],
    clear: [f64; 4],
}

impl Stage {
    /// Turns the view and `headless` to `shape`: one renderer the whole
    /// way, since what the world has drawn reaches a renderer once.
    fn new(client: &mut Client, shape: &Shape, headless: &mut Headless) -> Stage {
        let [wide, tall] = shape.size.map(f64::from);
        client.set_view(shape.size);
        client.set_clear(shape.clear.map(|[left, top, right, bottom]| {
            [left * wide, top * tall, right * wide, bottom * tall]
        }));
        headless.resize(shape.size[0], shape.size[1]);
        Stage {
            shape: shape.name,
            size: shape.size,
            clear: client.clear_part(),
        }
    }

    /// The point `[x, y]` of the clear part, fractions of the view.
    fn on_clear(&self, [x, y]: [f64; 2]) -> [f32; 2] {
        let [left, top, right, bottom] = self.clear;
        [left + x * (right - left), top + y * (bottom - top)].map(|n| n as f32)
    }
}

/// The frames drawn, a row at a time; the shell's input and renderer; the
/// picture the view last said it holds, how, and where it lies on the
/// view; and each picture's name on the page.
struct Page<'a> {
    dir: &'a Path,
    input: Input,
    headless: Headless,
    rows: Vec<Row>,
    viewed: Option<PartId>,
    held: String,
    at: Option<[f64; 4]>,
    names: Vec<(PartId, &'static str)>,
}

/// A row of frames: the name its files take, and its title on the page.
struct Row {
    slug: &'static str,
    title: String,
    drawn: Vec<Drawn>,
}

struct Drawn {
    file: String,
    caption: String,
    clear: [f64; 4],
    ring: Option<[f32; 2]>,
    phone: bool,
}

impl Page<'_> {
    fn row(&mut self, slug: &'static str, title: String) {
        self.rows.push(Row {
            slug,
            title,
            drawn: Vec::new(),
        });
    }

    /// Ticks the world `frames` frames, and reads what the view says.
    fn tick(&mut self, client: &mut Client, frames: u32) {
        ticked(client, &mut self.input, frames, &SIZES);
        for event in client.drain_events() {
            match event {
                Event::Plugin(event) if event["type"] == "items.viewing" => {
                    self.viewed = event["part"].as_u64().map(PartId);
                    self.at = event["at"]
                        .as_array()
                        .map(|at| [0, 1, 2, 3].map(|i| at[i].as_f64().unwrap_or(f64::NAN)));
                    self.held = match (event["near"].as_f64(), event["middle"].as_array()) {
                        (Some(near), Some(middle)) => {
                            let [x, y] = [0, 1].map(|i| middle[i].as_f64().unwrap_or(f64::NAN));
                            format!("said back: near {near:.2}, middle [{x:.2}, {y:.2}]")
                        }
                        _ => "said back: nothing viewed".to_owned(),
                    };
                }
                Event::Rejected { message } => log::warn!("--close: {message}"),
                _ => {}
            }
        }
    }

    /// Asks the view as an agent does, `fields` of `items.view`, and waits
    /// for it to come to rest.
    fn ask(&mut self, client: &mut Client, fields: &str) {
        client.command_json(&format!(r#"{{"type":"items.view",{fields}}}"#));
        self.tick(client, REST);
    }

    /// The picture `id` viewed whole, near its middle, and as near as it
    /// comes at its top left corner; `pointed`, also clicked near and back,
    /// wheeled and dragged.
    fn viewed(
        &mut self,
        client: &mut Client,
        stage: &Stage,
        id: PartId,
        pointed: bool,
    ) -> Result<(), String> {
        self.ask(client, &format!(r#""part":{}"#, id.0));
        self.drawn(client, stage, "whole", "viewed", None)?;
        if pointed {
            let at = stage.on_clear(POINTED);
            self.input.pointer = Some(at);
            self.input.click(at);
            self.tick(client, REST);
            self.drawn(client, stage, "clicked", "clicked at the ring", Some(at))?;
            self.input.click(at);
            self.tick(client, REST);
            self.drawn(client, stage, "clicked-again", "clicked again", Some(at))?;
            self.input.zoom = LINES;
            self.tick(client, 1);
            let said = format!("the wheel, {LINES} lines about the ring, at once");
            self.drawn(client, stage, "wheeled", &said, Some(at))?;
            let to = [0, 1].map(|i| at[i] + DRAG[i]);
            self.input.pointer = Some(to);
            self.input.drag = DRAG;
            self.tick(client, 1);
            let said = "dragged from where the ring was to where it is";
            self.drawn(client, stage, "dragged", said, Some(to))?;
            self.input.pointer = None;
        }
        self.ask(client, r#""near":2,"middle":[0.5,0.5]"#);
        self.drawn(client, stage, "near", "asked near 2 about its middle", None)?;
        self.ask(client, r#""near":1000,"middle":[0,0]"#);
        let said = "asked near 1000 at its top left corner";
        self.drawn(client, stage, "corner", said, None)
    }

    /// The gallery `wall`, as a person walks it: its top row's middle one
    /// viewed whole and neared by the wheel; a click on the one to its
    /// right, near and then whole; that one neared and stepped left from;
    /// and neared again and stepped down from.
    fn walked(
        &mut self,
        client: &mut Client,
        stage: &Stage,
        wall: &[PartId],
    ) -> Result<(), String> {
        let middle = stage.on_clear([0.5, 0.5]);
        self.ask(client, &format!(r#""part":{}"#, wall[1].0));
        self.drawn(
            client,
            stage,
            "whole",
            "viewed, its neighbours in view",
            None,
        )?;
        self.wheeled(client, middle);
        let said = format!("the wheel, {WALL_LINES} lines about the middle");
        self.drawn(client, stage, "near", &said, Some(middle))?;
        let (at, said) = match self.beside(client, stage, wall[2]) {
            Some(at) => (at, "near, clicked on the one beside: whole"),
            None => (
                stage.on_clear([0.97, 0.5]),
                "near, nothing beside in view, clicked at the edge: whole",
            ),
        };
        self.clicked(client, at);
        self.drawn(client, stage, "beside-near", said, Some(at))?;
        match self.beside(client, stage, wall[2]) {
            Some(at) => {
                self.clicked(client, at);
                let said = "whole, clicked on the one beside: that one";
                self.drawn(client, stage, "beside-whole", said, Some(at))?;
            }
            None => {
                self.stepped(client, "ArrowRight");
                let said = "whole, the one beside out of view, so right: that one";
                self.drawn(client, stage, "beside-whole", said, None)?;
            }
        }
        self.wheeled(client, middle);
        self.stepped(client, "ArrowLeft");
        let said = "neared by the wheel, then left: the one before, whole";
        self.drawn(client, stage, "stepped", said, None)?;
        self.wheeled(client, middle);
        self.stepped(client, "ArrowDown");
        let said = "neared by the wheel, then down: the one below, whole";
        self.drawn(client, stage, "stepped-down", said, None)
    }

    /// The wheel turned [`WALL_LINES`] lines in at `at`, come to rest.
    fn wheeled(&mut self, client: &mut Client, at: [f32; 2]) {
        self.input.pointer = Some(at);
        self.input.zoom = WALL_LINES;
        self.tick(client, REST);
        self.input.pointer = None;
    }

    /// A click at `at`, come to rest.
    fn clicked(&mut self, client: &mut Client, at: [f32; 2]) {
        self.input.pointer = Some(at);
        self.input.click(at);
        self.tick(client, REST);
        self.input.pointer = None;
    }

    /// A key of the arrows pressed and let go, come to rest.
    fn stepped(&mut self, client: &mut Client, code: &str) {
        self.input.play(code, true);
        self.tick(client, 1);
        self.input.play(code, false);
        self.tick(client, REST);
    }

    /// Where on the view a click meets `picture`, a neighbour to the right
    /// of the one viewed: the middle of what of it shows past the one
    /// viewed, across the whole view and down the clear part, or `None`
    /// where none of it does.
    fn beside(&mut self, client: &mut Client, stage: &Stage, picture: PartId) -> Option<[f32; 2]> {
        let camera = client.settled_frame().camera;
        let quad = quad_of(client, picture)?;
        let edge = quad.matrix3.x_axis / 2.0;
        let seen = |at: DVec3| on_view(&camera, stage.size, at);
        let [[x0, _], [x1, _], [_, y]] = [
            quad.translation - edge,
            quad.translation + edge,
            quad.translation,
        ]
        .map(seen);
        let [_, top, _, bottom] = stage.clear;
        let past = self.at.map_or(0.0, |[_, _, viewed_right, _]| viewed_right);
        let shows = [x0.min(x1).max(past).max(0.0), x0.max(x1).min(1.0)];
        (shows[1] - shows[0] > 0.01).then(|| {
            let y = y.clamp(top + 0.01, bottom - 0.01);
            [(shows[0] + shows[1]) / 2.0, y].map(|n| n as f32)
        })
    }

    /// Draws a frame from the body's eye into the last row, `ring` round
    /// the pointer.
    fn drawn(
        &mut self,
        client: &mut Client,
        stage: &Stage,
        name: &str,
        said: &str,
        ring: Option<[f32; 2]>,
    ) -> Result<(), String> {
        let frame = crate::shot::drawn_into(client, &mut self.headless);
        let pixels = self.headless.render(&frame);
        let measured = self
            .viewed
            .map(|id| crate::gallery::measured(client, &frame.camera, id));
        let row = self.rows.last_mut().ok_or("--close: no row begun")?;
        let file = format!("{}-{}-{name}.png", stage.shape, row.slug);
        let [wide, tall] = stage.size;
        write_png(&self.dir.join(&file), wide, tall, &pixels)?;
        let name = self
            .viewed
            .and_then(|id| self.names.iter().find(|(named, _)| *named == id))
            .map_or("nothing", |(_, name)| name);
        let caption = match measured {
            Some(measured) => format!(
                "{}: {said}; the {name} picture {}; {measured}",
                stage.shape, self.held
            ),
            None => format!("{}: {said}; {}", stage.shape, self.held),
        };
        log::info!("{file}: {caption}");
        row.drawn.push(Drawn {
            file,
            caption,
            clear: stage.clear,
            ring,
            phone: tall > wide,
        });
        Ok(())
    }

    fn html(&self) -> String {
        let mut out = String::from(
            "<!doctype html><meta charset=utf-8><title>A picture seen close</title>\
             <style>body{font:14px system-ui;background:#111;color:#ddd;margin:16px}\
             .row{display:flex;flex-wrap:wrap;gap:8px;align-items:flex-start}\
             figure{margin:0;width:32%;min-width:320px}figure.phone{width:15%;min-width:160px}\
             .at{position:relative}.at img{width:100%;display:block}\
             .clear{position:absolute;outline:1px dashed #fff8}\
             .ring{position:absolute;width:18px;height:18px;margin:-11px;border:2px solid #f0f;\
             border-radius:50%}figcaption{padding:4px 0 12px}</style>\n",
        );
        for row in &self.rows {
            let _ = writeln!(out, "<h2>{}</h2><div class=row>", row.title);
            for one in &row.drawn {
                let [left, top, right, bottom] = one.clear.map(|n| n * 100.0);
                let ring = one.ring.map_or(String::new(), |[x, y]| {
                    let [x, y] = [x, y].map(|n| n * 100.0);
                    format!("<span class=ring style=\"left:{x:.1}%;top:{y:.1}%\"></span>")
                });
                let _ = writeln!(
                    out,
                    "<figure class={}><div class=at><img src=\"{}\">\
                     <span class=clear style=\"left:{left:.1}%;top:{top:.1}%;\
                     width:{:.1}%;height:{:.1}%\"></span>{ring}</div>\
                     <figcaption>{}</figcaption></figure>",
                    if one.phone { "phone" } else { "desktop" },
                    one.file,
                    right - left,
                    bottom - top,
                    one.caption
                );
            }
            out.push_str("</div>\n");
        }
        out
    }
}

/// Where `at` lies on a view of `[wide, tall]` pixels from `camera`,
/// fractions from its top left.
fn on_view(camera: &scene::Camera, [wide, tall]: [u32; 2], at: DVec3) -> [f64; 2] {
    let seen = camera.rotation.inverse() * (at - camera.position);
    let half = (f64::from(camera.fov_y) / 2.0).tan();
    let aspect = f64::from(wide) / f64::from(tall);
    let [x, y] = [seen.x / -seen.z, seen.y / -seen.z];
    [0.5 + x / (2.0 * half * aspect), 0.5 - y / (2.0 * half)]
}
