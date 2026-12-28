//! A build shown where it would stand, before it does: see-through, a line
//! between each cell and the next, over what is there, and each of its parts
//! as its box. Nothing of it is held by the cells or the parts, and no body
//! touches it.
//!
//! It is meshed a plot at a time, a few chunks an update, so showing a large
//! one costs no frame more than drawing any other change.

use std::collections::VecDeque;

use glam::DVec3;
use scene::{GuideMesh, VolumeChange, VolumeMeshId};
use seat::PLOT_BITS;
use topology::{BLOCK_M, SurfacePoint};
use voxel::{Quad, Span, Volumes};
use worldgen::Generator;

use crate::bring::Brought;
use crate::cells::{Seat, boxes_mesh, ghost_mesh, paint_rgb};
use crate::part_box;

/// Chunks whose sides are found in one update.
const CHUNKS_PER_UPDATE: usize = 16;

/// The build shown, and what of it is still to be meshed.
pub(crate) struct Showing {
    seat: Seat,
    /// The box it is in, its cells' by whole chunks. `None` with nothing.
    span: Option<Span>,
    volumes: Volumes,
    /// The chunks of each plot not meshed yet, by their lowest corner.
    owed: VecDeque<Vec<[i32; 3]>>,
    /// The sides found so far of the first of them.
    sides: Vec<Quad>,
    /// The boxes of its parts, until they are meshed.
    boxes: Vec<[[f64; 3]; 8]>,
    drawn: Vec<VolumeMeshId>,
    /// The first name its meshes take.
    first: u64,
}

impl Showing {
    pub fn of(seat: Seat, build: &Brought, first: u64) -> Showing {
        let mut volumes = Volumes::new(PLOT_BITS);
        let plot = |at: [i32; 3]| [at[0] >> PLOT_BITS, at[1] >> PLOT_BITS];
        let mut chunks: Vec<_> = build.chunks.iter().collect();
        chunks.sort_by_key(|(at, _)| (plot(*at), *at));
        let mut owed = VecDeque::new();
        for of_plot in chunks.chunk_by(|a, b| plot(a.0) == plot(b.0)) {
            let spans = of_plot.iter().map(|(at, _)| Volumes::chunk_span(*at));
            let held = spans.reduce(|a, b| a.with(b.min).with(b.max));
            let Some(Span { min, max }) = held else {
                continue;
            };
            volumes.open(plot(of_plot[0].0), min[2], (max[2] - min[2] + 1) as u32);
            for (at, cells) in of_plot {
                volumes.restore(Volumes::chunk_span(*at), cells);
            }
            owed.push_back(of_plot.iter().map(|(at, _)| *at).collect());
        }
        let boxes = build.parts.iter().map(|part| {
            let placed = part.placed();
            core::array::from_fn(|corner| {
                let on = |bit: usize| f64::from(u8::from(corner >> bit & 1 == 1));
                let at = DVec3::new(on(0) - 0.5, on(1) - 0.5, on(2));
                placed.transform_point3(at).to_array()
            })
        });
        let cells = (build.chunks.iter()).map(|(at, _)| Volumes::chunk_span(*at));
        let span = cells.chain(build.parts.iter().map(part_box));
        Showing {
            seat,
            span: span.reduce(Span::joined),
            volumes,
            owed,
            sides: Vec::new(),
            boxes: boxes.collect(),
            drawn: Vec::new(),
            first,
        }
    }

    pub fn seat(&self) -> Seat {
        self.seat
    }

    pub fn span(&self) -> Option<Span> {
        self.span
    }

    /// What of it is drawn.
    pub fn drawn(&self) -> &[VolumeMeshId] {
        &self.drawn
    }

    /// Whether all of it is meshed.
    pub fn whole(&self) -> bool {
        self.owed.is_empty() && self.boxes.is_empty()
    }

    /// Meshes some more of it.
    pub fn update(&mut self, generator: &Generator, changes: &mut Vec<VolumeChange>) {
        let mut left = CHUNKS_PER_UPDATE;
        while left > 0
            && let Some(plot) = self.owed.front_mut()
        {
            match plot.pop() {
                Some(chunk) => {
                    self.sides.extend(self.volumes.faces(chunk));
                    left -= 1;
                }
                None => {
                    self.owed.pop_front();
                    let sides = core::mem::take(&mut self.sides);
                    let sphere = self.seat.sphere(generator);
                    self.draw(
                        ghost_mesh(self.seat.sector(), sphere, &sides, paint_rgb),
                        changes,
                    );
                }
            }
        }
        if self.owed.is_empty() && !self.boxes.is_empty() {
            let boxes = core::mem::take(&mut self.boxes);
            let mesh = self.box_mesh(generator, &boxes);
            self.draw(mesh, changes);
        }
    }

    fn draw(&mut self, mesh: GuideMesh, changes: &mut Vec<VolumeChange>) {
        let id = VolumeMeshId(self.first - self.drawn.len() as u64);
        self.drawn.push(id);
        changes.push(VolumeChange::Guide(id, mesh));
    }

    /// The boxes of parts, bent onto the body.
    fn box_mesh(&self, generator: &Generator, boxes: &[[[f64; 3]; 8]]) -> GuideMesh {
        let sphere = self.seat.sphere(generator);
        let at = |[u, v, h]: [f64; 3]| {
            let point = SurfacePoint::new(self.seat.sector(), u, v);
            DVec3::from(sphere.position(point, h * BLOCK_M))
        };
        let corners = boxes.iter().map(|corners| corners.map(at));
        boxes_mesh(&corners.collect::<Vec<_>>())
    }

    /// Takes it away.
    pub fn clear(self, changes: &mut Vec<VolumeChange>) {
        changes.extend(self.drawn.into_iter().map(VolumeChange::Remove));
    }
}
