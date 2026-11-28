//! Viewing a picture whole. In reach of a picture and looking at it, the
//! prompt offers "Picture [E] View"; a tap, or a click on a captured
//! pointer, lends the body's controls to the view, and the eye eases to
//! stand before the picture on its normal, square to it, as far back as
//! the whole picture fits the part of the view left clear, with a margin
//! round it. The body stays where it stood. Left and right go to the
//! picture beside it on the same wall, and the eye eases across; E on
//! "Picture [E] Leave", Escape, or a touch screen's leave button gives
//! the controls back, and the eye eases home.
//!
//! The eye is a view, and passes where a body would not: what stands
//! between it and the picture, a wall behind the body or a part, is drawn
//! as it stands. A picture that moves plays on: the eye is near it.
//!
//! An agent views by the same words: `act` on the offer, or
//! `items.view` with a picture by its name or a step along the wall;
//! `leave` to come back.

use client::{Eye, Host, IMAGE_QUAD, Look, Offer, On, Pad, PartId, Shape, Turn};
use glam::{DAffine3, DMat3, DVec3};
use serde::Serialize;

use crate::Items;
use crate::play::{self, facing};

/// The words its offers say, keys of the panel's words.
pub mod word {
    pub const PICTURE: &str = "picture";
    pub const VIEW: &str = "view";
}

/// Leaving the view, as the prompt offers it and an act names it: past
/// every cabinet's offer.
pub const OFFER_LEAVE: u64 = 1 << 32;
/// Viewing the picture looked at.
pub const OFFER_VIEW: u64 = OFFER_LEAVE + 1;

/// `items.viewing`: the picture viewed, by its name, what its builder
/// calls it, and where it lies on the view once the eye is before it,
/// fractions from its top left, `[left, top, right, bottom]`, said again
/// as the view changes shape; `null`s when none is.
pub const VIEWING: &str = "viewing";

/// What the view reads of the pad: the picture beside, either way.
const READS: Pad = Pad::from_bits(Pad::LEFT.bits() | Pad::RIGHT.bits());

/// How much of the part of the view left clear a picture viewed fills,
/// across or down, whichever binds first: the rest is its margin.
const FILLS: f64 = 0.92;

/// How far from the body a picture is looked for, metres: the prompt takes
/// those within its reach of these.
const NEAR_M: f64 = 8.0;

/// How far off the plane of the picture viewed one beside it may stand,
/// metres: a wall's pictures hang a little proud of it, or sunk.
const PLANE_M: f64 = 0.3;

/// How far the facing of a picture beside may turn from the one viewed's,
/// as the cosine of the angle: the same wall, faced the same way.
const SAME_FACING: f64 = 0.985;

/// How far along the wall the picture beside may hang, metres, at the most.
const BESIDE_M: f64 = 6.0;

/// The picture viewed, while the controls are lent to the view.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Viewing {
    pub(crate) picture: PartId,
    /// What of the pad was held last turn: a step goes on a press, once.
    held: Pad,
    /// Where the picture lies on the view once the eye is before it, as
    /// last said.
    at: [f64; 4],
}

#[derive(Serialize)]
struct Viewed {
    part: Option<u64>,
    name: Option<String>,
    at: Option<[f32; 4]>,
}

/// Where a picture hangs: its quad in the world, `x` across and `y` up,
/// facing `+z`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Hung {
    pub(crate) quad: DAffine3,
}

impl Hung {
    fn of(host: &Host<'_>, id: PartId) -> Option<Hung> {
        let (_, part) = host.parts().get(id)?;
        let Shape::Image(_) = part.shape else {
            return None;
        };
        Some(Hung {
            quad: host.part_transform(id)? * IMAGE_QUAD,
        })
    }

    /// The quad as seen from the side `from` stands on: from behind, its
    /// across runs the other way, left still left, as a picture is drawn
    /// from behind, and it faces out of that side.
    fn seen_from(&self, from: DVec3) -> DAffine3 {
        let quad = self.quad;
        match (from - quad.translation).dot(self.faces()) >= 0.0 {
            true => quad,
            false => DAffine3 {
                matrix3: DMat3::from_cols(
                    -quad.matrix3.x_axis,
                    quad.matrix3.y_axis,
                    -quad.matrix3.z_axis,
                ),
                ..quad
            },
        }
    }

