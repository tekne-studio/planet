//! Viewing a picture whole. The prompt offers "Picture [E] View" for a
//! picture two ways: within reach of the body, measured to its nearest
//! point, as a cabinet is, without aiming at it; and under the eye's
//! pointer, captured or free, at any distance it is drawn at, with nothing
//! built nor the ground before it. The one pointed at comes first; of
//! several near, the one most before the eye. The card hangs on the
//! picture, in the middle of the part of it in view.
//!
//! A tap, a click on the picture or its card, or a finger's tap on either,
//! lends the body's controls to the view, and the eye eases to stand
//! before the picture on its normal, square to it, as far back as the
//! whole picture fits the part of the view left clear, with a margin round
//! it. The body stays where it stood.
//!
//! The picture's wall is one set ([`Wall`]): left and right step it in
//! reading order, up and down go to the nearest picture above or below,
//! each whole, the controls reading only the ways it steps, read again as
//! its pictures change. A click on another picture in view goes to it
//! while the one viewed is whole; E on "Picture [E] Leave", Escape, or a
//! touch screen's leave button gives the controls back, and the eye eases
//! home. So does the items menu opened; a body in a passage views nothing.
//!
//! A picture viewed is seen close ([`Detail`]): the eye stands nearer it,
//! square to it still, and slides along its plane. The wheel and two
//! fingers near it about the pointer, and a drag slides it, at once, so
//! what is under the pointer stays there. A click on the picture nears it
//! about the point clicked; near, a click anywhere brings it back whole,
//! on a picture beside it too, and, whole, a click off any leaves. Each of
//! these eases, as the eye does to the view. The picture never leaves the
//! clear part, and comes no nearer than where a texel of it covers two
//! pixels ([`Whole`]). The view reads the pointer while it holds the
//! controls, so a touch screen leaves the fingers on the clear part to it.
//!
//! The eye is a view, and passes where a body would not: it draws from
//! just past what stands between it and the picture ([`cleared`]), so a
//! room's far wall it backs through, or a part before the picture, never
//! covers it, and a click goes past them to a picture beside. With
//! nothing between, it draws as a body's eye. What is drawn is measured
//! from the eye. A picture that moves plays before every other, heard at
//! the eye.
//!
//! An agent views by the same words: `act` on the offer, or `items.view`
//! with a picture by its part, at any distance, how near and where, or a
//! step along its wall or up it; `leave` to come back.

use std::cmp::Ordering;

use client::{
    EASE_S, EYE_NEAR_M, Eye, Face, Host, IMAGE_QUAD, Icon, Look, OFFER_REACH_M, Offer, On, Pad,
    PartId, PictureLevel, Shape, Turn,
};
use glam::{DAffine3, DMat3, DVec3};
use serde::Serialize;

use crate::Items;
use crate::play::{self, facing};

/// The words its offers say, keys of the panel's words.
pub mod word {
    pub const PICTURE: &str = "picture";
    pub const VIDEO: &str = "video";
    pub const VIEW: &str = "view";
    /// Under the card of a picture viewed whole: the wheel or a click
    /// brings it closer.
    pub const CLOSER: &str = "view.closer";
    /// Under it seen close: a drag slides it, a click brings it whole.
    pub const WHOLE: &str = "view.whole";
}

/// What a picture is called on its card, and the icon of the badge it is
/// offered by: a video by its own.
fn named(host: &Host<'_>, id: PartId) -> (&'static str, Icon) {
    match host
        .parts()
        .get(id)
        .map(|(_, part)| crate::item_of(part.shape))
    {
        Some(crate::Item::Video) => (word::VIDEO, Icon::Play),
        _ => (word::PICTURE, Icon::Eye),
    }
}

/// Leaving the view, as the prompt offers it and an act names it: past
/// every cabinet's offer.
pub const OFFER_LEAVE: u64 = 1 << 32;
/// Viewing the picture offered.
pub const OFFER_VIEW: u64 = OFFER_LEAVE + 1;

/// `items.viewing`: the picture viewed, by its name, what its builder
/// calls it, and where it lies on the view once the eye is before it,
/// fractions from its top left, `[left, top, right, bottom]`; how near it
/// is seen, `near` times as large as whole, and the point of it on the
/// clear part's middle, `middle`, fractions of it from its top left as the
/// eye sees it ([`Detail`]). Said again as the view changes shape and as
/// it is seen nearer or slid; `null`s when none is.
pub const VIEWING: &str = "viewing";

/// How much of the part of the view left clear a picture viewed fills,
/// across or down, whichever binds first: the rest is its margin.
const FILLS: f64 = 0.92;

/// How far off the plane of a picture one beside it on its wall may stand,
/// metres: a wall's pictures hang a little proud of it, or sunk.
const PLANE_M: f64 = 0.3;

/// How far before a picture viewed what stands there is always drawn,
/// metres: a picture beside it hangs as far as [`PLANE_M`] before its
/// plane, and what is built round it, a frame or a ledge, a cell before
/// that. The eye draws from no nearer the picture ([`cleared`]).
const KEPT_M: f64 = PLANE_M + topology::BLOCK_M;

/// How many lines a way, across and up, are run from a look to a picture
/// to find what stands between: one a cell apart, for a picture up to 8 m.
const LINES: usize = 17;

/// How many things one line is stepped past before all that stands
/// before the picture is taken as between, and how far past each the eye
/// draws from, metres.
const MET: usize = 8;
const PAST_M: f64 = 0.01;

/// How far the facing of a picture beside may turn from its neighbour's,
/// as the cosine of the angle: the same wall, faced the same way.
const SAME_FACING: f64 = 0.985;

/// How many pixels of the view a texel of a picture covers, as near as it
/// is seen: nearer shows no more of it.
const TEXEL_PX: f64 = 2.0;

/// How near a click brings a picture seen whole at least: twice as large.
const CLICK_NEAR: f64 = 2.0;

/// The picture viewed, while the controls are lent to the view.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Viewing {
    pub(crate) picture: PartId,
    /// What of the pad was held last turn: a step goes on a press, once.
    held: Pad,
    /// Where the picture lies on the view once the eye is before it, as
    /// last said.
    at: [f64; 4],
    /// The side of it the eye stands on, and so of its wall: kept by a
    /// step, so the wall reads one way along it.
    side: Side,
    /// The ways its wall steps: none for a picture alone, left and right
    /// for a row, up and down too for more than one.
    reads: Pad,
    /// The count of the parts' changes its wall was read at
    /// ([`client::Parts::changed`]): read again once it moves.
    walled: u64,
    /// How close it is asked to be seen, within the bounds.
    detail: Detail,
    /// What was shown as the detail was last asked, and the clock then:
    /// what is shown eases from it, none once it is there.
    ease: Option<(Detail, f64)>,
    /// The clock at the last turn, seconds.
    now_s: f64,
}

impl Viewing {
    /// The detail shown now: eased from what was shown toward the one
    /// asked.
    fn shown(&self) -> Detail {
        match self.ease {
            Some((from, since_s)) => {
                from.toward(self.detail, smooth((self.now_s - since_s) / EASE_S))
            }
            None => self.detail,
        }
    }

    /// Shows `detail` at once: the pointer holds the picture.
    fn go(&mut self, detail: Detail) {
        self.detail = detail;
        self.ease = None;
    }

    /// Eases to `detail` from what is shown.
    fn ease_to(&mut self, detail: Detail) {
        self.ease = Some((self.shown(), self.now_s));
        self.detail = detail;
    }

    /// The clock moves on to `now_s`: an ease there ends.
    fn tick(&mut self, now_s: f64) {
        self.now_s = now_s;
        if self
            .ease
            .is_some_and(|(_, since_s)| now_s - since_s >= EASE_S)
        {
            self.ease = None;
        }
    }
}

/// How close a picture viewed is seen: `near` times as large on the view
/// as whole, never less than 1, with `middle` on the clear part's middle,
/// the point of it as fractions from its top left as the eye sees it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Detail {
    pub(crate) near: f64,
    pub(crate) middle: [f64; 2],
}

impl Detail {
    /// The picture whole, its middle on the clear part's.
    pub(crate) const WHOLE: Detail = Detail {
        near: 1.0,
        middle: [0.5, 0.5],
    };

    /// Whether it is seen nearer than whole.
    fn is_near(&self) -> bool {
        self.near > 1.0 + 1e-6
    }

    /// `t` of the way from it to `to`, 0 to 1. What of the picture the view
    /// spans, `1 / near`, and the middle each move evenly, so a point the
    /// eye nears about stays where it is on the view the whole way.
    fn toward(self, to: Detail, t: f64) -> Detail {
        let span = |detail: Detail| 1.0 / detail.near;
        let between = |a: f64, b: f64| a + (b - a) * t;
        Detail {
            near: 1.0 / between(span(self), span(to)),
            middle: [0, 1].map(|i| between(self.middle[i], to.middle[i])),
        }
    }

    /// The piece of the picture framed as the whole one is, fractions of
    /// it, `[left, top, right, bottom]`: `near` times smaller, about
    /// `middle`.
    fn framed(&self) -> [f64; 4] {
        let half = 0.5 / self.near;
        let [x, y] = self.middle;
        [x - half, y - half, x + half, y + half]
    }
}

/// A picture framed whole on a view, as it bounds a detail of it: where it
/// lies on the view whole, fractions from its top left, `[left, top,
/// right, bottom]`; the part of the view left clear; and how near it may
/// be seen, as far as a texel of the most the picture is drawn at covers
/// [`TEXEL_PX`] pixels, never less than whole.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Whole {
    at: [f64; 4],
    clear: [f64; 4],
    most: f64,
}

impl Whole {
    /// The picture lying at `at` on the view `eye` sees, `texels_tall`
    /// texels tall as it is drawn at most.
    pub(crate) fn of(at: [f64; 4], eye: &Eye, texels_tall: f64) -> Whole {
        let tall_px = (at[3] - at[1]) * eye.height_px;
        Whole {
            at,
            clear: eye.clear,
            most: (texels_tall * TEXEL_PX / tall_px.max(f64::EPSILON)).max(1.0),
        }
    }

    /// How large the picture lies on the view whole, fractions of it,
    /// across and down.
    fn size(&self) -> [f64; 2] {
        let [left, top, right, bottom] = self.at;
        [right - left, bottom - top].map(|n| n.max(f64::EPSILON))
    }

    /// The middle of the part of the view left clear, fractions of it.
    fn middle(&self) -> [f64; 2] {
        let [left, top, right, bottom] = self.clear;
        [(left + right) / 2.0, (top + bottom) / 2.0]
    }

    /// How much of the picture the clear part spans at `near`, across and
    /// down, fractions of it: past 1, the picture fits that way.
    fn spans(&self, near: f64) -> [f64; 2] {
        let [left, top, right, bottom] = self.clear;
        let (clear, size) = ([right - left, bottom - top], self.size());
        [0, 1].map(|i| clear[i].max(0.0) / (size[i] * near))
    }

    /// `detail` held within what may be seen: no nearer than the bound,
    /// never farther than whole, and its middle where the picture's edges
    /// stay at or past the clear part's, or on the picture's middle along a
    /// way it fits. Nearer without end is the bound; a near that is no
    /// number, whole.
    pub(crate) fn hold(&self, detail: Detail) -> Detail {
        let near = match detail.near.is_nan() {
            false => detail.near.clamp(1.0, self.most),
            true => 1.0,
        };
        let spans = self.spans(near);
        let middle = [0, 1].map(|i| match spans[i] >= 1.0 || !detail.middle[i].is_finite() {
            true => 0.5,
            false => detail.middle[i].clamp(spans[i] / 2.0, 1.0 - spans[i] / 2.0),
        });
        Detail { near, middle }
    }

    /// The point of the picture at `point` of the view, seen at `detail`,
    /// fractions of it from its top left.
    fn under(&self, detail: Detail, point: [f64; 2]) -> [f64; 2] {
        let (size, middle) = (self.size(), self.middle());
        [0, 1].map(|i| detail.middle[i] + (point[i] - middle[i]) / (size[i] * detail.near))
    }

    /// `detail` brought to `near` about `point` of the view: what is under
    /// it stays there, as far as the bounds let it.
    pub(crate) fn about(&self, detail: Detail, point: [f64; 2], near: f64) -> Detail {
        let under = self.under(detail, point);
        let near = self.hold(Detail { near, ..detail }).near;
        let (size, middle) = (self.size(), self.middle());
        self.hold(Detail {
            near,
            middle: [0, 1].map(|i| under[i] - (point[i] - middle[i]) / (size[i] * near)),
        })
    }

    /// `detail` slid by `drag`, fractions of the view, x right and y down:
    /// what is under the pointer moves with it.
    pub(crate) fn slid(&self, detail: Detail, drag: [f64; 2]) -> Detail {
        let size = self.size();
        self.hold(Detail {
            middle: [0, 1].map(|i| detail.middle[i] - drag[i] / (size[i] * detail.near)),
            ..detail
        })
    }

    /// How near a click on the picture seen whole brings it: until it
    /// fills the clear part both ways, [`CLICK_NEAR`] at least, as far as
    /// the bound.
    fn click_near(&self) -> f64 {
        let [across, down] = self.spans(1.0);
        across.max(down).max(CLICK_NEAR).min(self.most)
    }

    /// Where the picture lies on the view at `detail`, fractions from its
    /// top left, `[left, top, right, bottom]`.
    pub(crate) fn at(&self, detail: Detail) -> [f64; 4] {
        let (size, middle) = (self.size(), self.middle());
        let [x, y] = detail.middle;
        let [wide, tall] = size.map(|n| n * detail.near);
        [
            middle[0] - x * wide,
            middle[1] - y * tall,
            middle[0] + (1.0 - x) * wide,
            middle[1] + (1.0 - y) * tall,
        ]
    }

    /// The piece of the picture the clear part shows at `detail`,
    /// fractions of it, `[left, top, right, bottom]`.
    fn shown(&self, detail: Detail) -> [f64; 4] {
        let spans = self.spans(detail.near);
        let [x, y] = detail.middle;
        [
            (x - spans[0] / 2.0).max(0.0),
            (y - spans[1] / 2.0).max(0.0),
            (x + spans[0] / 2.0).min(1.0),
            (y + spans[1] / 2.0).min(1.0),
        ]
    }
}

