//! Pictures of a picture seen close, with a fixed clock and seed. `bun run
//! shot --close out/close` builds the gallery's room round the body
//! ([`crate::gallery`]) and hangs on its front wall three pictures painted
//! with a grid, a circle and their diagonals, so a cut or a stretch shows:
//! one square, one wide, one tall. Each is viewed whole, near about its
//! middle, and as near as it comes slid to its top left corner, as an
//! agent asks; the square one is also clicked near and back whole, neared
//! by the wheel about a point and slid by a drag, as a shell hands them.
//! Every frame is drawn in the desktop's shape and in an upright phone's,
//! its clear part over where the pad stands, and between the two the view
//! turns with a detail held. `close.html` lays them out, the clear part
//! outlined and the pointer ringed, each frame with how near and where the
//! view says it holds the picture.

use std::fmt::Write as _;
use std::path::Path;

use client::{Client, Event, Input, PartId};
use render::{Headless, write_png};

use crate::gallery::{Room, ticked};

/// A picture hung: its name on the page, its pixels, the metres it hangs
/// across and up, and its middle across from the body's column, metres.
struct Painted {
    name: &'static str,
    px: [u32; 2],
    size_m: [f64; 2],
    across_m: f64,
}

/// The pictures, the first the one the pointer handles.
const PICTURES: [Painted; 3] = [
    Painted {
        name: "square",
        px: [1024, 1024],
        size_m: [2.0, 2.0],
        across_m: -4.0,
    },
    Painted {
        name: "wide",
        px: [2048, 1024],
        size_m: [3.0, 1.5],
        across_m: 0.0,
    },
    Painted {
        name: "tall",
        px: [1024, 2048],
        size_m: [1.25, 2.5],
        across_m: 4.0,
    },
];
const SIZES: [[u32; 2]; 3] = [PICTURES[0].px, PICTURES[1].px, PICTURES[2].px];
/// A shape of the view: its name, its pixels, and the part of it left
/// clear, fractions from its top left, or `None` for the shell's margin
/// round the middle.
struct Shape {
    name: &'static str,
    size: [u32; 2],
    clear: Option<[f64; 4]>,
}

/// The desktop's, and an upright phone's, all clear but the foot where the
/// pad's buttons stand.
const SHAPES: [Shape; 2] = [
    Shape {
        name: "desktop",
        size: [1280, 800],
        clear: None,
    },
    Shape {
        name: "phone",
        size: [600, 1300],
        clear: Some([0.0, 0.0, 1.0, 0.72]),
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

/// Writes the frames and `close.html` into `dir`; `boom_m` is how far
/// behind the body its eye hangs.
pub fn run(client: &mut Client, boom_m: f64, dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let mut input = Input::default();
    let room = Room::on_flattest(client, &mut input, boom_m, &SIZES)?;
    let mut hung = Vec::new();
    for (index, picture) in PICTURES.iter().enumerate() {
        let at = (index, picture.px);
        let id = room.hang(client, &mut input, at, picture.across_m, picture.size_m);
        hung.push(id.ok_or("--close: a picture was refused")?);
    }
    client.command_json(r#"{"type":"items.edit","on":false}"#);

    let [wide, tall] = SHAPES[0].size;
    let mut page = Page {
        dir,
        input,
        headless: Headless::new(wide, tall)?,
        rows: Vec::new(),
        viewed: None,
        held: String::new(),
    };
    page.tick(client, 2);
    let (near, [x, y]) = TURNED;
    for (n, shape) in SHAPES.iter().enumerate() {
        let stage = Stage::new(client, shape, &mut page.headless);
        if n > 0 {
            page.tick(client, 1);
            page.drawn(client, &stage, "after", "the view turned", None)?;
        }
        for (index, (picture, id)) in PICTURES.iter().zip(&hung).enumerate() {
            let title = format!("{}: the {} picture", shape.name, picture.name);
            page.row(picture.name, title);
            page.viewed(client, &stage, *id, index == 0)?;
        }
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

/// The frames drawn, a row at a time; the shell's input and renderer; and
/// the picture the view last said it holds, and how.
struct Page<'a> {
    dir: &'a Path,
    input: Input,
    headless: Headless,
    rows: Vec<Row>,
    viewed: Option<PartId>,
    held: String,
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
        let caption = match measured {
            Some(measured) => format!("{}: {said}; {}; {measured}", stage.shape, self.held),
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