    /// Which way its front faces, unit.
    fn faces(&self) -> DVec3 {
        let quad = self.quad;
        quad.matrix3
            .x_axis
            .cross(quad.matrix3.y_axis)
            .normalize_or_zero()
    }
}

impl Items {
    /// The view's turn: while a picture is viewed, the eye follows it and
    /// left or right steps along the wall; otherwise the picture looked at
    /// within reach is offered. Says the offers it makes.
    pub(crate) fn view_turn(&mut self, turn: &Turn<'_>, host: &mut Host<'_>) -> Vec<Offer> {
        if let Some(viewing) = self.viewing {
            // Taken back, by the key that leaves or a passage; or the
            // picture went.
            if !host.holds_controls() {
                self.stop_viewing(host);
            } else if Hung::of(host, viewing.picture).is_none() {
                self.leave_view(host);
            }
        }
        if self.played.is_some() {
            return Vec::new();
        }
        let Some(mut viewing) = self.viewing else {
            return looked_at(host, Some(&turn.eye))
                .map(|(_, top)| Offer {
                    id: OFFER_VIEW,
                    on: On::Point(top),
                    card: None,
                    thing: word::PICTURE,
                    tap: Some(word::VIEW),
                    hold: None,
                })
                .into_iter()
                .collect();
        };
        if let Some(pad) = turn.controls {
            let pressed = Pad::from_bits(pad.bits() & !viewing.held.bits());
            viewing.held = pad;
            self.viewing = Some(viewing);
            let step = match (pressed.has(Pad::LEFT), pressed.has(Pad::RIGHT)) {
                (true, false) => -1,
                (false, true) => 1,
                _ => 0,
            };
            if step != 0 {
                self.view_beside(step, host);
            }
        }
        // The picture may move, and the view change shape: the eye goes
        // with them, and where it lies is said again.
        if let Some(mut viewing) = self.viewing
            && let Some((look, at)) = self.framing(host, viewing.picture)
        {
            host.hold_controls(Some(look), READS);
            let moved = (0..4).any(|i| (at[i] - viewing.at[i]).abs() > 1e-4);
            if moved {
                viewing.at = at;
                self.viewing = Some(viewing);
                self.say_viewing(host);
            }
        }
        vec![Offer {
            id: OFFER_LEAVE,
            on: On::Body,
            card: None,
            thing: word::PICTURE,
            tap: Some(play::word::LEAVE),
            hold: None,
        }]
    }

    /// An act on one of its offers: the picture looked at viewed, or the
    /// view left.
    pub(crate) fn view_act(&mut self, id: u64, host: &mut Host<'_>) {
        match id {
            OFFER_LEAVE => self.leave_view(host),
            OFFER_VIEW => match looked_at(host, self.eye.as_ref()) {
                Some((picture, _)) => self.view(picture, host),
                None => host.reject("no picture is looked at".into()),
            },
            _ => {}
        }
    }

    /// Views the picture `picture` as a command names it: one within the
    /// reach a picture is looked for in.
    pub(crate) fn view_near(&mut self, picture: PartId, host: &mut Host<'_>) {
        let body = host.body().position;
        match Hung::of(host, picture) {
            Some(hung) if (hung.quad.translation - body).length() <= NEAR_M => {
                self.view(picture, host)
            }
            Some(_) => host.reject(format!("picture {} is past {NEAR_M} m", picture.0)),
            None => host.reject(format!("part {} is no picture", picture.0)),
        }
    }

    /// Views the picture `picture`: the controls lent, the eye eased before
    /// it.
    pub(crate) fn view(&mut self, picture: PartId, host: &mut Host<'_>) {
        if self.played.is_some() {
            return host.reject("a cabinet is played".into());
        }
        let Some((look, at)) = self.framing(host, picture) else {
            return host.reject(format!("part {} is no picture to view", picture.0));
        };
        if host.hold_controls(Some(look), READS) {
            let held = self.viewing.map_or(Pad::NONE, |viewing| viewing.held);
            self.viewing = Some(Viewing { picture, held, at });
            self.say_viewing(host);
        }
    }