/// Smoothly from 0 to 1 as `t` goes from 0 to 1.
fn smooth(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The piece of a quad, `x` across and `y` up, between fractions of it
/// from its top left, `[left, top, right, bottom]`, as a quad.
fn piece(quad: &DAffine3, [left, top, right, bottom]: [f64; 4]) -> DAffine3 {
    DAffine3 {
        matrix3: DMat3::from_cols(
            quad.matrix3.x_axis * (right - left),
            quad.matrix3.y_axis * (bottom - top),
            quad.matrix3.z_axis,
        ),
        translation: quad.transform_point3(DVec3::new(
            (left + right) / 2.0 - 0.5,
            0.5 - (top + bottom) / 2.0,
            0.0,
        )),
    }
}

/// How many texels tall the picture `picture` is drawn at most.
fn texels_tall(host: &Host<'_>, picture: PartId) -> f64 {
    match host.parts().get(picture).map(|(_, part)| part.shape) {
        Some(Shape::Image(media)) => client::height_texels(&media, PictureLevel::Full),
        _ => 1.0,
    }
}

/// A picture framed for the view: the look before it whole, the side it
/// is seen from, and how it lies on the view whole.
struct Framed {
    look: Look,
    side: Side,
    whole: Whole,
}

#[derive(Serialize)]
struct Viewed {
    part: Option<u64>,
    name: Option<String>,
    at: Option<[f32; 4]>,
    near: Option<f32>,
    middle: Option<[f32; 2]>,
}

/// A side of a picture: the one its front faces out of, or behind it. A
/// wall's pictures face one way ([`neighbours`]), so a side of one is that
/// side of each: the side the wall is read from.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Side {
    Front,
    Behind,
}

impl Side {
    fn other(self) -> Side {
        match self {
            Side::Front => Side::Behind,
            Side::Behind => Side::Front,
        }
    }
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

    /// The side of it `from` stands on.
    fn side_of(&self, from: DVec3) -> Side {
        match (from - self.quad.translation).dot(self.faces()) >= 0.0 {
            true => Side::Front,
            false => Side::Behind,
        }
    }

    /// The quad as seen from `side`: from behind, its across runs the
    /// other way, left still left, as a picture is drawn from behind, and
    /// it faces out of that side.
    fn seen(&self, side: Side) -> DAffine3 {
        let quad = self.quad;
        match side {
            Side::Front => quad,
            Side::Behind => DAffine3 {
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

    /// How wide and tall it stands across `right` and up `up`, unit,
    /// metres.
    fn extent(&self, right: DVec3, up: DVec3) -> [f64; 2] {
        let (x, y) = (self.quad.matrix3.x_axis, self.quad.matrix3.y_axis);
        [
            x.dot(right).abs() + y.dot(right).abs(),
            x.dot(up).abs() + y.dot(up).abs(),
        ]
    }
}

impl Items {
    /// The view's turn: while a picture is viewed, the eye follows it, the
    /// pad steps along its wall, the wheel, two fingers and a drag see it
    /// close, and a click goes to another picture, nears or backs, or
    /// leaves; otherwise the picture pointed at or near is offered. Says
    /// the offers it makes.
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
        // Offered, a picture shows a badge over itself, never a card of
        // words: it is what is looked at. Viewed, its card says the way out.
        let Some(viewing) = self.viewing else {
            return offered(host, &turn.eye)
                .map(|(id, on, card)| {
                    let (thing, icon) = named(host, id);
                    Offer {
                        id: OFFER_VIEW,
                        on,
                        card: Some(card),
                        thing,
                        tap: Some(word::VIEW),
                        hold: None,
                        hint: None,
                        face: Face::Badge(icon),
                    }
                })
                .into_iter()
                .collect();
        };
        // Near, a click brings the picture viewed back whole, wherever it
        // lands, a picture beside it in view too. Whole, one on it nears
        // it, one on another picture in view goes to it, whole, and one off
        // any leaves.
        let mut toggled = false;
        if turn.clicked {
            match pointed(host, &turn.eye).map(|(id, _)| id) {
                _ if viewing.detail.is_near() => toggled = true,
                Some(id) if id == viewing.picture => toggled = true,
                Some(other) => self.view(other, host),
                None => {
                    self.leave_view(host);
                    return Vec::new();
                }
            }
        }
        // Read again: a click may have gone to another.
        if let Some(pad) = turn.controls
            && let Some(mut viewing) = self.viewing
        {
            let pressed = Pad::from_bits(pad.bits() & !viewing.held.bits());
            viewing.held = pad;
            self.viewing = Some(viewing);
            let ways = [
                (Pad::LEFT, [-1, 0]),
                (Pad::RIGHT, [1, 0]),
                (Pad::UP, [0, 1]),
                (Pad::DOWN, [0, -1]),
            ];
            let mut steps = ways.into_iter().filter(|(way, _)| pressed.has(*way));
            if let (Some((_, [along, up])), None) = (steps.next(), steps.next()) {
                self.view_step(along, up, host);
            }
        }
        // The picture may move, and the view change shape: the eye goes
        // with them, and where it lies is said again.
        if let Some(mut viewing) = self.viewing
            && let Some(Framed { look, side, whole }) =
                self.framing(host, viewing.picture, viewing.side)
        {
            // A picture hung, moved or taken away, or the side it is seen
            // from closed: the wall is read again for the ways it steps.
            let changes = host.parts().changed();
            if changes != viewing.walled || side != viewing.side {
                viewing.walled = changes;
                viewing.side = side;
                viewing.reads =
                    wall_of(host, viewing.picture, side).map_or(Pad::NONE, |wall| wall.reads());
            }
            viewing.tick(turn.now_s);
            let pointer = turn.eye.pointer;
            // The wheel, two fingers and a drag hold the picture under the
            // pointer as it nears and slides: at once. The drag first, from
            // where the pointer set off to where it is, then nearer about
            // where it is.
            if turn.drag != [0.0; 2] {
                viewing.go(whole.slid(viewing.shown(), turn.drag));
            }
            if turn.zoom != 0.0 {
                let shown = viewing.shown();
                viewing.go(whole.about(shown, pointer, shown.near * turn.nearer()));
            }
            if toggled {
                viewing.ease_to(match viewing.detail.is_near() {
                    true => Detail::WHOLE,
                    false => whole.about(viewing.shown(), pointer, whole.click_near()),
                });
            }
            // Held again as the view changes shape: what it shows kept as
            // well as the bounds let.
            viewing.detail = whole.hold(viewing.detail);
            let shown = whole.hold(viewing.shown());
            let look = match shown.is_near() {
                true => Hung::of(host, viewing.picture)
                    .and_then(|hung| close(host, &hung.seen(side), &whole, shown, &turn.eye))
                    .map(|close| Look {
                        shows: look.shows,
                        ..close
                    })
                    .unwrap_or(look),
                false => look,
            };
            hold(host, look, viewing.reads);
            let at = whole.at(viewing.detail);
            let moved = (0..4).any(|i| (at[i] - viewing.at[i]).abs() > 1e-4);
            viewing.at = at;
            self.viewing = Some(viewing);
            if moved {
                self.say_viewing(host);
            }
        }
        let thing = self
            .viewing
            .map_or(word::PICTURE, |viewing| named(host, viewing.picture).0);
        // Under the card, what else it hears: where it is going, so a
        // click that brings it whole says so at once.
        let hint = self.viewing.map(|viewing| match viewing.detail.is_near() {
            true => word::WHOLE,
            false => word::CLOSER,
        });
        vec![Offer {
            id: OFFER_LEAVE,
            on: On::Body,
            card: None,
            thing,
            tap: Some(play::word::LEAVE),
            hold: None,
            hint,
            face: Face::Card,
        }]
    }

    /// An act on one of its offers: the picture offered viewed, or the
    /// view left.
    pub(crate) fn view_act(&mut self, id: u64, host: &mut Host<'_>) {
        match id {
            OFFER_LEAVE => self.leave_view(host),
            OFFER_VIEW => match self.eye.and_then(|eye| offered(host, &eye)) {
                Some((picture, ..)) => self.view(picture, host),
                None => host.reject("no picture is offered".into()),
            },
            _ => {}
        }
    }

    /// Views the picture `picture`, wherever it hangs, from the side the
    /// eye is on: the controls lent, reading the ways its wall steps, the
    /// eye eased before it.
    pub(crate) fn view(&mut self, picture: PartId, host: &mut Host<'_>) {
        let side = (Hung::of(host, picture).zip(self.eye))
            .map_or(Side::Front, |(hung, eye)| hung.side_of(eye.position));
        self.view_from(picture, side, host);
    }

    /// Views the picture `picture` from `side`, or from the other while it
    /// is not seen from there ([`Items::framing`]).
    fn view_from(&mut self, picture: PartId, side: Side, host: &mut Host<'_>) {
        if self.played.is_some() {
            return host.reject("a cabinet is played".into());
        }
        let Some(Framed { look, side, whole }) = self.framing(host, picture, side) else {
            return host.reject(format!("part {} is no picture to view", picture.0));
        };
        let reads = wall_of(host, picture, side).map_or(Pad::NONE, |wall| wall.reads());
        if !hold(host, look, reads) {
            return host.reject(play::IN_PASSAGE.into());
        }
        // Every way counts as held as a view starts: one held then, a stick
        // pushed as the other thumb taps, steps only pressed again.
        let held = self.viewing.map_or(Pad::ALL, |viewing| viewing.held);
        self.viewing = Some(Viewing {
            picture,
            held,
            at: whole.at(Detail::WHOLE),
            side,
            reads,
            walled: host.parts().changed(),
            detail: Detail::WHOLE,
            ease: None,
            now_s: self.viewing.map_or(0.0, |viewing| viewing.now_s),
        });
        self.say_viewing(host);
    }

    /// Sees the picture viewed `near` times as large as whole, with
    /// `middle` on the clear part's middle, fractions of it from its top
    /// left as the eye sees it, eased there: what is not said stays, and
    /// what lies past the bounds is held within them.
    pub(crate) fn view_detail(
        &mut self,
        near: Option<f64>,
        middle: Option<[f64; 2]>,
        host: &mut Host<'_>,
    ) {
        let Some(mut viewing) = self.viewing else {
            return host.reject("no picture is viewed".into());
        };
        let Some(Framed { whole, .. }) = self.framing(host, viewing.picture, viewing.side) else {
            return;
        };
        viewing.ease_to(whole.hold(Detail {
            near: near.unwrap_or(viewing.detail.near),
            middle: middle.unwrap_or(viewing.detail.middle),
        }));
        viewing.at = whole.at(viewing.detail);
        self.viewing = Some(viewing);
        self.say_viewing(host);
    }

    /// Steps the view along the wall of the picture viewed, `along` one
    /// way in reading order, right for positive as the eye sees it, or
    /// `up` to the nearest picture above, down for negative: none there,
    /// the view stays. The next is viewed from the wall's side the eye is
    /// on, wherever the eye stands of its plane.
    pub(crate) fn view_step(&mut self, along: i32, up: i32, host: &mut Host<'_>) {
        let Some(viewing) = self.viewing else {
            return host.reject("no picture is viewed".into());
        };
        let wall = wall_of(host, viewing.picture, viewing.side);
        let next = wall.and_then(|wall| match (along, up) {
            (along, 0) => wall.step(viewing.picture, along),
            (0, up) => wall.rise(viewing.picture, up),
            _ => None,
        });
        if let Some(next) = next {
            self.view_from(next, viewing.side, host);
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
                near: self.viewing.map(|viewing| viewing.detail.near as f32),
                middle: self
                    .viewing
                    .map(|viewing| viewing.detail.middle.map(|n| n as f32)),
            },
        );
    }

    /// The look before the picture `picture` whole, framed in the eye last
    /// seen, how it lies on the view from there, and the side it is framed
    /// from: `side`, or the other while what the look on `side` draws
    /// hides the picture, a partition or a wall against its face.
    fn framing(&self, host: &Host<'_>, picture: PartId, side: Side) -> Option<Framed> {
        let hung = Hung::of(host, picture)?;
        let eye = self.eye?;
        let middle = hung.quad.translation;
        // Seen from the first point the look draws toward its middle: what
        // is nearer, not drawn, hides nothing.
        let drawn_from = |look: &Look| {
            let seen = Eye {
                position: look.position,
                rotation: look.rotation,
                near_m: look.near_m,
                ..eye
            };
            let toward = (middle - look.position).normalize_or_zero();
            look.position + toward * seen.first_drawn_m(toward)
        };
        let look_from = |side: Side| {
            let seen = hung.seen(side);
            Some((side, cleared(host, framed(seen, &eye)?, &seen)))
        };
        let sees_it = |(_, look): &(Side, Look)| sees(host, drawn_from(look), picture, middle);
        let first = look_from(side);
        let (side, look) = (first.filter(sees_it))
            .or_else(|| look_from(side.other()).filter(sees_it))
            .or(first)?;
        let at = on_view(&hung.seen(side), &look, &eye);
        Some(Framed {
            look: Look {
                shows: Some(picture),
                ..look
            },
            side,
            whole: Whole::of(at, &eye, texels_tall(host, picture)),
        })
    }
}

/// Holds the controls for a view with the look that shows it, and reads
/// the pointer: the wheel, fingers on the clear part and a drag are the
/// view's, asked again with each hold. False where nothing could be held.
fn hold(host: &mut Host<'_>, look: Look, reads: Pad) -> bool {
    let held = host.hold_controls(Some(look), reads);
    host.read_pointer(held);
    held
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

/// The look that shows the picture `seen` at `detail`, as `whole` frames
/// it on the view `eye` sees: the eye nearer it, square to it still, and
/// slid along its plane, drawing from past what stands before the piece of
/// it the clear part shows.
fn close(
    host: &Host<'_>,
    seen: &DAffine3,
    whole: &Whole,
    detail: Detail,
    eye: &Eye,
) -> Option<Look> {
    let look = framed(piece(seen, detail.framed()), eye)?;
    Some(cleared(host, look, &piece(seen, whole.shown(detail))))
}

/// `look`, square before the picture `quad`, drawing from just past the
/// last thing built the lines from it to the picture meet: a wall the eye
/// stands behind, a part before the picture. Never from nearer the picture
/// than [`KEPT_M`] before its plane, so what hangs beside it and what is
/// built round it stay; with nothing met, from as near as the body's eye,
/// so a picture with nothing before it is seen as a body there would see
/// it, and never from past half the way to it, so one seen close is drawn
/// whole. The lines step past what is built alone, never the ground: a
/// hill between stays. The cut is the view's near plane, so it takes all
/// that is nearer, a floor or the ground under the view among it. The
/// lines run to points a cell apart on the picture ([`LINES`] a way at
/// most), so no cell between slips through.
fn cleared(host: &Host<'_>, look: Look, quad: &DAffine3) -> Look {
    let ahead = look.rotation * DVec3::NEG_Z;
    // Square to it, its plane is as far along the view as its middle.
    let plane_m = (quad.translation - look.position).dot(ahead);
    let kept_m = plane_m - KEPT_M;
    let lines = |axis: DVec3| ((axis.length() / topology::BLOCK_M).ceil() as usize + 1).min(LINES);
    let [across, up] = [lines(quad.matrix3.x_axis), lines(quad.matrix3.y_axis)];
    let at = |n: usize, of: usize| n as f64 / (of - 1).max(1) as f64 - 0.5;
    let mut near_m = EYE_NEAR_M;
    for (x, y) in (0..across).flat_map(|x| (0..up).map(move |y| (x, y))) {
        let point = quad.transform_point3(DVec3::new(at(x, across), at(y, up), 0.0));
        near_m = past(host, look.position, ahead, point, near_m, kept_m);
    }
    Look {
        near_m: near_m.min(kept_m).max(EYE_NEAR_M.min(plane_m / 2.0)),
        ..look
    }
}

/// How near an eye at `eye` looking along `ahead` draws, from `near_m`
/// on, metres along its view, so that its line to `point` meets nothing
/// built short of `kept_m`: stepped past each cell or part met, one after
/// another. Past [`MET`] of them, `kept_m`: all before it is between.
fn past(host: &Host<'_>, eye: DVec3, ahead: DVec3, point: DVec3, near_m: f64, kept_m: f64) -> f64 {
    let toward = (point - eye).normalize_or_zero();
    let along = toward.dot(ahead);
    if along <= f64::EPSILON {
        return near_m;
    }
    let mut near_m = near_m;
    for _ in 0..MET {
        let (from_m, reach_m) = (near_m / along, (kept_m - near_m) / along);
        if reach_m <= 0.0 {
            return near_m;
        }
        let from = eye + toward * from_m;
        let part_m = host
            .seen(from, toward)
            .map_or(reach_m, |(_, away_m)| away_m);
        let cell_m = host.cells().hides_m(from, toward, reach_m.min(part_m));
        let met_m = cell_m.map_or(part_m, |cell_m| cell_m.min(part_m));
        if met_m >= reach_m {
            return near_m;
        }
        near_m = (from_m + met_m) * along + PAST_M;
    }
    kept_m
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

/// The picture the prompt offers, where its offer stands, and where its
/// card hangs: the one under the eye's pointer, else the one near.
fn offered(host: &Host<'_>, eye: &Eye) -> Option<(PartId, On, DVec3)> {
    let near = || near(host, eye).filter(|_| host.has_body());
    let (id, on) = pointed(host, eye).or_else(near)?;
    let card = card_on(&Hung::of(host, id)?.quad, eye);
    Some((id, on, card))
}

/// The picture under the eye's pointer, and the point of it there: one
/// drawn, the first part the line of sight meets, with nothing built nor
/// the ground before it, from the first point the eye draws on it. Any
/// distance it is drawn at: the pointer is on it while one pixel of the
/// view shows it.
fn pointed(host: &Host<'_>, eye: &Eye) -> Option<(PartId, On)> {
    let (at, toward) = eye.sight();
    let from = at + toward * eye.first_drawn_m(toward);
    let (id, away_m) = host.pick_picture(from, toward)?;
    if host.clear_m(from, toward, away_m) < away_m {
        return None;
    }
    Some((id, On::Pointed(from + toward * away_m)))
}

/// The picture within [`OFFER_REACH_M`] of the body, measured to its
/// nearest point, as a cabinet is, and that point: of those the eye sees,
/// the one most before it.
fn near(host: &Host<'_>, eye: &Eye) -> Option<(PartId, On)> {
    let body = host.body().position;
    let feet = host.feet();
    let ahead = eye.rotation * DVec3::NEG_Z;
    let mut near: Vec<_> = host
        .parts()
        .near(feet.seat, feet.point, OFFER_REACH_M)
        .filter(|(_, _, part)| matches!(part.shape, Shape::Image(_)))
        .filter_map(|(id, ..)| {
            let quad = Hung::of(host, id)?.quad;
            let at = nearest(&quad, body);
            let before = (quad.translation - eye.position)
                .normalize_or_zero()
                .dot(ahead);
            ((at - body).length() <= OFFER_REACH_M).then_some((id, quad, at, before))
        })
        .collect();
    near.sort_by(|a, b| b.3.total_cmp(&a.3).then(a.0.cmp(&b.0)));
    near.into_iter()
        .find(|(id, quad, ..)| sees(host, eye.position, *id, card_on(quad, eye)))
        .map(|(id, _, at, _)| (id, On::Point(at)))
}

/// Whether a line from `from` to `point` of the picture `picture` meets
/// it before any other part that hides what is behind it, with nothing
/// built nor the ground before it.
fn sees(host: &Host<'_>, from: DVec3, picture: PartId, point: DVec3) -> bool {
    let toward = (point - from).normalize_or_zero();
    match host.seen(from, toward) {
        Some((met, away_m)) => met == picture && host.clear_m(from, toward, away_m) >= away_m,
        None => false,
    }
}

/// The point of a quad nearest `point`.
pub(crate) fn nearest(quad: &DAffine3, point: DVec3) -> DVec3 {
    let (across, up) = (quad.matrix3.x_axis, quad.matrix3.y_axis);
    let off = point - quad.translation;
    let along =
        |axis: DVec3| (off.dot(axis) / axis.length_squared().max(f64::EPSILON)).clamp(-0.5, 0.5);
    quad.translation + across * along(across) + up * along(up)
}

/// Where a picture's card hangs: on the picture, in the middle of the part
/// of it the view shows, so the card stays on it as it runs off the view
/// and is pressed where it is seen; its middle while none of it is shown.
pub(crate) fn card_on(quad: &DAffine3, eye: &Eye) -> DVec3 {
    let half_tall = libm::tan(eye.fov_y / 2.0);
    let half_wide = half_tall * eye.aspect;
    let inward = eye.rotation.inverse();
    let corners = [[-0.5, -0.5], [0.5, -0.5], [0.5, 0.5], [-0.5, 0.5]]
        .map(|[x, y]| inward * (quad.transform_point3(DVec3::new(x, y, 0.0)) - eye.position));
    // In front of the eye, then on the view, fractions from its top left.
    let ahead = clip(&corners, |p| -p.z - f64::EPSILON);
    let on_view: Vec<DVec3> = ahead
        .iter()
        .map(|p| {
            let away = -p.z;
            DVec3::new(
                (1.0 + p.x / away / half_wide) / 2.0,
                (1.0 - p.y / away / half_tall) / 2.0,
                0.0,
            )
        })
        .collect();
    let edges: [fn(DVec3) -> f64; 4] = [|p| p.x, |p| 1.0 - p.x, |p| p.y, |p| 1.0 - p.y];
    let shown = edges
        .into_iter()
        .fold(on_view, |shape, edge| clip(&shape, edge));
    let Some(middle) = centroid(&shown) else {
        return quad.translation;
    };
    // Back from the view onto the picture's plane.
    let seen = DVec3::new(
        (2.0 * middle.x - 1.0) * half_wide,
        (1.0 - 2.0 * middle.y) * half_tall,
        -1.0,
    );
    let toward = eye.rotation * seen;
    let normal = quad.matrix3.x_axis.cross(quad.matrix3.y_axis);
    let facing = normal.dot(toward);
    if facing.abs() <= f64::EPSILON {
        return quad.translation;
    }
    eye.position + toward * (normal.dot(quad.translation - eye.position) / facing)
}

/// A convex polygon cut to where `inside` is not negative.
fn clip(shape: &[DVec3], inside: impl Fn(DVec3) -> f64) -> Vec<DVec3> {
    let mut kept = Vec::with_capacity(shape.len() + 1);
    for (i, &a) in shape.iter().enumerate() {
        let b = shape[(i + 1) % shape.len()];
        let (in_a, in_b) = (inside(a), inside(b));
        if in_a >= 0.0 {
            kept.push(a);
        }
        if (in_a >= 0.0) != (in_b >= 0.0) {
            kept.push(a + (b - a) * (in_a / (in_a - in_b)));
        }
    }
    kept
}

/// The middle of a polygon in `x` and `y`, by its area: `None` while it
/// has none.
fn centroid(shape: &[DVec3]) -> Option<DVec3> {
    let (mut area, mut sum) = (0.0, DVec3::ZERO);
    for (i, &a) in shape.iter().enumerate() {
        let b = shape[(i + 1) % shape.len()];
        let cross = a.x * b.y - b.x * a.y;
        area += cross;
        sum += (a + b) * cross;
    }
    (area.abs() > f64::EPSILON).then(|| sum / (3.0 * area))
}

/// The wall the picture `picture` hangs on, read from `side`.
fn wall_of(host: &Host<'_>, picture: PartId, side: Side) -> Option<Wall> {
    let viewed = Hung::of(host, picture)?;
    let pictures: Vec<(PartId, Hung)> = host
        .parts()
        .all()
        .filter(|(_, _, part)| matches!(part.shape, Shape::Image(_)))
        .filter_map(|(id, ..)| Some((id, Hung::of(host, id)?)))
        .collect();
    Some(Wall::of((picture, viewed), side, &pictures))
}

/// The pictures of one wall: every picture reached from one of them,
/// neighbour to neighbour ([`neighbours`]), so a wall ends where its
/// pictures stop, at a corner, or past a gap wider than they are. In
/// reading order as one before the wall sees it, the order left and right
/// step ([`reading`]): a picture is in the row, or the column, it shares
/// more than half the shorter's height, or width, with.
#[derive(Debug)]
pub(crate) struct Wall {
    hung: Vec<OnWall>,
}

/// A picture as it hangs on its wall, seen from before the wall: its
/// middle along the wall and up it from the wall's first picture, and how
/// wide and tall it stands across those, metres.
#[derive(Clone, Copy, Debug)]
struct OnWall {
    id: PartId,
    along: f64,
    rise: f64,
    wide: f64,
    tall: f64,
}

impl OnWall {
    /// Where it starts and ends, along the wall or up it.
    fn span(&self, along: bool) -> (f64, f64) {
        let (middle, size) = match along {
            true => (self.along, self.wide),
            false => (self.rise, self.tall),
        };
        (middle - size / 2.0, middle + size / 2.0)
    }
}

impl Wall {
    /// The wall `viewed` hangs on, of `pictures`, read from `side`.
    pub(crate) fn of(viewed: (PartId, Hung), side: Side, pictures: &[(PartId, Hung)]) -> Wall {
        let mut members = vec![viewed];
        let mut rest: Vec<(PartId, Hung)> = pictures
            .iter()
            .copied()
            .filter(|(id, _)| *id != viewed.0)
            .collect();
        let mut next = 0;
        while next < members.len() {
            let hung = members[next].1;
            let (beside, far): (Vec<_>, Vec<_>) = rest
                .into_iter()
                .partition(|(_, other)| neighbours(&hung, other));
            members.extend(beside);
            rest = far;
            next += 1;
        }
        // Seen in the frame of its first picture by id, whichever is viewed,
        // from the wall's side, wherever the eye stands: the order is the
        // wall's, the same from each of its pictures. In each one's own
        // frame the round world tilts the others, two hung level would
        // swap, and a step would go back and forth between them.
        let first = members
            .iter()
            .min_by_key(|(id, _)| *id)
            .map_or(viewed.1, |(_, hung)| *hung);
        let seen = first.seen(side);
        let right = seen.matrix3.x_axis.normalize_or_zero();
        let up = seen.matrix3.y_axis.normalize_or_zero();
        let hung = members
            .into_iter()
            .map(|(id, hung)| {
                let off = hung.quad.translation - seen.translation;
                let [wide, tall] = hung.extent(right, up);
                OnWall {
                    id,
                    along: off.dot(right),
                    rise: off.dot(up),
                    wide,
                    tall,
                }
            })
            .collect();
        Wall {
            hung: reading(hung),
        }
    }

    /// The picture after `from` in reading order, `way` one way, before
    /// it for negative: none past either end.
    pub(crate) fn step(&self, from: PartId, way: i32) -> Option<PartId> {
        let at = self.hung.iter().position(|hung| hung.id == from)?;
        let to = at.checked_add_signed(way.signum() as isize)?;
        self.hung.get(to).map(|hung| hung.id)
    }

    /// The nearest picture above `from`, `way` positive, or below it: one
    /// that shares no more than half the shorter's height with it.
    pub(crate) fn rise(&self, from: PartId, way: i32) -> Option<PartId> {
        let at = *self.hung.iter().find(|hung| hung.id == from)?;
        let way = f64::from(way.signum());
        let away = |hung: &OnWall| libm::hypot(hung.along - at.along, hung.rise - at.rise);
        self.hung
            .iter()
            .filter(|hung| (hung.rise - at.rise) * way > 0.0)
            .filter(|hung| !share(hung.span(false), at.span(false)))
            .min_by(|a, b| away(a).total_cmp(&away(b)).then(a.id.cmp(&b.id)))
            .map(|hung| hung.id)
    }

    /// The ways it steps: left and right with two pictures or more, up and
    /// down while one hangs over another.
    pub(crate) fn reads(&self) -> Pad {
        let along = match self.hung.len() > 1 {
            true => Pad::LEFT | Pad::RIGHT,
            false => Pad::NONE,
        };
        match self.hung.iter().any(|hung| self.rise(hung.id, 1).is_some()) {
            true => along | Pad::UP | Pad::DOWN,
            false => along,
        }
    }

    /// Its pictures in reading order.
    #[cfg(test)]
    fn order(&self) -> Vec<u64> {
        self.hung.iter().map(|hung| hung.id.0).collect()
    }
}

/// Whether two pictures hang side by side on one wall: on one plane and
/// faced one way, and no farther apart along it than the wider of the two
/// is wide, nor up it than the taller is tall. Their own sizes bound the
/// gap, so a gallery's spacing holds whatever its scale, and a picture on
/// another building along the same line is apart. Measured in a frame the
/// two share, faced between their facings and across between their
/// acrosses, so each is the other's neighbour or neither is, however
/// either is turned.
fn neighbours(a: &Hung, b: &Hung) -> bool {
    let (a_faces, b_faces) = (a.faces(), b.faces());
    if a_faces.dot(b_faces) < SAME_FACING {
        return false;
    }
    let faces = (a_faces + b_faces).normalize_or_zero();
    let a_across = a.quad.matrix3.x_axis.normalize_or_zero();
    let b_across = b.quad.matrix3.x_axis.normalize_or_zero();
    // One turned upside down runs along the same line.
    let b_across = match a_across.dot(b_across) < 0.0 {
        true => -b_across,
        false => b_across,
    };
    let across = a_across + b_across;
    let right = (across - faces * across.dot(faces)).normalize_or_zero();
    let up = faces.cross(right);
    let off = b.quad.translation - a.quad.translation;
    let ([a_wide, a_tall], [b_wide, b_tall]) = (a.extent(right, up), b.extent(right, up));
    let close = |apart: f64, a: f64, b: f64| apart.abs() - (a + b) / 2.0 <= a.max(b);
    off.dot(faces).abs() <= PLANE_M
        && close(off.dot(right), a_wide, b_wide)
        && close(off.dot(up), a_tall, b_tall)
}

/// Whether two spans share more than half the shorter.
fn share(a: (f64, f64), b: (f64, f64)) -> bool {
    let shared = a.1.min(b.1) - a.0.max(b.0);
    shared > (a.1 - a.0).min(b.1 - b.0) / 2.0
}

/// Pictures in reading order: rows from the top, each row's columns from
/// the left, each column's rows again, until each holds one picture. Two
/// side by side over a wide one read left to right, then the wide one.
fn reading(hung: Vec<OnWall>) -> Vec<OnWall> {
    cut(hung, false, false)
}

/// Cuts pictures into bands, along the wall or up it, and each band the
/// other way. A band neither way parts, `stuck`, reads as it is sorted.
fn cut(mut hung: Vec<OnWall>, along: bool, stuck: bool) -> Vec<OnWall> {
    if hung.len() < 2 {
        return hung;
    }
    hung.sort_by(|a, b| first(a, b, along));
    let mut bands = bands(hung, along);
    match (bands.len(), stuck) {
        (1, true) => bands.remove(0),
        (1, false) => cut(bands.remove(0), !along, true),
        _ => bands
            .into_iter()
            .flat_map(|band| cut(band, !along, false))
            .collect(),
    }
}

/// Which of two comes first cutting along the wall, the one that starts
/// left, or up it, the one that ends higher: a tie, the other way, then
/// by id.
fn first(a: &OnWall, b: &OnWall, along: bool) -> Ordering {
    let left = a.span(true).0.total_cmp(&b.span(true).0);
    let higher = b.span(false).1.total_cmp(&a.span(false).1);
    match along {
        true => left.then(higher),
        false => higher.then(left),
    }
    .then(a.id.cmp(&b.id))
}

/// Pictures in order cut into bands, along the wall or up it: each joins
/// the band before it while it shares more than half the shorter of its
/// span and the band's.
fn bands(sorted: Vec<OnWall>, along: bool) -> Vec<Vec<OnWall>> {
    let mut bands: Vec<((f64, f64), Vec<OnWall>)> = Vec::new();
    for hung in sorted {
        let span = hung.span(along);
        match bands.last_mut() {
            Some((band, members)) if share(*band, span) => {
                *band = (band.0.min(span.0), band.1.max(span.1));
                members.push(hung);
            }
            _ => bands.push((span, vec![hung])),
        }
    }
    bands.into_iter().map(|(_, members)| members).collect()
}

#[cfg(test)]
mod tests {
    use core::f64::consts::{FRAC_PI_2, FRAC_PI_4, PI};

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
        // The ground drawn whole around, as a person sees it a moment on:
        // a line of sight goes over the ground drawn.
        client.settled_frame();
        (client, input, row)
    }

    #[test]
    fn a_video_viewed_plays_though_three_taller_moving_pictures_hold_the_places() {
        let mut client = client();
        let mut input = Input::default();
        update(&mut client, &mut input);
        let hex = |byte: u8| format!("{byte:02x}").repeat(32);
        // Three GIFs and a video where the body looks, the GIFs twice its
        // size about it, so taller on the screen and in view around it.
        let mut at = None;
        for (n, full, scale) in [
            (1, "gif", 8.0),
            (4, "gif", 8.0),
            (7, "gif", 8.0),
            (10, "mp4", 4.0),
        ] {
            let media = format!(
                r#"{{"width":320,"height":240,"millis":1500,"thumb":"asset://{}.webp","low":"asset://{}.webp","full":"asset://{}.{full}"}}"#,
                hex(n),
                hex(n + 1),
                hex(n + 2)
            );
            let item = if full == "mp4" { "video" } else { "picture" };
            client.command_json(&format!(
                r#"{{"type":"items.take","item":"{item}","media":{media},"ahead":true}}"#
            ));
            update(&mut client, &mut input);
            let [u, v, h] = *at.get_or_insert_with(|| {
                let at = client.parts().all().next().unwrap().2.pose.at;
                [at[0], at[1], at[2] + 0.8 / topology::BLOCK_M]
            });
            let height = scale * 0.75;
            client.command_json(&format!(
                r#"{{"type":"items.set","at":[{u},{v},{}],"scale":[{scale},0.1,{height}]}}"#,
                h - height / 2.0
            ));
        }
        client.command_json(r#"{"type":"items.edit","on":false}"#);
        let video = client
            .parts()
            .all()
            .find(|(_, _, part)| matches!(part.shape, Shape::Image(media) if media.sounds()))
            .map(|(id, ..)| id)
            .unwrap();
        let path = |client: &Client| match client.parts().get(video).unwrap().1.shape {
            Shape::Image(media) => media.name(part::PictureLevel::Full),
            _ => unreachable!(),
        };
        let opened = |client: &mut Client| -> Vec<String> {
            let mut paths = Vec::new();
            for order in client.drain_moving() {
                if let client::Moving::Open { picture, path } = order {
                    client.moving_opened(picture, Ok((320, 240)));
                    paths.push(path);
                }
            }
            paths
        };
        for _ in 0..10 {
            update(&mut client, &mut input);
        }
        let first = opened(&mut client);
        assert_eq!(first.len(), 3, "the GIFs hold the moving pictures' places");
        assert!(!first.contains(&path(&client)), "the video waits");
        client.command_json(&format!(r#"{{"type":"items.view","part":{}}}"#, video.0));
        for _ in 0..60 {
            update(&mut client, &mut input);
        }
        let said = client.drain_events();
        let viewed = said.iter().rev().find_map(|event| match event {
            Event::Plugin(event) if event["type"] == "items.viewing" => Some(event["part"].clone()),
            _ => None,
        });
        assert_eq!(viewed, Some(Value::from(video.0)));
        // Its card says what it is: "Video [E] Leave".
        let card = said.iter().rev().find_map(|event| match event {
            Event::Prompt { prompt } => Some(prompt.map(|prompt| prompt.thing)),
            _ => None,
        });
        assert_eq!(card, Some(Some(word::VIDEO)));
        assert_eq!(
            opened(&mut client),
            [path(&client)],
            "viewed, the video plays"
        );
        update(&mut client, &mut input);
        assert_eq!(client.sounds().len(), 1, "and is heard");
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

    #[test]
    fn a_step_keeps_the_side_of_the_wall_with_the_next_hung_proud_of_it() {
        // Two pictures a fifth of a metre wide side by side, the second a
        // quarter metre proud: nearer the eye than the look before the
        // first stands, so that look is behind the second's plane.
        let (mut client, mut input, row) = before_a_row();
        let body = client.host("items").body().position;
        let pose = |client: &Client, id: PartId| client.parts().get(id).unwrap().1.pose;
        let first = quad_of(&mut client, row[0]);
        let out = first.matrix3.x_axis.cross(first.matrix3.y_axis).normalize();
        assert!(out.dot(body - first.translation) > 0.0, "it faces the body");
        let small = pose(&client, row[0])
            .scale
            .map(|n| n * 0.2 / first.matrix3.x_axis.length());
        let [a, b] = [row[0], row[1]].map(|id| DVec3::from(pose(&client, id).at));
        let along = (b - a).normalize();
        let proud = 0.25 / topology::BLOCK_M;
        let set = |client: &mut Client, id: PartId, at: DVec3| {
            client.command_json(&format!(r#"{{"type":"items.pick","id":{}}}"#, id.0));
            client.command_json(&format!(
                r#"{{"type":"items.set","at":[{},{},{}],"scale":[{},{},{}]}}"#,
                at.x, at.y, at.z, small[0], small[1], small[2]
            ));
        };
        client.command_json(r#"{"type":"items.edit","on":true}"#);
        client.command_json(&format!(r#"{{"type":"items.pick","id":{}}}"#, row[2].0));
        client.command_json(r#"{"type":"items.remove"}"#);
        set(&mut client, row[0], a);
        update(&mut client, &mut input);
        let middle = quad_of(&mut client, row[0]).translation;
        for way in [1.0, -1.0] {
            let aside = along.cross(DVec3::Z) * way;
            set(&mut client, row[1], a + along * proud + aside * proud);
            update(&mut client, &mut input);
            let off = quad_of(&mut client, row[1]).translation - middle;
            if off.dot(out) > 0.0 {
                break;
            }
        }
        client.command_json(r#"{"type":"items.edit","on":false}"#);
        update(&mut client, &mut input);
        let first = quad_of(&mut client, row[0]);
        let second = quad_of(&mut client, row[1]);
        assert!(
            (second.translation - first.translation).dot(out) > 0.24,
            "proud"
        );

        client.command_json(&format!(r#"{{"type":"items.view","part":{}}}"#, row[0].0));
        settle(&mut client, &mut input);
        let before = (eye_of(&mut client).0 - first.translation).dot(out);
        assert!(
            (0.0..0.24).contains(&before),
            "before it, behind the second's plane: {before}"
        );
        // Right: the second, from before it as the first was.
        client.command_json(r#"{"type":"items.view","step":1}"#);
        settle(&mut client, &mut input);
        assert_eq!(viewing(&mut client).unwrap(), row[1].0);
        let before = (eye_of(&mut client).0 - second.translation).dot(out);
        assert!(before > 0.0, "before the second: {before}");
        // The row ends there, and left goes back.
        client.command_json(r#"{"type":"items.view","step":1}"#);
        settle(&mut client, &mut input);
        assert_eq!(
            viewing(&mut client),
            None,
            "the row ends: nothing else viewed"
        );
        client.command_json(r#"{"type":"items.view","step":-1}"#);
        settle(&mut client, &mut input);
        assert_eq!(viewing(&mut client).unwrap(), row[0].0);
    }

    #[test]
    fn a_body_in_a_passage_views_nothing_and_is_told_why() {
        let (mut client, mut input, row) = before_a_row();
        client.command_json(r#"{"type":"travel","place":"0-1"}"#);
        update(&mut client, &mut input);
        client.drain_events();
        client.command_json(&format!(r#"{{"type":"items.view","part":{}}}"#, row[0].0));
        let refused = client.drain_events().into_iter().any(|event| {
            matches!(event, Event::Rejected { message } if message.ends_with(play::IN_PASSAGE))
        });
        assert!(refused && !client.controls_lent());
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

    /// An eye a radian tall on a view `aspect` wide, leaving `clear` clear.
    fn eye(aspect: f64, clear: [f64; 4]) -> Eye {
        Eye {
            position: DVec3::ZERO,
            rotation: DQuat::IDENTITY,
            fov_y: 1.0,
            aspect,
            height_px: 1080.0,
            clear,
            pointer: [0.5, 0.5],
            near_m: EYE_NEAR_M,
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
        let front = hung.seen(Side::Front);
        assert!(framed(front, &wide).unwrap().position.y < 0.0);
        let behind = hung.seen(Side::Behind);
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

    /// A wide screen, an upright phone over its pad and one held sideways
    /// between its thumbs' columns.
    fn views() -> [Eye; 3] {
        [
            eye(16.0 / 9.0, [0.15, 0.09, 0.85, 0.79]),
            Eye {
                height_px: 2532.0,
                ..eye(390.0 / 844.0, [0.0, 0.0, 1.0, 600.0 / 844.0])
            },
            Eye {
                height_px: 1170.0,
                ..eye(844.0 / 390.0, [0.12, 0.0, 0.88, 1.0])
            },
        ]
    }

    /// A picture framed whole on `eye`, drawn `texels_tall` texels tall.
    fn whole(quad: DAffine3, eye: &Eye, texels_tall: f64) -> Whole {
        let look = framed(quad, eye).unwrap();
        Whole::of(on_view(&quad, &look, eye), eye, texels_tall)
    }

    #[test]
    fn seen_close_a_picture_lies_where_its_detail_says_the_eye_nearer_and_square_to_it() {
        let shapes = [(3.0, 2.0), (3.0, 0.6), (0.6, 1.8), (1.0, 1.0)];
        for view in views() {
            for (w, h) in shapes {
                let quad = hung(0.0, 1.5, w, h);
                let whole = whole(quad, &view, 1365.0);
                let whole_m = -framed(quad, &view).unwrap().position.y;
                let details = [
                    Detail::WHOLE,
                    whole.hold(Detail {
                        near: 2.0,
                        middle: [0.3, 0.4],
                    }),
                    whole.hold(Detail {
                        near: 1e6,
                        middle: [0.0, 1.0],
                    }),
                ];
                for detail in details {
                    let look = framed(piece(&quad, detail.framed()), &view).unwrap();
                    let at = on_view(&quad, &look, &view);
                    let said = whole.at(detail);
                    assert!(
                        (0..4).all(|i| (at[i] - said[i]).abs() < 1e-9),
                        "{at:?} {said:?}"
                    );
                    let ahead = look.rotation * DVec3::NEG_Z;
                    assert!(ahead.dot(DVec3::Y) > 0.999_999, "square to it");
                    let away_m = -look.position.y;
                    assert!((away_m - whole_m / detail.near).abs() < 1e-9);
                }
            }
        }
    }

    #[test]
    fn a_detail_is_held_from_whole_to_a_texel_on_two_pixels_and_the_edges_to_the_clear_part() {
        for view in views() {
            let quad = hung(0.0, 1.5, 3.0, 2.0);
            let whole = whole(quad, &view, 1365.0);
            let [l, t, r, b] = view.clear;
            // A texel covers two pixels as near as it may be seen.
            let most = whole.hold(Detail {
                near: 1e6,
                ..Detail::WHOLE
            });
            let [_, top, _, bottom] = whole.at(most);
            assert!(((bottom - top) * view.height_px - 2.0 * 1365.0).abs() < 1e-6);
            // Never farther than whole, nor anything but the middle while
            // it fits both ways.
            let far = Detail {
                near: 0.5,
                middle: [0.1, 0.9],
            };
            assert_eq!(whole.hold(far), Detail::WHOLE);
            let lost = Detail {
                near: f64::NAN,
                middle: [f64::NAN; 2],
            };
            assert_eq!(whole.hold(lost), Detail::WHOLE);
            // Nearer without end, as a wheel turned past what a number
            // holds, is as near as it comes.
            let endless = Detail {
                near: f64::INFINITY,
                ..Detail::WHOLE
            };
            assert_eq!(whole.hold(endless), most);
            // Slid past a corner, its edges stop at the clear part's.
            for (corner, edges) in [([0.0, 0.0], [0, 1]), ([1.0, 1.0], [2, 3])] {
                let at = whole.at(whole.hold(Detail {
                    middle: corner,
                    ..most
                }));
                for edge in edges {
                    assert!((at[edge] - [l, t, r, b][edge]).abs() < 1e-9, "{at:?}");
                }
            }
        }
        // A tall picture on a wide view, a little near: still too narrow
        // to slide across.
        let wide = &views()[0];
        let tall = whole(hung(0.0, 1.5, 0.6, 1.8), wide, 2048.0);
        let held = tall.hold(Detail {
            near: 1.5,
            middle: [0.1, 0.1],
        });
        assert_eq!(held.middle[0], 0.5);
        assert!(held.middle[1] > 0.1 && held.middle[1] < 0.5, "{held:?}");
        // A picture already larger on the view than its texels: never near.
        let small = whole(hung(0.0, 1.5, 3.0, 2.0), wide, 200.0);
        assert_eq!(
            small.hold(Detail {
                near: 4.0,
                ..Detail::WHOLE
            }),
            Detail::WHOLE
        );
        assert_eq!(small.click_near(), 1.0);
    }

    #[test]
    fn nearing_about_a_point_and_sliding_keep_it_under_the_pointer_the_whole_way() {
        let wide = &views()[0];
        let whole = whole(hung(0.0, 1.5, 3.0, 2.0), wide, 1365.0);
        let pointer = [0.45, 0.55];
        let under = whole.under(Detail::WHOLE, pointer);
        let near = whole.about(Detail::WHOLE, pointer, 3.0);
        assert!((near.near - 3.0).abs() < 1e-12);
        let still = |detail: Detail, at: [f64; 2]| {
            let now = whole.under(detail, at);
            (0..2).all(|i| (now[i] - under[i]).abs() < 1e-12)
        };
        assert!(still(near, pointer));
        // Eased there, and back, the point stays put.
        for t in [0.1, 0.5, 0.9] {
            assert!(still(Detail::WHOLE.toward(near, t), pointer));
            assert!(still(near.toward(Detail::WHOLE, t), pointer));
        }
        // Dragged, it follows the pointer.
        let drag = [0.03, -0.02];
        let slid = whole.slid(near, drag);
        assert!(still(slid, [pointer[0] + drag[0], pointer[1] + drag[1]]));
        // A click nears it until it fills the clear part both ways, twice
        // at least.
        let [across, down] = whole.spans(1.0);
        assert_eq!(whole.click_near(), across.max(down).max(CLICK_NEAR));
    }

    /// The part last said viewed, and where it lies on the view, in the
    /// events drained.
    fn viewed_at(client: &mut Client) -> (Value, [f64; 4]) {
        let event = events(client)
            .into_iter()
            .rev()
            .find(|event| event["type"] == "items.viewing")
            .expect("a view said");
        let at = event["at"]
            .as_array()
            .map_or([0.0; 4], |at| [0, 1, 2, 3].map(|i| at[i].as_f64().unwrap()));
        (event["part"].clone(), at)
    }

    #[test]
    fn a_picture_is_offered_pointed_at_from_afar_and_near_without_aiming() {
        let (mut client, _, row) = before_a_row();
        let host = client.host("items");
        let body = host.body().position;
        let hung = Hung::of(&host, row[0]).unwrap();
        let quad = hung.quad;
        let out = Hung {
            quad: hung.seen(hung.side_of(body)),
        }
        .faces();
        // From over the ground before it, looking down at it a little.
        let up = quad.matrix3.y_axis.normalize();
        let back = (out + up * 0.4).normalize();
        let right = up.cross(back).normalize();
        let before = |away_m: f64, pointer: [f64; 2]| Eye {
            position: quad.translation + back * away_m,
            rotation: DQuat::from_mat3(&DMat3::from_cols(right, back.cross(right), back)),
            pointer,
            near_m: EYE_NEAR_M,
            ..eye(1.5, [0.0, 0.0, 1.0, 1.0])
        };
        // Forty metres off and pointed at: offered, the card on its
        // middle.
        let (id, on, card) = offered(&host, &before(40.0, [0.5, 0.5])).unwrap();
        assert_eq!(id, row[0]);
        assert!(
            matches!(on, On::Pointed(at) if (at - quad.translation).length() < 0.1),
            "{on:?}"
        );
        // Seen from above it, the middle of its shape on the view is a
        // hair off its own.
        assert!((card - quad.translation).length() < 0.01, "{card}");
        // Pointed past it, the body within reach of it: offered near, at
        // its nearest point.
        let (id, on, _) = offered(&host, &before(40.0, [0.02, 0.5])).unwrap();
        assert_eq!(id, row[0]);
        assert_eq!(on, On::Point(nearest(&quad, body)));
    }

    #[test]
    fn a_click_views_what_it_is_on_goes_to_another_and_off_any_leaves() {
        let (mut client, mut input, row) = before_a_row();
        update(&mut client, &mut input);
        assert!(client.pointed(), "the picture before the eye is pointed at");
        // On it, it is viewed.
        input.click([0.5, 0.5]);
        settle(&mut client, &mut input);
        let (part, [_, top, right, bottom]) = viewed_at(&mut client);
        assert_eq!(part, row[0].0);
        // On the one beside it, seen at the edge: that one.
        assert!(right < 0.98, "the next is in view: {right}");
        input.click([(right + 1.0) / 2.0, (top + bottom) / 2.0].map(|n| n as f32));
        settle(&mut client, &mut input);
        assert_eq!(viewing(&mut client).unwrap(), row[1].0);
        // The wall read on from there.
        press(&mut client, &mut input, Pad::RIGHT);
        settle(&mut client, &mut input);
        let (part, [_, top, ..]) = viewed_at(&mut client);
        assert_eq!(part, row[2].0);
        // Off any picture, the one viewed whole: left.
        input.click([0.5, top as f32 / 2.0]);
        update(&mut client, &mut input);
        assert_eq!(viewing(&mut client).unwrap(), Value::Null);
        assert!(!client.controls_lent());
    }

    #[test]
    fn near_a_click_goes_whole_even_on_a_neighbour_in_view_and_whole_goes_to_it() {
        let (mut client, mut input, row) = before_a_row();
        client.command_json(&format!(
            r#"{{"type":"items.view","part":{},"near":1.05}}"#,
            row[0].0
        ));
        settle(&mut client, &mut input);
        let (near, [_, top, right, bottom]) = detail_of(&mut client);
        assert!(
            near.is_near() && right < 0.98,
            "the next is in view: {near:?} {right}"
        );
        // Near, a click on the one beside it brings the one viewed whole.
        input.click([(right + 1.0) / 2.0, (top + bottom) / 2.0].map(|n| n as f32));
        settle(&mut client, &mut input);
        let said = events(&mut client)
            .into_iter()
            .rev()
            .find(|event| event["type"] == "items.viewing")
            .expect("a view said");
        assert_eq!(said["part"], row[0].0);
        assert_eq!(said["near"], 1.0);
        let [top, right, bottom] = [1, 2, 3].map(|i| said["at"][i].as_f64().unwrap());
        // Whole, a click on it goes to it.
        input.click([(right + 1.0) / 2.0, (top + bottom) / 2.0].map(|n| n as f32));
        settle(&mut client, &mut input);
        assert_eq!(viewing(&mut client).unwrap(), row[1].0);
    }

    /// The thing and the face of the offer `id` within reach, as an agent
    /// reads its offers.
    fn face_of(client: &mut Client, id: u64) -> Option<(&'static str, Face)> {
        client.command_json(r#"{"type":"offers"}"#);
        client
            .drain_events()
            .into_iter()
            .find_map(|event| match event {
                Event::Offers { offers } => offers
                    .iter()
                    .find(|offer| offer.prompt.id == id)
                    .map(|offer| (offer.prompt.thing, offer.prompt.face)),
                _ => None,
            })
    }

    #[test]
    fn a_picture_is_offered_by_a_badge_of_an_eye_a_video_of_play_and_viewed_by_its_card() {
        let (mut client, mut input, _) = before_a_row();
        update(&mut client, &mut input);
        let badge = Face::Badge(Icon::Eye);
        assert_eq!(
            face_of(&mut client, OFFER_VIEW),
            Some((word::PICTURE, badge))
        );
        client.command_json(r#"{"type":"act"}"#);
        settle(&mut client, &mut input);
        assert_eq!(face_of(&mut client, OFFER_VIEW), None);
        let leave = Some((word::PICTURE, Face::Card));
        assert_eq!(face_of(&mut client, OFFER_LEAVE), leave);
        // A video, alone before the body: by play.
        let mut client = crate::tests::client();
        update(&mut client, &mut input);
        let media = format!(
            r#"{{"width":320,"height":240,"millis":1500,"thumb":"asset://{}.webp","low":"asset://{}.webp","full":"asset://{}.mp4"}}"#,
            "0a".repeat(32),
            "0b".repeat(32),
            "0c".repeat(32)
        );
        client.command_json(&format!(
            r#"{{"type":"items.take","item":"video","media":{media},"ahead":true}}"#
        ));
        update(&mut client, &mut input);
        let at = client.parts().all().next().unwrap().2.pose.at;
        let h = at[2] + 0.8 / topology::BLOCK_M;
        client.command_json(&format!(
            r#"{{"type":"items.set","at":[{},{},{h}]}}"#,
            at[0], at[1]
        ));
        client.command_json(r#"{"type":"items.edit","on":false}"#);
        update(&mut client, &mut input);
        // The ground drawn, so a line of sight goes over it.
        client.settled_frame();
        update(&mut client, &mut input);
        let badge = Face::Badge(Icon::Play);
        assert_eq!(face_of(&mut client, OFFER_VIEW), Some((word::VIDEO, badge)));
    }

    /// What the card of the picture viewed says under its verbs, as an
    /// agent reads its offers.
    fn hint_of(client: &mut Client) -> Option<&'static str> {
        client.command_json(r#"{"type":"offers"}"#);
        client
            .drain_events()
            .into_iter()
            .find_map(|event| match event {
                Event::Offers { offers } => offers
                    .iter()
                    .find(|offer| offer.prompt.id == OFFER_LEAVE)
                    .and_then(|offer| offer.prompt.hint),
                _ => None,
            })
    }

    /// How near the picture last said viewed is seen, its point on the
    /// clear part's middle, and where it lies on the view, in the events
    /// drained.
    fn detail_of(client: &mut Client) -> (Detail, [f64; 4]) {
        let event = events(client)
            .into_iter()
            .rev()
            .find(|event| event["type"] == "items.viewing")
            .expect("a view said");
        let number = |value: &Value| value.as_f64().unwrap();
        let detail = Detail {
            near: number(&event["near"]),
            middle: [0, 1].map(|i| number(&event["middle"][i])),
        };
        (detail, [0, 1, 2, 3].map(|i| number(&event["at"][i])))
    }

    /// How far before the plane of `quad` the eye ends, metres.
    fn away_of(client: &mut Client, quad: &DAffine3) -> f64 {
        let out = quad.matrix3.x_axis.cross(quad.matrix3.y_axis).normalize();
        (eye_of(client).0 - quad.translation).dot(out).abs()
    }

    #[test]
    fn a_click_on_the_picture_nears_it_there_again_brings_it_whole_and_off_it_leaves() {
        let (mut client, mut input, row) = before_a_row();
        update(&mut client, &mut input);
        input.click([0.5, 0.5]);
        settle(&mut client, &mut input);
        let (_, [left, top, right, bottom]) = viewed_at(&mut client);
        let quad = quad_of(&mut client, row[0]);
        let whole_m = away_of(&mut client, &quad);
        // Its card says the wheel or a click brings it closer.
        assert_eq!(hint_of(&mut client), Some(word::CLOSER));
        // On it, a third of the way across and down: near about there.
        let at = [left + (right - left) / 3.0, top + (bottom - top) / 3.0];
        input.click(at.map(|n| n as f32));
        settle(&mut client, &mut input);
        let (near, [l, t, r, b]) = detail_of(&mut client);
        assert!(near.near >= CLICK_NEAR, "{near:?}");
        assert!(client.controls_lent(), "still viewed");
        // Near, that a drag slides it and a click brings it whole.
        assert_eq!(hint_of(&mut client), Some(word::WHOLE));
        // What was clicked stays under the pointer.
        let under = [(at[0] - l) / (r - l), (at[1] - t) / (b - t)];
        assert!((under[0] - 1.0 / 3.0).abs() < 1e-3 && (under[1] - 1.0 / 3.0).abs() < 1e-3);
        // The eye stood nearer, square to it still.
        let close_m = away_of(&mut client, &quad);
        assert!(
            (close_m - whole_m / near.near).abs() < 1e-3,
            "{close_m} {whole_m}"
        );
        let out = quad.matrix3.x_axis.cross(quad.matrix3.y_axis).normalize();
        assert!(eye_of(&mut client).1.dot(-out) > 0.999_999);
        // On it again: whole, and the card says closer again.
        input.click([0.5, 0.5]);
        settle(&mut client, &mut input);
        assert_eq!(detail_of(&mut client).0, Detail::WHOLE);
        assert_eq!(hint_of(&mut client), Some(word::CLOSER));
        assert!((away_of(&mut client, &quad) - whole_m).abs() < 1e-6);
        // Near, a click off it brings it whole; whole, one off it leaves.
        input.click(at.map(|n| n as f32));
        settle(&mut client, &mut input);
        assert!(detail_of(&mut client).0.near > 1.0);
        let off = [0.5, top as f32 / 2.0];
        input.click(off);
        settle(&mut client, &mut input);
        assert_eq!(detail_of(&mut client).0, Detail::WHOLE);
        assert!(client.controls_lent());
        input.click(off);
        update(&mut client, &mut input);
        assert_eq!(viewing(&mut client).unwrap(), Value::Null);
        assert!(!client.controls_lent());
    }

    #[test]
    fn the_wheel_nears_about_the_pointer_a_drag_slides_and_a_step_goes_on_whole() {
        let (mut client, mut input, row) = before_a_row();
        client.command_json(&format!(r#"{{"type":"items.view","part":{}}}"#, row[0].0));
        settle(&mut client, &mut input);
        assert!(
            client.reads_pointer(),
            "a view reads the pointer, each turn it holds"
        );
        let (_, [left, top, right, bottom]) = viewed_at(&mut client);
        let quad = quad_of(&mut client, row[0]);
        let whole_m = away_of(&mut client, &quad);
        // The lines that come twice as near, toward a point of it: twice as
        // large, at once, the point still under the pointer.
        let pointer = [left + (right - left) * 0.4, top + (bottom - top) * 0.6];
        input.pointer = Some(pointer.map(|n| n as f32));
        input.zoom_by(2.0);
        update(&mut client, &mut input);
        let (near, [l, t, r, b]) = detail_of(&mut client);
        assert!((near.near - 2.0).abs() < 1e-4, "{near:?}");
        let under = [(pointer[0] - l) / (r - l), (pointer[1] - t) / (b - t)];
        assert!(
            (under[0] - 0.4).abs() < 1e-4 && (under[1] - 0.6).abs() < 1e-4,
            "{under:?}"
        );
        assert!((away_of(&mut client, &quad) - whole_m / 2.0).abs() < 1e-3);
        // A drag a tenth of the view left: the picture with it, and still
        // viewed.
        input.drag = [-0.1, 0.0];
        update(&mut client, &mut input);
        let (_, [l2, ..]) = detail_of(&mut client);
        assert!((l2 - (l - 0.1)).abs() < 1e-4, "{l2} {l}");
        assert!(client.controls_lent());
        // Backed past whole, it is whole.
        input.zoom = -20.0;
        update(&mut client, &mut input);
        assert_eq!(detail_of(&mut client).0, Detail::WHOLE);
        // Near again, a step goes to the next whole.
        input.zoom = 5.0;
        update(&mut client, &mut input);
        assert!(detail_of(&mut client).0.near > 1.0);
        press(&mut client, &mut input, Pad::RIGHT);
        assert_eq!(viewing(&mut client).unwrap(), row[1].0);
        settle(&mut client, &mut input);
        let next = quad_of(&mut client, row[1]);
        assert!(
            (away_of(&mut client, &next) - whole_m).abs() < 1e-3,
            "whole"
        );
    }

    #[test]
    fn a_drag_and_the_wheel_in_one_turn_hold_what_was_under_the_pointer() {
        let (mut client, mut input, row) = before_a_row();
        client.command_json(&format!(
            r#"{{"type":"items.view","part":{},"near":2}}"#,
            row[0].0
        ));
        settle(&mut client, &mut input);
        let under = |[left, top, right, bottom]: [f64; 4], [x, y]: [f64; 2]| {
            [(x - left) / (right - left), (y - top) / (bottom - top)]
        };
        let from = [0.45, 0.5];
        let held = under(detail_of(&mut client).1, from);
        // Dragged as the wheel turns, in one turn: the point that was under
        // the pointer as it set off is under it where it ends.
        let drag = [0.05, 0.02];
        let to = [from[0] + drag[0], from[1] + drag[1]];
        input.pointer = Some(to.map(|n| n as f32));
        input.drag = drag.map(|n| n as f32);
        input.zoom_by(1.5);
        update(&mut client, &mut input);
        let (detail, at) = detail_of(&mut client);
        assert!((detail.near - 3.0).abs() < 1e-4, "{detail:?}");
        let now = under(at, to);
        assert!(
            (now[0] - held[0]).abs() < 1e-4 && (now[1] - held[1]).abs() < 1e-4,
            "{held:?} {now:?}"
        );
    }

    #[test]
    fn an_agent_sees_a_picture_close_by_how_near_and_where_held_within_the_bounds() {
        let (mut client, mut input, row) = before_a_row();
        client.command_json(&format!(
            r#"{{"type":"items.view","part":{},"near":3,"middle":[0.25,0.5]}}"#,
            row[1].0
        ));
        settle(&mut client, &mut input);
        let (said, _) = detail_of(&mut client);
        assert!((said.near - 3.0).abs() < 1e-6, "{said:?}");
        assert_eq!(said.middle, [0.25, 0.5]);
        // Asked again for the picture it views, it keeps how near it is.
        client.command_json(&format!(
            r#"{{"type":"items.view","part":{},"middle":[0.3,0.5]}}"#,
            row[1].0
        ));
        let (again, _) = detail_of(&mut client);
        assert!((again.near - 3.0).abs() < 1e-6, "{again:?}");
        assert!(
            (again.middle[0] - 0.3).abs() < 1e-6 && again.middle[1] == 0.5,
            "{again:?}"
        );
        // Nearer than a texel on two pixels, and past its edge: held, and
        // said so.
        client.command_json(r#"{"type":"items.view","near":100,"middle":[0,0]}"#);
        let (held, [left, top, ..]) = detail_of(&mut client);
        assert!(held.near > 3.0 && held.near < 100.0, "{held:?}");
        assert!(held.middle[0] > 0.0 && held.middle[1] > 0.0, "{held:?}");
        // The picture's top left corner on the clear part's.
        let [l, t, ..] = client.clear_part();
        assert!(
            (left - l).abs() < 1e-4 && (top - t).abs() < 1e-4,
            "{left} {top}"
        );
        // Near alone keeps the middle, held again.
        client.command_json(r#"{"type":"items.view","near":2}"#);
        let (two, _) = detail_of(&mut client);
        assert!((two.near - 2.0).abs() < 1e-6, "{two:?}");
        // A step takes no detail; nothing viewed, neither does a detail.
        client.command_json(r#"{"type":"items.view","step":1,"near":2}"#);
        client.command_json(r#"{"type":"act"}"#);
        settle(&mut client, &mut input);
        client.command_json(r#"{"type":"items.view","near":2}"#);
        let refused = client
            .drain_events()
            .into_iter()
            .filter(|event| matches!(event, Event::Rejected { .. }))
            .count();
        assert_eq!(refused, 2);
    }

    #[test]
    fn with_the_menu_open_a_picture_is_offered_nothing_and_a_click_picks_it() {
        let (mut client, mut input, row) = before_a_row();
        update(&mut client, &mut input);
        assert!(client.pointed(), "the picture before the eye is pointed at");
        // The menu open, the picture pointed at and within reach: nothing
        // is offered, and nothing is on the prompt.
        client.command_json(r#"{"type":"items.edit","on":true}"#);
        update(&mut client, &mut input);
        assert!(!client.pointed());
        client.command_json(r#"{"type":"offers"}"#);
        let offered = client
            .drain_events()
            .into_iter()
            .find_map(|event| match event {
                Event::Offers { offers } => Some(offers),
                _ => None,
            });
        assert_eq!(offered.map(|offers| offers.len()), Some(0));
        // A click on it picks it: the tool's, never a view.
        crate::tests::click(&mut client, [0.5, 0.5]);
        let said = events(&mut client);
        let picked = said
            .iter()
            .rev()
            .find(|e| e["type"] == "items.picked")
            .unwrap();
        assert_eq!(picked["id"], row[0].0);
        assert!(!said.iter().any(|e| e["type"] == "items.viewing"));
        assert!(!client.controls_lent());
    }

    #[test]
    fn an_agent_views_a_picture_however_far_and_it_is_drawn_there() {
        let (mut client, mut input, row) = before_a_row();
        // The last one taken three hundred metres along, past the reach
        // pictures are drawn in.
        client.command_json(r#"{"type":"items.edit","on":true}"#);
        client.command_json(&format!(r#"{{"type":"items.pick","id":{}}}"#, row[2].0));
        let at = client.parts().get(row[2]).unwrap().1.pose.at;
        let along = 300.0 / topology::BLOCK_M;
        client.command_json(&format!(
            r#"{{"type":"items.set","at":[{},{},{}]}}"#,
            at[0] + along,
            at[1],
            at[2]
        ));
        client.command_json(r#"{"type":"items.edit","on":false}"#);
        update(&mut client, &mut input);
        let far = client
            .host("items")
            .part_transform(row[2])
            .unwrap()
            .translation;
        assert!((far - client.host("items").body().position).length() > 295.0);
        // What is drawn is drawn round the eye: there while it views, by
        // the body once it is home.
        let [far, near] = [row[2], row[0]].map(|id| quad_of(&mut client, id).translation);
        let drawn = |client: &mut Client| {
            let frame = client.settled_frame();
            [far, near].map(|at| {
                (frame.pictures.iter())
                    .any(|draw| (draw.transform.translation - at).length() < 1e-6)
            })
        };
        assert_eq!(drawn(&mut client), [false, true], "too far to be drawn");
        client.command_json(&format!(r#"{{"type":"items.view","part":{}}}"#, row[2].0));
        settle(&mut client, &mut input);
        assert_eq!(viewing(&mut client).unwrap(), row[2].0);
        assert_eq!(
            drawn(&mut client),
            [true, false],
            "viewed, it is drawn there"
        );
        client.command_json(r#"{"type":"leave"}"#);
        settle(&mut client, &mut input);
        assert_eq!(drawn(&mut client), [false, true], "home");
    }

    #[test]
    fn a_click_viewing_from_afar_goes_to_the_one_drawn_beside() {
        let (mut client, mut input, row) = before_a_row();
        // The body three hundred metres back, still before them: past the
        // reach pictures are drawn and picked in round it.
        let first = quad_of(&mut client, row[0]);
        let out = first.matrix3.x_axis.cross(first.matrix3.y_axis).normalize();
        let feet = client.host("items").feet().point;
        let away = 300.0 / topology::BLOCK_M;
        let back = [[away, 0.0], [-away, 0.0], [0.0, away], [0.0, -away]]
            .into_iter()
            .any(|[u, v]| {
                client.teleport(topology::SurfacePoint::new(
                    feet.sector,
                    feet.u + u,
                    feet.v + v,
                ));
                update(&mut client, &mut input);
                let body = client.host("items").body().position;
                (body - first.translation).normalize().dot(out) > 0.9
            });
        assert!(back, "a way back from them");
        settle(&mut client, &mut input);
        let body = client.host("items").body().position;
        assert!((first.translation - body).length() > 295.0);
        client.command_json(&format!(r#"{{"type":"items.view","part":{}}}"#, row[0].0));
        settle(&mut client, &mut input);
        let (part, [_, top, right, bottom]) = viewed_at(&mut client);
        assert_eq!(part, row[0].0);
        // A click on the one beside it, seen at the edge, views it.
        assert!(right < 0.98, "the next is in view: {right}");
        input.click([(right + 1.0) / 2.0, (top + bottom) / 2.0].map(|n| n as f32));
        settle(&mut client, &mut input);
        assert_eq!(viewing(&mut client).unwrap(), row[1].0);
    }

    #[test]
    fn a_way_held_as_the_view_starts_steps_only_pressed_again() {
        let (mut client, mut input, row) = before_a_row();
        key(&mut input, Pad::RIGHT, true);
        update(&mut client, &mut input);
        client.command_json(&format!(r#"{{"type":"items.view","part":{}}}"#, row[0].0));
        settle(&mut client, &mut input);
        assert_eq!(viewing(&mut client).unwrap(), row[0].0, "it stays");
        key(&mut input, Pad::RIGHT, false);
        update(&mut client, &mut input);
        press(&mut client, &mut input, Pad::RIGHT);
        assert_eq!(viewing(&mut client).unwrap(), row[1].0);
    }

    #[test]
    fn the_ways_a_wall_steps_are_read_again_as_its_pictures_change() {
        let (mut client, mut input, row) = before_a_row();
        client.command_json(&format!(r#"{{"type":"items.view","part":{}}}"#, row[0].0));
        settle(&mut client, &mut input);
        let reads = |client: &mut Client| said(client).1.map(|(_, reads)| reads);
        assert_eq!(reads(&mut client), Some(vec!["left", "right"]));
        client.host("items").remove_part(row[2]).unwrap();
        update(&mut client, &mut input);
        assert_eq!(reads(&mut client), None, "two of a row step as three do");
        client.host("items").remove_part(row[1]).unwrap();
        update(&mut client, &mut input);
        assert_eq!(reads(&mut client), Some(vec![]), "alone, it steps nowhere");
    }

    #[test]
    fn the_menu_opened_leaves_the_view() {
        let (mut client, mut input, row) = before_a_row();
        client.command_json(&format!(r#"{{"type":"items.view","part":{}}}"#, row[0].0));
        settle(&mut client, &mut input);
        assert!(client.controls_lent());
        client.command_json(r#"{"type":"items.edit","on":true}"#);
        update(&mut client, &mut input);
        assert_eq!(viewing(&mut client), Some(Value::Null), "said left");
        assert!(!client.controls_lent());
        assert!(client.pointing(), "the menu is open");
        // Viewed again, the menu closes.
        client.command_json(&format!(r#"{{"type":"items.view","part":{}}}"#, row[0].0));
        update(&mut client, &mut input);
        assert!(client.controls_lent() && !client.pointing());
    }

    #[test]
    fn a_view_that_ends_unasked_is_no_game_stopped() {
        let (mut client, mut input, row) = before_a_row();
        client.command_json(&format!(r#"{{"type":"items.view","part":{}}}"#, row[0].0));
        settle(&mut client, &mut input);
        // Stepped along by the stick's key, then the picture viewed taken
        // away by someone else.
        press(&mut client, &mut input, Pad::RIGHT);
        settle(&mut client, &mut input);
        let viewed = viewing(&mut client)
            .and_then(|part| part.as_u64())
            .expect("viewing");
        client.host("items").remove_part(PartId(viewed)).unwrap();
        settle(&mut client, &mut input);
        assert!(!client.controls_lent());
        // Told no game stopped, and the same key walks at once.
        assert_eq!(crate::tests::stopped(&mut client), Some(false));
        let right = Pad::RIGHT.keys().next().unwrap();
        crate::tests::press(&client, &mut input, right, true);
        assert!(input.held(Key::Right), "the key walks");
    }

    #[test]
    fn a_picture_behind_a_partition_is_not_offered_through_it_and_is_viewed_from_its_side() {
        let (mut client, mut input, row) = before_a_row();
        let pose = |client: &Client, id: PartId| client.parts().get(id).unwrap().1.pose;
        let first = pose(&client, row[0]);
        let feet = client.host("items").feet().point;
        // Its out toward the body, in the flat frame.
        let out = first.rotation * DVec3::Y;
        let toward = (feet.u - first.at[0]) * out.x + (feet.v - first.at[1]) * out.y;
        let out = out * toward.signum();
        let behind = |back: f64, h: f64| {
            let [u, v, up] = first.at;
            [u - out.x * back, v - out.y * back, up + h]
        };
        // A partition just before the first picture, as wide as it, the
        // first now hung on its far face, the second clear of it.
        client.command_json(r#"{"type":"items.edit","on":true}"#);
        client.command_json(r#"{"type":"items.take","item":"cube","ahead":true}"#);
        let [u, v, h] = behind(-0.3, -2.0);
        client.command_json(&format!(
            r#"{{"type":"items.set","at":[{u},{v},{h}],"rotation":{:?},"scale":[3.2,0.2,8]}}"#,
            crate::degrees(first.rotation)
        ));
        client.command_json(r#"{"type":"items.edit","on":false}"#);
        update(&mut client, &mut input);
        let camera = client.settled_frame().camera;
        let seen = Eye {
            position: camera.position,
            rotation: camera.rotation,
            ..eye(16.0 / 9.0, [0.0, 0.0, 1.0, 1.0])
        };
        let host = client.host("items");
        let body = host.body().position;
        let quad = |id: PartId| Hung::of(&host, id).unwrap().quad;
        // The one behind is within reach and the most before the eye: but
        // for the partition, it would be offered.
        let before = |id: PartId| {
            (quad(id).translation - seen.position)
                .normalize()
                .dot(seen.rotation * DVec3::NEG_Z)
        };
        assert!((nearest(&quad(row[0]), body) - body).length() <= OFFER_REACH_M);
        assert!(before(row[0]) > before(row[1]));
        // The one the eye sees is offered instead.
        assert_eq!(near(&host, &seen).map(|(id, _)| id), Some(row[1]));
        // Viewed all the same, the eye looks at it from its own side, never
        // at the partition.
        let hidden = quad(row[0]);
        let facing_body = Hung {
            quad: Hung { quad: hidden }.seen(Hung { quad: hidden }.side_of(body)),
        }
        .faces();
        client.command_json(&format!(r#"{{"type":"items.view","part":{}}}"#, row[0].0));
        settle(&mut client, &mut input);
        let (eye, _) = eye_of(&mut client);
        assert!((eye - hidden.translation).dot(facing_body) < 0.0, "{eye}");
        let host = client.host("items");
        assert!(sees(&host, eye, row[0], hidden.translation));
    }

    /// A wall of cells 8 m wide and 5.5 m tall 1.25 m before the body, its
    /// eye at its head, and on it pictures hung by their middle
    /// `[across, up]` from the wall's foot in front of the body and their
    /// size `[wide, tall]`, metres; with `room`, the rest of a room of
    /// cells round the body, 3 m deep and open to the sky. The pictures'
    /// names in that order, and how far the room's far wall stands, or
    /// would, from the pictures' plane.
    fn on_a_wall(hung: &[[f64; 4]], room: bool) -> (Client, Input, Vec<PartId>, f64) {
        let mut client = client();
        let mut input = Input::default();
        update(&mut client, &mut input);
        client.pose(0.0, 0.0, 0.0);
        update(&mut client, &mut input);
        let mut host = client.host("items");
        let feet = host.feet();
        let body = host.body();
        // The room's axes, the ones of the cells nearest the body's facing.
        let ahead = host.feet_at(body.position + body.facing).point;
        let [du, dv] = [ahead.u - feet.point.u, ahead.v - feet.point.v];
        let [ax, ay] = match du.abs() > dv.abs() {
            true => [du.signum() as i32, 0],
            false => [0, dv.signum() as i32],
        };
        // Across, to the body's right, up being out of the ground.
        let [sx, sy] = [ay, -ax];
        let [bx, by] = [feet.point.u.floor() as i32, feet.point.v.floor() as i32];
        let column = |a: i32, s: i32| [bx + a * ax + s * sx, by + a * ay + s * sy];
        let floor = host.ground(feet.seat, feet.point).floor() as i32;
        // Cells deep, along the facing from the body's column: the wall
        // before it at 3, behind it at -4; across, its sides at -9 and 8.
        let [front, back, left, right, tall] = [3, -4, -9, 8, 11];
        for [a, s] in [[back, left], [back, right], [front, left], [front, right]] {
            let [u, v] = column(a, s).map(f64::from);
            let point = topology::SurfacePoint::new(feet.point.sector, u + 0.5, v + 0.5);
            host.open(feet.seat, point).expect("a volume");
        }
        let wall = |a: [i32; 2], b: [i32; 2]| {
            let ([x0, y0], [x1, y1]) = (column(a[0], a[1]), column(b[0], b[1]));
            voxel::Gesture::Create {
                span: voxel::Span::between([x0, y0, floor], [x1, y1, floor + tall]),
                paint: 0,
            }
        };
        let walls = [
            wall([front, left], [front, right]),
            wall([back, left], [back, right]),
            wall([back, left], [front, left]),
            wall([back, right], [front, right]),
        ];
        let walls = match room {
            true => &walls[..],
            false => &walls[..1],
        };
        assert_eq!(host.apply(feet.seat, walls), Ok(true));
        let ground = host.ground(feet.seat, feet.point);
        // The face of the wall before the body, between its cells and the
        // room's, in the flat frame: across it from the body's column.
        let face = |s: f64| {
            let centre = |a: f64| {
                [
                    f64::from(bx) + 0.5 + a * f64::from(ax) + s * f64::from(sx),
                    f64::from(by) + 0.5 + a * f64::from(ay) + s * f64::from(sy),
                ]
            };
            centre(f64::from(front) - 0.5)
        };
        // A picture's front is its -y, turned to face the room.
        let turn = f64::from(-ax).atan2(f64::from(ay)).to_degrees();
        let hex = |byte: &str| byte.repeat(32);
        let media = format!(
            r#"{{"width":3000,"height":2000,"thumb":"asset://{}.webp","low":"asset://{}.webp","full":"asset://{}.jpg"}}"#,
            hex("01"),
            hex("02"),
            hex("03")
        );
        let mut ids = Vec::new();
        for &[across, up, wide, tall] in hung {
            client.command_json(&format!(
                r#"{{"type":"items.take","item":"picture","media":{media},"ahead":true}}"#
            ));
            update(&mut client, &mut input);
            let deep = 0.02;
            let [u, v] = face(across / topology::BLOCK_M);
            // Its back on the wall, its bottom where its middle asks.
            let [u, v] = [
                u - f64::from(ax) * deep / 2.0,
                v - f64::from(ay) * deep / 2.0,
            ];
            let h = ground + (up - tall / 2.0) / topology::BLOCK_M;
            client.command_json(&format!(
                r#"{{"type":"items.set","at":[{u},{v},{h}],"rotation":[0,0,{turn}],"scale":[{},{deep},{}]}}"#,
                wide / topology::BLOCK_M,
                tall / topology::BLOCK_M,
            ));
            update(&mut client, &mut input);
            let newest = client.parts().all().map(|(id, ..)| id).max().unwrap();
            ids.push(newest);
        }
        client.command_json(r#"{"type":"items.edit","on":false}"#);
        update(&mut client, &mut input);
        client.settled_frame();
        let far_m = f64::from(front - back - 1) * topology::BLOCK_M;
        (client, input, ids, far_m)
    }

    /// What the middle of the view meets first of what it draws: the part
    /// and how far along, or `None` for a cell or the ground, and the point
    /// met, if anything is.
    fn met_in_the_middle(client: &mut Client) -> (Option<PartId>, Option<DVec3>) {
        let camera = client.settled_frame().camera;
        let toward = camera.rotation * DVec3::NEG_Z;
        let from = camera.position + toward * f64::from(camera.near);
        let host = client.host("items");
        let part = host.seen(from, toward);
        let reach_m = part.map_or(1e4, |(_, away_m)| away_m);
        let clear_m = host.clear_m(from, toward, reach_m);
        match part {
            Some((id, away_m)) if clear_m >= away_m => (Some(id), Some(from + toward * away_m)),
            _ if clear_m < reach_m => (None, Some(from + toward * clear_m)),
            _ => (None, None),
        }
    }

    #[test]
    fn a_picture_wider_than_its_room_is_deep_is_seen_whole_from_beyond_its_far_wall() {
        let (mut client, mut input, hung, far_m) = on_a_wall(&[[0.0, 2.5, 6.0, 4.0]], true);
        let picture = hung[0];
        let quad = quad_of(&mut client, picture);
        let out = quad.matrix3.x_axis.cross(quad.matrix3.y_axis).normalize();
        let off_plane = |at: DVec3| (at - quad.translation).dot(out);
        client.command_json(&format!(r#"{{"type":"items.view","part":{}}}"#, picture.0));
        // Every frame of the way back the eye never draws the far wall's
        // back: what the middle meets first is no farther from the picture
        // than the room is deep.
        for _ in 0..40 {
            update(&mut client, &mut input);
            if let (_, Some(met)) = met_in_the_middle(&mut client) {
                assert!(off_plane(met) < far_m - 0.01, "{}", off_plane(met));
            }
        }
        let (eye, ahead) = eye_of(&mut client);
        assert!(ahead.dot(-out) > 0.999_999, "square to it: {ahead}");
        assert!(
            off_plane(eye) > far_m + topology::BLOCK_M,
            "it stands back past the far wall: {}",
            off_plane(eye)
        );
        assert_eq!(met_in_the_middle(&mut client).0, Some(picture));
    }

    #[test]
    fn from_beyond_the_far_wall_a_click_and_a_step_go_to_the_picture_beside() {
        let (mut client, mut input, hung, far_m) =
            on_a_wall(&[[-1.45, 2.5, 2.5, 4.0], [1.45, 2.5, 2.5, 4.0]], true);
        let quad = quad_of(&mut client, hung[0]);
        let out = quad.matrix3.x_axis.cross(quad.matrix3.y_axis).normalize();
        let off_plane = |at: DVec3| (at - quad.translation).dot(out);
        // Across and back, never the far wall's back in the middle.
        let across = |client: &mut Client, input: &mut Input, to: PartId| {
            for _ in 0..40 {
                update(client, input);
                if let (_, Some(met)) = met_in_the_middle(client) {
                    assert!(off_plane(met) < far_m - 0.01, "{}", off_plane(met));
                }
            }
            assert_eq!(met_in_the_middle(client).0, Some(to));
            assert!(off_plane(eye_of(client).0) > far_m + topology::BLOCK_M);
        };
        client.command_json(&format!(r#"{{"type":"items.view","part":{}}}"#, hung[0].0));
        across(&mut client, &mut input, hung[0]);
        let (part, [_, top, right, bottom]) = viewed_at(&mut client);
        assert_eq!(part, hung[0].0);
        // The one beside, seen at the edge past the wall the eye stands
        // behind: a click on it views it.
        assert!(right < 0.98, "the next is in view: {right}");
        input.click([(right + 1.0) / 2.0, (top + bottom) / 2.0].map(|n| n as f32));
        update(&mut client, &mut input);
        assert_eq!(viewing(&mut client).unwrap(), hung[1].0);
        across(&mut client, &mut input, hung[1]);
        // And the step back along the wall.
        press(&mut client, &mut input, Pad::LEFT);
        assert_eq!(viewing(&mut client).unwrap(), hung[0].0);
        across(&mut client, &mut input, hung[0]);
    }

    /// The near plane of the eye as drawn, metres.
    fn near_of(client: &mut Client) -> f64 {
        f64::from(client.settled_frame().camera.near)
    }

    #[test]
    fn with_nothing_between_the_eye_draws_as_a_body_does_on_its_way_and_at_rest() {
        let (mut client, mut input, hung, _) = on_a_wall(&[[0.0, 2.5, 6.0, 4.0]], false);
        let body = near_of(&mut client);
        client.command_json(&format!(r#"{{"type":"items.view","part":{}}}"#, hung[0].0));
        for _ in 0..40 {
            update(&mut client, &mut input);
            assert_eq!(near_of(&mut client), body);
        }
        assert_eq!(met_in_the_middle(&mut client).0, Some(hung[0]));
    }

    #[test]
    fn a_part_before_the_picture_is_not_drawn_over_it_and_the_room_round_it_is() {
        let (mut client, mut input, hung, far_m) = on_a_wall(&[[0.0, 2.5, 6.0, 4.0]], true);
        let quad = quad_of(&mut client, hung[0]);
        let out = quad.matrix3.x_axis.cross(quad.matrix3.y_axis).normalize();
        let off_plane = |at: DVec3| (at - quad.translation).dot(out);
        // A cube a metre and a half before the picture's middle.
        client.command_json(r#"{"type":"items.take","item":"cube","ahead":true}"#);
        update(&mut client, &mut input);
        let flat = client.host("items").feet_at(quad.translation + out * 1.5);
        let ground = client.host("items").ground(flat.seat, flat.point);
        let h = ground + (2.5 - 0.5) / topology::BLOCK_M;
        client.command_json(&format!(
            r#"{{"type":"items.set","at":[{},{},{h}],"scale":[2,2,2]}}"#,
            flat.point.u, flat.point.v
        ));
        client.command_json(r#"{"type":"items.edit","on":false}"#);
        update(&mut client, &mut input);
        client.command_json(&format!(r#"{{"type":"items.view","part":{}}}"#, hung[0].0));
        for _ in 0..40 {
            update(&mut client, &mut input);
        }
        assert_eq!(met_in_the_middle(&mut client).0, Some(hung[0]));
        // Drawn from just past the cube's side toward the eye, 2 m off the
        // picture, its other sides turned away: no nearer the picture, so
        // the room between stands as built.
        let drawn_m = off_plane(eye_of(&mut client).0) - near_of(&mut client);
        assert!(
            drawn_m > 2.0 - 2.0 * PAST_M && drawn_m < 2.0,
            "drawn from {drawn_m} m off the picture"
        );
        assert!(drawn_m < far_m);
    }

    #[test]
    fn a_lone_picture_reads_no_ways() {
        let (mut client, mut input, row) = before_a_row();
        // The other two taken away.
        client.command_json(r#"{"type":"items.edit","on":true}"#);
        for id in &row[1..] {
            client.command_json(&format!(r#"{{"type":"items.pick","id":{}}}"#, id.0));
            client.command_json(r#"{"type":"items.remove"}"#);
        }
        client.command_json(r#"{"type":"items.edit","on":false}"#);
        update(&mut client, &mut input);
        assert_eq!(client.parts().all().count(), 1);
        client.command_json(&format!(r#"{{"type":"items.view","part":{}}}"#, row[0].0));
        settle(&mut client, &mut input);
        assert_eq!(
            said(&mut client),
            (Some(row[0].0.into()), Some((Some("items".into()), vec![])))
        );
    }

    #[test]
    fn the_card_hangs_in_the_middle_of_what_the_view_shows_of_the_picture() {
        // An eye three metres before the wall, looking at it, up `+z`.
        let at = |x: f64| Eye {
            position: DVec3::new(x, -3.0, 1.5),
            rotation: DQuat::from_rotation_x(core::f64::consts::FRAC_PI_2),
            ..eye(1.0, [0.0, 0.0, 1.0, 1.0])
        };
        let quad = hung(0.0, 1.5, 1.0, 1.0);
        assert!((card_on(&quad, &at(0.0)) - quad.translation).length() < 1e-9);
        // Two metres wide, half past the right edge of the view: on the
        // half shown, in its middle.
        let edge = 3.0 * libm::tan(0.5);
        let half_off = hung(edge, 1.5, 2.0, 1.0);
        let card = card_on(&half_off, &at(0.0));
        assert!(
            (card - DVec3::new(edge - 0.5, 0.0, 1.5)).length() < 1e-9,
            "{card}"
        );
        // Wholly out of the view, or behind the eye: its middle.
        let behind = hung(0.0, 1.5, 1.0, 1.0);
        let past = Eye {
            position: DVec3::new(0.0, 3.0, 1.5),
            ..at(0.0)
        };
        assert_eq!(card_on(&behind, &past), behind.translation);
    }

    #[test]
    fn the_nearest_point_of_a_picture_is_on_it() {
        let quad = hung(0.0, 1.5, 2.0, 1.0);
        let nearest = |x, y, z| nearest(&quad, DVec3::new(x, y, z));
        assert!((nearest(0.3, -2.0, 1.4) - DVec3::new(0.3, 0.0, 1.4)).length() < 1e-9);
        assert!((nearest(5.0, -2.0, 0.0) - DVec3::new(1.0, 0.0, 1.0)).length() < 1e-9);
    }

    /// A wall facing `-y`: five pictures along it, one hung lower in a
    /// row under them, one far along, one on a wall at right angles, one
    /// on a wall two metres before it, and one on its far side, faced the
    /// other way.
    fn gallery() -> Vec<(PartId, Hung)> {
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

    /// The wall `from` hangs on, among `pictures`, as one at `body` sees
    /// it.
    fn wall_of(from: u64, side: Side, pictures: &[(PartId, Hung)]) -> Wall {
        let viewed = *pictures.iter().find(|(id, _)| id.0 == from).unwrap();
        Wall::of(viewed, side, pictures)
    }

    proptest::proptest! {
        /// On any wall, its pictures moved off it, turned on it and every
        /// way a little, scaled: each picture is the neighbour of those that
        /// are its neighbours, and the wall is one set, read in one order
        /// from each of its pictures, before it or behind it, however far
        /// off its plane each stands.
        #[test]
        fn a_wall_is_one_set_in_one_order_from_each_of_its_pictures(
            placed in proptest::collection::vec(
                (
                    -6.0f64..6.0,
                    -0.5f64..0.5,
                    0.0f64..4.0,
                    proptest::array::uniform2(0.3f64..2.5),
                    -0.2f64..0.2,
                    proptest::sample::select(vec![0.0, 0.1, FRAC_PI_4, FRAC_PI_2, PI]),
                ),
                2..10,
            ),
        ) {
            let pictures: Vec<(PartId, Hung)> = placed
                .iter()
                .enumerate()
                .map(|(i, &(x, off, z, [wide, tall], yaw, turn))| {
                    let quad = hung(0.0, 0.0, wide, tall);
                    let turned = DQuat::from_rotation_z(yaw) * DQuat::from_axis_angle(DVec3::NEG_Y, turn);
                    let quad = DAffine3 {
                        matrix3: DMat3::from_quat(turned) * quad.matrix3,
                        translation: DVec3::new(x, off, z),
                    };
                    (PartId(i as u64 + 1), Hung { quad })
                })
                .collect();
            for (a, one) in &pictures {
                for (b, other) in &pictures {
                    proptest::prop_assert_eq!(
                        neighbours(one, other),
                        neighbours(other, one),
                        "{} and {}", a.0, b.0
                    );
                }
            }
            for side in [Side::Front, Side::Behind] {
                for (a, _) in &pictures {
                    let wall = wall_of(a.0, side, &pictures);
                    for (b, _) in &pictures {
                        let from_b = wall_of(b.0, side, &pictures);
                        let has = |wall: &Wall, id: &PartId| wall.order().contains(&id.0);
                        proptest::prop_assert_eq!(has(&wall, b), has(&from_b, a), "{} and {}", a.0, b.0);
                        if has(&wall, b) {
                            proptest::prop_assert_eq!(wall.order(), from_b.order());
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_picture_yawed_a_little_beside_another_is_its_neighbour_from_both() {
        let one = Hung {
            quad: hung(0.0, 1.5, 1.2, 1.2),
        };
        let yawed = Hung {
            quad: DAffine3 {
                matrix3: DMat3::from_rotation_z(9f64.to_radians())
                    * hung(0.0, 0.0, 1.2, 1.2).matrix3,
                translation: DVec3::new(2.0, 0.0, 1.5),
            },
        };
        assert!(neighbours(&one, &yawed));
        assert!(neighbours(&yawed, &one));
    }

    const EVERY_WAY: Pad =
        Pad::from_bits(Pad::LEFT.bits() | Pad::RIGHT.bits() | Pad::UP.bits() | Pad::DOWN.bits());

    #[test]
    fn a_wall_is_its_pictures_neighbour_to_neighbour_in_reading_order() {
        // Not the one far along, at right angles, before it or on its far
        // side; the same set from any of its own.
        let wall = wall_of(3, Side::Front, &gallery());
        assert_eq!(wall.order(), [1, 2, 3, 4, 6, 5]);
        assert_eq!(
            wall_of(5, Side::Front, &gallery()).order(),
            [1, 2, 3, 4, 6, 5]
        );
        let step = |from, way| wall.step(PartId(from), way).map(|id| id.0);
        let rise = |from, way| wall.rise(PartId(from), way).map(|id| id.0);
        assert_eq!(step(3, 1), Some(4));
        assert_eq!(step(3, -1), Some(2));
        assert_eq!(step(6, 1), Some(5), "on to the next row");
        assert_eq!((step(1, -1), step(5, 1)), (None, None), "no wrap");
        // Up and down: the nearest above or below, never one beside.
        assert_eq!(rise(5, 1), Some(4));
        assert_eq!(rise(3, -1), Some(5));
        assert_eq!(rise(3, 1), None);
        assert_eq!(wall.reads(), EVERY_WAY);
        // The one far along is a wall of its own: a lone picture reads no
        // ways.
        let alone = wall_of(9, Side::Front, &gallery());
        assert_eq!(alone.order(), [9]);
        assert_eq!(alone.reads(), Pad::NONE);
        assert_eq!(alone.step(PartId(9), 1), None);
    }

    #[test]
    fn seen_from_behind_the_wall_reads_the_other_way() {
        let wall = wall_of(3, Side::Behind, &gallery());
        assert_eq!(wall.order(), [6, 4, 3, 2, 1, 5]);
        assert_eq!(
            wall.step(PartId(3), 1),
            Some(PartId(2)),
            "its right is the front's left"
        );
    }

    #[test]
    fn a_picture_hung_over_a_row_is_reached_and_left_by_every_key() {
        // Three square ones in a row, and an upright one over the middle.
        let at = |id, x, z, wide, tall| {
            (
                PartId(id),
                Hung {
                    quad: hung(x, z, wide, tall),
                },
            )
        };
        let pictures = [
            at(1, -1.2, 1.5, 1.0, 1.0),
            at(2, 0.0, 1.5, 1.0, 1.0),
            at(3, 1.2, 1.5, 1.0, 1.0),
            at(4, 0.0, 2.95, 1.0, 1.5),
        ];
        let wall = wall_of(2, Side::Front, &pictures);
        assert_eq!(wall.order(), [4, 1, 2, 3]);
        let step = |from, way| wall.step(PartId(from), way).map(|id| id.0);
        let rise = |from, way| wall.rise(PartId(from), way).map(|id| id.0);
        // Left from the row's first reaches it, right leaves it.
        assert_eq!((step(1, -1), step(4, 1)), (Some(4), Some(1)));
        // Up from any of the row reaches it, down leaves it for the one
        // under it.
        for below in [1, 2, 3] {
            assert_eq!(rise(below, 1), Some(4));
        }
        assert_eq!((rise(4, -1), rise(4, 1)), (Some(2), None));
        assert_eq!(wall.reads(), EVERY_WAY);
    }

    #[test]
    fn a_grid_reads_row_by_row_and_up_and_down_keep_the_column() {
        // Three rows of four, a metre square, a quarter apart.
        let pictures: Vec<(PartId, Hung)> = (0..3u64)
            .flat_map(|row| {
                (0..4u64).map(move |column| {
                    let quad = hung(column as f64 * 1.25, 3.0 - row as f64 * 1.25, 1.0, 1.0);
                    (PartId(1 + row * 4 + column), Hung { quad })
                })
            })
            .collect();
        let wall = wall_of(6, Side::Front, &pictures);
        assert_eq!(wall.order(), (1..=12).collect::<Vec<_>>());
        assert_eq!(wall.rise(PartId(6), 1), Some(PartId(2)));
        assert_eq!(wall.rise(PartId(6), -1), Some(PartId(10)));
        assert_eq!(
            wall.step(PartId(4), 1),
            Some(PartId(5)),
            "on to the next row"
        );
        assert_eq!(wall.reads(), EVERY_WAY);
        // One row alone reads along it only.
        assert_eq!(
            wall_of(2, Side::Front, &pictures[..4]).reads(),
            Pad::LEFT | Pad::RIGHT
        );
    }

    #[test]
    fn a_mosaic_reads_a_tall_picture_with_the_rows_it_spans() {
        // A tall one spanning two rows, then two columns of two beside it.
        let at = |id, x, z, tall| {
            (
                PartId(id),
                Hung {
                    quad: hung(x, z, 1.0, tall),
                },
            )
        };
        let pictures = [
            at(1, 0.0, 1.5, 2.2),
            at(2, 1.2, 2.05, 1.0),
            at(3, 1.2, 0.95, 1.0),
            at(4, 2.4, 2.05, 1.0),
            at(5, 2.4, 0.95, 1.0),
        ];
        let wall = wall_of(1, Side::Front, &pictures);
        assert_eq!(wall.order(), [1, 2, 3, 4, 5]);
        assert_eq!(wall.rise(PartId(3), 1), Some(PartId(2)));
        assert_eq!(wall.rise(PartId(1), 1), None, "beside it, not over it");
    }

    /// [`hung`] on a wall bent over a world `radius` metres round, as its
    /// ground is: each picture's up leans from its neighbour's, so two
    /// hung level are not level in each other's sight.
    fn bent(x: f64, z: f64, wide: f64, tall: f64, radius: f64) -> DAffine3 {
        let centre = DVec3::NEG_Z * radius;
        DAffine3::from_translation(centre)
            * DAffine3::from_rotation_y(x / radius)
            * DAffine3::from_translation(-centre)
            * hung(0.0, z, wide, tall)
    }

    #[test]
    fn a_mosaic_reads_one_order_from_each_of_its_pictures_on_a_round_world() {
        // Two tall ones at the ends; between them columns of two, and a
        // wide one under two side by side; three over the first two
        // columns. From its left edge and its bottom, metres.
        let mosaic = [
            (1, 0.0, 0.0, 1.4625, 2.6),
            (2, 1.6625, 0.0, 1.8, 1.2),
            (3, 1.6625, 1.4, 2.4, 1.2),
            (4, 3.6625, 0.0, 1.2, 1.2),
            (5, 4.2625, 1.4, 0.8, 1.2),
            (6, 5.2625, 0.0, 2.1333, 1.6),
            (7, 5.2625, 1.8, 0.8, 0.8),
            (8, 6.2625, 1.8, 1.2, 0.8),
            (9, 7.6625, 0.0, 1.4625, 2.6),
            (10, 0.0, 2.8, 1.6, 0.8),
            (11, 1.8, 2.8, 0.6667, 1.0),
            (12, 2.6667, 2.8, 0.8, 0.8),
        ];
        let pictures: Vec<(PartId, Hung)> = mosaic
            .iter()
            .map(|&(id, left, bottom, wide, tall)| {
                let quad = bent(left + wide / 2.0, bottom + tall / 2.0, wide, tall, 1000.0);
                (PartId(id), Hung { quad })
            })
            .collect();
        // The three over first, then column by column: the two side by
        // side left to right before the wide one under them.
        let order = [10, 11, 12, 1, 3, 2, 5, 4, 7, 8, 6, 9];
        for &(viewed, _) in &pictures {
            assert_eq!(
                wall_of(viewed.0, Side::Front, &pictures).order(),
                order,
                "seen from {}",
                viewed.0
            );
        }
        // Stepped right from the first, each step from the wall of the one
        // viewed, as a view steps: every picture once, to the last.
        let mut read = vec![order[0]];
        for _ in 1..pictures.len() {
            let from = *read.last().unwrap();
            match wall_of(from, Side::Front, &pictures).step(PartId(from), 1) {
                Some(next) => read.push(next.0),
                None => break,
            }
        }
        assert_eq!(read, order);
    }
}