    /// Steps the view to the picture beside the one viewed, `step` one way
    /// along the wall, right for positive as the eye sees it: none there,
    /// the view stays.
    pub(crate) fn view_beside(&mut self, step: i32, host: &mut Host<'_>) {
        let Some(viewing) = self.viewing else {
            return host.reject("no picture is viewed".into());
        };
        let Some(from) = Hung::of(host, viewing.picture) else {
            return;
        };
        let body = host.body().position;
        let others = host
            .parts()
            .all()
            .filter(|&(id, _, part)| id != viewing.picture && matches!(part.shape, Shape::Image(_)))
            .map(|(id, ..)| id)
            .collect::<Vec<_>>()
            .into_iter()
            .filter_map(|id| Some((id, Hung::of(host, id)?)));
        if let Some(next) = beside(from, body, others, step) {
            self.view(next, host);
        }
    }

    /// Gives the controls back, when the view holds them.
    pub(crate) fn leave_view(&mut self, host: &mut Host<'_>) {
        if self.viewing.is_some() {
            host.let_controls_go();
            self.stop_viewing(host);
        }
    }

    /// Forgets the picture viewed, and says so.
    fn stop_viewing(&mut self, host: &mut Host<'_>) {
        self.viewing = None;
        self.say_viewing(host);
    }

    /// Says the picture viewed, what it is called, and where it lies.
    pub(crate) fn say_viewing(&self, host: &mut Host<'_>) {
        let part = self.viewing.map(|viewing| viewing.picture);
        let name = part
            .and_then(|id| host.parts().get(id))
            .and_then(|(_, part)| part.name)
            .map(|name| name.to_string());
        host.emit(
            VIEWING,
            &Viewed {
                part: part.map(|id| id.0),
                name,
                at: self.viewing.map(|viewing| viewing.at.map(|n| n as f32)),
            },
        );
    }

    /// The look before the picture `picture`, from the side the body is
    /// on, framed in the eye last seen, and where the picture lies on the
    /// view from there.
    fn framing(&self, host: &Host<'_>, picture: PartId) -> Option<(Look, [f64; 4])> {
        let hung = Hung::of(host, picture)?;
        let eye = self.eye?;
        let quad = hung.seen_from(host.body().position);
        let look = framed(quad, &eye)?;
        let at = on_view(&quad, &look, &eye);
        let look = Look {
            shows: Some(picture),
            ..look
        };
        Some((look, at))
    }
}

/// The look from straight before a quad, `x` across and `y` up, far enough
/// back that it fills [`FILLS`] of the part of the view `eye` leaves clear,
/// across or down, whichever binds first, its middle on the clear part's.
pub(crate) fn framed(quad: DAffine3, eye: &Eye) -> Option<Look> {
    let grown = DAffine3 {
        matrix3: DMat3::from_cols(
            quad.matrix3.x_axis / FILLS,
            quad.matrix3.y_axis / FILLS,
            quad.matrix3.z_axis,
        ),
        ..quad
    };
    facing(grown, eye)
}

/// Where a quad lies on the view `eye` sees from `look`, square before it,
/// fractions from its top left: `[left, top, right, bottom]`.
fn on_view(quad: &DAffine3, look: &Look, eye: &Eye) -> [f64; 4] {
    let half_tall = libm::tan(eye.fov_y / 2.0);
    let half_wide = half_tall * eye.aspect;
    let on = |corner: DVec3| {
        let seen = look.rotation.inverse() * (quad.transform_point3(corner) - look.position);
        let away = (-seen.z).max(f64::EPSILON);
        [
            (1.0 + seen.x / away / half_wide) / 2.0,
            (1.0 - seen.y / away / half_tall) / 2.0,
        ]
    };
    let [left, top] = on(DVec3::new(-0.5, 0.5, 0.0));
    let [right, bottom] = on(DVec3::new(0.5, -0.5, 0.0));
    [left, top, right, bottom]
}

/// The picture looked at, within [`NEAR_M`] of the body, and where its
/// prompt hangs: the middle of its top. The line of sight must meet it
/// before any other part.
fn looked_at(host: &Host<'_>, eye: Option<&Eye>) -> Option<(PartId, DVec3)> {
    let (from, toward) = eye?.sight();
    let feet = host.feet();
    let (id, _) = host
        .parts()
        .near(feet.seat, feet.point, NEAR_M)
        .filter(|(_, _, part)| matches!(part.shape, Shape::Image(_)))
        .map(|(id, ..)| id)
        .collect::<Vec<_>>()
        .into_iter()
        .filter_map(|id| Some((id, met(&Hung::of(host, id)?.quad, from, toward)?)))
        .min_by(|a, b| a.1.total_cmp(&b.1))?;
    // Nothing in front of it.
    if host.pick(from, toward).map(|(first, _)| first) != Some(id) {
        return None;
    }
    let top = Hung::of(host, id)?
        .quad
        .transform_point3(DVec3::new(0.0, 0.5, 0.0));
    Some((id, top))
}

/// How far along a line from `from`, toward `toward`, unit, it meets the
/// quad, when it does, from either side.
pub(crate) fn met(quad: &DAffine3, from: DVec3, toward: DVec3) -> Option<f64> {
    let (across, up) = (quad.matrix3.x_axis, quad.matrix3.y_axis);
    let normal = across.cross(up);
    let facing = normal.dot(toward);
    if facing.abs() <= f64::EPSILON {
        return None;
    }
    let along = normal.dot(quad.translation - from) / facing;
    if along <= 0.0 {
        return None;
    }
    let on = from + toward * along - quad.translation;
    let x = on.dot(across) / across.length_squared().max(f64::EPSILON);
    let y = on.dot(up) / up.length_squared().max(f64::EPSILON);
    (x.abs() <= 0.5 && y.abs() <= 0.5).then_some(along)
}

/// The picture beside `viewed`, `step` one way along it as the eye sees
/// it from the side `from` is on, right for positive: of the pictures on
/// its plane and faced its way, within [`BESIDE_M`] that way, the nearest,
/// a step up or down counting twice a step along, so a row is kept. One
/// faced the other way, on the far side of what it hangs on, never is.
pub(crate) fn beside(
    viewed: Hung,
    from: DVec3,
    others: impl Iterator<Item = (PartId, Hung)>,
    step: i32,
) -> Option<PartId> {
    let seen = viewed.seen_from(from);
    let right = seen.matrix3.x_axis.normalize_or_zero();
    let up = seen.matrix3.y_axis.normalize_or_zero();
    let faces = viewed.faces();
    if faces == DVec3::ZERO || step == 0 {
        return None;
    }
    let way = f64::from(step.signum());
    // One hung right over or under it is not beside it.
    let least = 0.05;
    others
        .filter_map(|(id, hung)| {
            let off = hung.quad.translation - seen.translation;
            let along = off.dot(right) * way;
            let rise = off.dot(up);
            let same_wall =
                hung.faces().dot(faces) >= SAME_FACING && off.dot(faces).abs() <= PLANE_M;
            let away = libm::hypot(along, 2.0 * rise);
            (same_wall && along > least && away <= BESIDE_M).then_some((id, away))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)))
        .map(|(id, _)| id)
}

#[cfg(test)]
mod tests {
    use client::{Client, Event, Input, Key};
    use glam::DQuat;
    use serde_json::Value;

    use super::*;
    use crate::tests::{client, events, key, update};

    /// A client before a row of three pictures, three by two, the first
    /// placed in front of the body, raised, and the next two beside it,
    /// touching, the menu closed: their names, the first first.
    fn before_a_row() -> (Client, Input, Vec<PartId>) {
        let mut client = client();
        let hex = |byte: &str| byte.repeat(32);
        let media = format!(
            r#"{{"width":3000,"height":2000,"thumb":"asset://{}.webp","low":"asset://{}.webp","full":"asset://{}.jpg"}}"#,
            hex("01"),
            hex("02"),
            hex("03")
        );
        client.command_json(&format!(
            r#"{{"type":"items.take","item":"picture","media":{media},"ahead":true}}"#
        ));
        let mut input = Input::default();
        update(&mut client, &mut input);
        // Hung as high as the eye looks over the body's head.
        let at = client.parts().all().next().unwrap().2.pose.at;
        let h = at[2] + 0.8 / topology::BLOCK_M;
        client.command_json(&format!(
            r#"{{"type":"items.set","at":[{},{},{h}]}}"#,
            at[0], at[1]
        ));
        client.command_json(r#"{"type":"items.duplicate"}"#);
        client.command_json(r#"{"type":"items.duplicate"}"#);
        client.command_json(r#"{"type":"items.edit","on":false}"#);
        update(&mut client, &mut input);
        let mut row: Vec<PartId> = client.parts().all().map(|(id, ..)| id).collect();
        row.sort();
        assert_eq!(row.len(), 3);
        (client, input, row)
    }

    /// The part last said viewed, in the events drained.
    fn viewing(client: &mut Client) -> Option<Value> {
        events(client)
            .into_iter()
            .rev()
            .find(|event| event["type"] == "items.viewing")
            .map(|event| event["part"].clone())
    }

    /// What was last said, in the events drained: the part viewed, and who
    /// the controls were lent to and what they read.
    #[allow(clippy::type_complexity)]
    fn said(client: &mut Client) -> (Option<Value>, Option<(Option<String>, Vec<&'static str>)>) {
        let events = client.drain_events();
        let viewing = events.iter().rev().find_map(|event| match event {
            Event::Plugin(event) if event["type"] == "items.viewing" => Some(event["part"].clone()),
            _ => None,
        });
        let lent = events.into_iter().rev().find_map(|event| match event {
            Event::ControlsChanged {
                plugin, controls, ..
            } => Some((plugin, controls)),
            _ => None,
        });
        (viewing, lent)
    }

    /// Where the eye ends looking from, and which way.
    fn eye_of(client: &mut Client) -> (DVec3, DVec3) {
        let camera = client.settled_frame().camera;
        (camera.position, camera.rotation * DVec3::NEG_Z)
    }

    /// The picture's quad in the world, as the client draws it.
    fn quad_of(client: &mut Client, id: PartId) -> DAffine3 {
        client.host("items").part_transform(id).unwrap() * IMAGE_QUAD
    }

    /// Presses the way `way` of the pad by the console's key for it, and
    /// lets it go, a turn each.
    fn press(client: &mut Client, input: &mut Input, way: Pad) {
        key(input, way, true);
        update(client, input);
        key(input, way, false);
        update(client, input);
    }

    fn settle(client: &mut Client, input: &mut Input) {
        for _ in 0..40 {
            update(client, input);
        }
    }

    #[test]
    fn a_picture_looked_at_is_viewed_whole_stepped_along_its_row_and_left() {
        let (mut client, mut input, row) = before_a_row();
        let body = client.host("items").body().position;
        // Looked at, the prompt offers viewing it; the key that acts views.
        update(&mut client, &mut input);

        let prompt = client
            .drain_events()
            .into_iter()
            .rev()
            .find_map(|event| match event {
                Event::Prompt { prompt } => Some(prompt),
                _ => None,
            })
            .flatten()
            .expect("a prompt");
        assert_eq!(
            (prompt.thing, prompt.tap),
            (word::PICTURE, Some(word::VIEW))
        );
        client.command_json(r#"{"type":"act"}"#);
        settle(&mut client, &mut input);
        assert_eq!(
            said(&mut client),
            (
                Some(row[0].0.into()),
                Some((Some("items".into()), vec!["left", "right"]))
            ),
            "viewed, the controls lent, reading left and right alone"
        );
        // Square before it, on its normal, the body where it stood.
        let quad = quad_of(&mut client, row[0]);
        let out = quad.matrix3.x_axis.cross(quad.matrix3.y_axis).normalize();
        let (at, ahead) = eye_of(&mut client);
        assert!(ahead.dot(-out) > 0.999_999, "{ahead}");
        let off = at - quad.translation;
        assert!(
            (off - out * off.dot(out)).length() < 0.3,
            "near its normal: {off}"
        );
        assert!((client.host("items").body().position - body).length() < 1e-9);

        // Right: the next in the row, the eye eased across.
        press(&mut client, &mut input, Pad::RIGHT);
        assert_eq!(viewing(&mut client).unwrap(), row[1].0);
        let partway = eye_of(&mut client).0;
        settle(&mut client, &mut input);
        let there = eye_of(&mut client).0;
        let next = quad_of(&mut client, row[1]).translation;
        assert!((partway - at).length() > 0.0 && (partway - there).length() > 0.0);
        // A millimetre: each stands in its own frame on the sphere.
        assert!(
            ((there - at) - (next - quad.translation)).length() < 1e-3,
            "as far along as it"
        );
        press(&mut client, &mut input, Pad::RIGHT);
        press(&mut client, &mut input, Pad::RIGHT);
        assert_eq!(viewing(&mut client).unwrap(), row[2].0, "the row ends");
        press(&mut client, &mut input, Pad::LEFT);
        assert_eq!(viewing(&mut client).unwrap(), row[1].0);

        // The key that acts leaves, and the eye eases home.
        client.command_json(r#"{"type":"act"}"#);
        settle(&mut client, &mut input);
        assert_eq!(said(&mut client), (Some(Value::Null), Some((None, vec![]))));
        assert!((eye_of(&mut client).0 - at).length() > 0.5, "home");
    }

    #[test]
    fn an_agent_views_by_name_and_steps_and_escape_leaves() {
        let (mut client, mut input, row) = before_a_row();
        client.command_json(&format!(r#"{{"type":"items.view","part":{}}}"#, row[1].0));
        settle(&mut client, &mut input);
        assert_eq!(viewing(&mut client).unwrap(), row[1].0);
        client.command_json(r#"{"type":"items.view","step":-1}"#);
        update(&mut client, &mut input);
        assert_eq!(viewing(&mut client).unwrap(), row[0].0);
        input.key(Key::Leave, true);
        update(&mut client, &mut input);
        input.key(Key::Leave, false);
        update(&mut client, &mut input);
        update(&mut client, &mut input);
        assert_eq!(viewing(&mut client).unwrap(), Value::Null);
        assert!(!client.controls_lent());
        // Nothing viewed, a step is refused; so is a part that is no picture.
        client.command_json(r#"{"type":"items.view","step":1}"#);
        client.command_json(r#"{"type":"items.view","part":999}"#);
        let refused = client
            .drain_events()
            .into_iter()
            .filter(|event| matches!(event, Event::Rejected { .. }))
            .count();
        assert_eq!(refused, 2);
    }

    /// A picture `wide` by `tall` metres hung at `x` along a wall facing
    /// `-y`, its middle `z` up: across `+x` as one before it sees it, up
    /// `+z`.
    fn hung(x: f64, z: f64, wide: f64, tall: f64) -> DAffine3 {
        DAffine3 {
            matrix3: DMat3::from_cols(DVec3::X * wide, DVec3::Z * tall, DVec3::NEG_Y * 0.01),
            translation: DVec3::new(x, 0.0, z),
        }
    }

    /// Where a body stands before the wall, and behind it.
    const BEFORE: DVec3 = DVec3::new(0.0, -2.0, 1.0);
    const BEHIND: DVec3 = DVec3::new(0.0, 2.0, 1.0);

    /// An eye a radian tall on a view `aspect` wide, leaving `clear` clear.
    fn eye(aspect: f64, clear: [f64; 4]) -> Eye {
        Eye {
            position: DVec3::ZERO,
            rotation: DQuat::IDENTITY,
            fov_y: 1.0,
            aspect,
            clear,
            pointer: [0.5, 0.5],
        }
    }

    /// Where a quad's edges land on the view `eye` sees from `look`,
    /// fractions from its top left: `[left, top, right, bottom]`.
    fn seen(quad: &DAffine3, look: &Look, eye: &Eye) -> [f64; 4] {
        let half_tall = libm::tan(eye.fov_y / 2.0);
        let on_view = |point: DVec3| {
            let seen = look.rotation.inverse() * (point - look.position);
            assert!(seen.z < 0.0, "in front of the eye");
            let ndc = [
                seen.x / -seen.z / (half_tall * eye.aspect),
                seen.y / -seen.z / half_tall,
            ];
            [(ndc[0] + 1.0) / 2.0, (1.0 - ndc[1]) / 2.0]
        };
        let [left, top] = on_view(quad.transform_point3(DVec3::new(-0.5, 0.5, 0.0)));
        let [right, bottom] = on_view(quad.transform_point3(DVec3::new(0.5, -0.5, 0.0)));
        [left, top, right, bottom]
    }

    /// Whether the picture lies within the clear part, filling it across or
    /// down by [`FILLS`], its middle on the clear part's.
    fn fills(quad: DAffine3, eye: &Eye) {
        let look = framed(quad, eye).unwrap();
        let [left, top, right, bottom] = seen(&quad, &look, eye);
        let said = on_view(&quad, &look, eye);
        assert!((0..4).all(|i| (said[i] - [left, top, right, bottom][i]).abs() < 1e-9));
        let [l, t, r, b] = eye.clear;
        let (wide, tall) = ((right - left) / (r - l), (bottom - top) / (b - t));
        assert!(
            wide <= FILLS + 1e-9 && tall <= FILLS + 1e-9,
            "{wide} {tall}: past the margin"
        );
        assert!(
            (wide.max(tall) - FILLS).abs() < 1e-9,
            "{wide} {tall}: one way it fills"
        );
        assert!(((left + right) / 2.0 - (l + r) / 2.0).abs() < 1e-9);
        assert!(((top + bottom) / 2.0 - (t + b) / 2.0).abs() < 1e-9);
        // Square to it, upright.
        let ahead = look.rotation * DVec3::NEG_Z;
        assert!(ahead.dot(DVec3::Y) > 0.999_999, "{ahead}");
        assert!((look.rotation * DVec3::Y).dot(DVec3::Z) > 0.999_999);
    }

    #[test]
    fn a_picture_of_any_aspect_fits_a_wide_screen_and_an_upright_phone_with_its_margin() {
        let wide = eye(16.0 / 9.0, [0.15, 0.09, 0.85, 0.79]);
        let upright = eye(390.0 / 844.0, [0.0, 0.0, 1.0, 600.0 / 844.0]);
        let sideways = eye(844.0 / 390.0, [0.12, 0.0, 0.88, 1.0]);
        let shapes = [
            (1.0, 1.0),  // square
            (1.5, 1.0),  // a print, wide
            (0.75, 1.0), // a portrait
            (3.0, 0.6),  // a panorama
            (0.3, 1.8),  // a banner
        ];
        for (w, h) in shapes {
            for view in [&wide, &upright, &sideways] {
                fills(hung(0.0, 1.5, w, h), view);
            }
        }
    }

    #[test]
    fn a_picture_seen_from_behind_is_framed_from_behind_reading_left_to_right() {
        let quad = hung(0.0, 1.5, 1.5, 1.0);
        let hung = Hung { quad };
        let wide = eye(16.0 / 9.0, [0.15, 0.09, 0.85, 0.79]);
        let front = hung.seen_from(BEFORE);
        assert!(framed(front, &wide).unwrap().position.y < 0.0);
        let behind = hung.seen_from(BEHIND);
        let look = framed(behind, &wide).unwrap();
        assert!(look.position.y > 0.0, "the eye stands behind it");
        // Its left, as a picture is drawn from behind, is the eye's left.
        let corner = |quad: DAffine3| quad.transform_point3(DVec3::new(-0.5, 0.5, 0.0));
        assert_eq!(
            corner(behind),
            quad.transform_point3(DVec3::new(0.5, 0.5, 0.0))
        );
        let [left, _, right, _] = seen(&behind, &look, &wide);
        assert!(left < right);
    }

    #[test]
    fn a_line_meets_a_picture_inside_it_from_either_side() {
        let quad = hung(0.0, 1.5, 1.0, 1.0);
        let at = met(&quad, DVec3::new(0.2, -3.0, 1.6), DVec3::Y);
        assert!((at.unwrap() - 3.0).abs() < 1e-9);
        assert!(met(&quad, DVec3::new(0.2, 3.0, 1.6), DVec3::NEG_Y).is_some());
        assert_eq!(
            met(&quad, DVec3::new(0.7, -3.0, 1.6), DVec3::Y),
            None,
            "past its edge"
        );
        assert_eq!(
            met(&quad, DVec3::new(0.2, -3.0, 1.6), DVec3::NEG_Y),
            None,
            "turned away"
        );
        assert_eq!(
            met(&quad, DVec3::new(0.2, -3.0, 1.6), DVec3::X),
            None,
            "along it"
        );
    }

    /// A wall facing `-y`: five pictures along it, one hung lower in a
    /// row under them, one far along, one on a wall at right angles, one
    /// on a wall two metres before it, and one on its far side, faced the
    /// other way.
    fn wall() -> Vec<(PartId, Hung)> {
        let at = |id, quad| (PartId(id), Hung { quad });
        let across = DAffine3 {
            matrix3: DMat3::from_cols(DVec3::Y, DVec3::Z, DVec3::X * 0.01),
            translation: DVec3::new(2.0, -1.0, 1.5),
        };
        let before = DAffine3 {
            translation: DVec3::new(0.8, -2.0, 1.5),
            ..hung(0.0, 0.0, 1.0, 1.0)
        };
        let far_side = DAffine3 {
            matrix3: DMat3::from_cols(DVec3::NEG_X, DVec3::Z, DVec3::Y * 0.01),
            translation: DVec3::new(0.8, 0.1, 1.5),
        };
        vec![
            at(1, hung(-3.0, 1.5, 1.0, 0.8)),
            at(2, hung(-1.4, 1.6, 0.6, 1.0)),
            at(3, hung(0.0, 1.5, 1.2, 0.8)),
            at(4, hung(1.6, 1.5, 0.8, 0.8)),
            at(5, hung(1.5, 0.4, 0.8, 0.6)),
            at(6, hung(4.0, 1.5, 2.0, 0.7)),
            at(7, across),
            at(8, before),
            at(9, hung(12.0, 1.5, 1.0, 1.0)),
            at(10, far_side),
        ]
    }

    fn next(from: PartId, body: DVec3, step: i32) -> Option<PartId> {
        let wall = wall();
        let (_, hung) = wall.iter().find(|(id, _)| *id == from).unwrap();
        let others = wall.iter().copied().filter(|(id, _)| *id != from);
        beside(*hung, body, others, step)
    }

    #[test]
    fn the_picture_beside_is_the_nearest_along_the_same_wall_its_row_kept() {
        // Right from the middle: the one in its row, not the one lower
        // though as near along, nor the nearer ones on the far side of the
        // wall, on a wall before it or at right angles.
        assert_eq!(next(PartId(3), BEFORE, 1), Some(PartId(4)));
        assert_eq!(next(PartId(4), BEFORE, 1), Some(PartId(6)));
        assert_eq!(next(PartId(3), BEFORE, -1), Some(PartId(2)));
        assert_eq!(next(PartId(2), BEFORE, -1), Some(PartId(1)));
        // At the ends, nothing: the one far along is past a sane step.
        assert_eq!(next(PartId(1), BEFORE, -1), None);
        assert_eq!(next(PartId(6), BEFORE, 1), None);
        // From the lower row, the upper one beside it.
        assert_eq!(next(PartId(5), BEFORE, -1), Some(PartId(3)));
    }

    #[test]
    fn seen_from_behind_the_wall_runs_the_other_way() {
        assert_eq!(
            next(PartId(3), BEHIND, 1),
            Some(PartId(2)),
            "its right is the front's left"
        );
        assert_eq!(next(PartId(3), BEHIND, -1), Some(PartId(4)));
    }
}
