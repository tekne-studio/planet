//! The plants every patch carries, kept in one table the GPU reads, by plots
//! of a few that stand together: a pass draws the plots it sees as one, of
//! however many patches.

use std::collections::HashMap;

use glam::Vec3;
use scene::{PatchId, PlantRecord};

/// Plants of a plot, at most.
pub const PLOT: usize = 32;
/// Plots kept in a row of the table; a plant is two texels.
pub const ACROSS: u32 = 16;
/// Rows the table begins with.
const ROWS: u32 = 64;
/// How far from its foot a plant is drawn, metres: its top, its crown and
/// what the wind adds.
const REACH_M: f32 = 24.0;

/// The plants of one plot, where they stand about their patch's origin.
pub struct Plot {
    pub place: u32,
    pub count: u32,
    pub middle: Vec3,
    pub radius_m: f32,
}

/// The plants of one patch.
pub struct Grove {
    pub records: Vec<PlantRecord>,
    pub plots: Vec<Plot>,
    /// How far from the patch's origin any of it is drawn, metres.
    pub radius_m: f32,
}

impl Grove {
    /// Its plots, each with its plants.
    pub fn plots(&self) -> impl Iterator<Item = (&Plot, &[PlantRecord])> {
        self.plots.iter().zip(self.records.chunks(PLOT))
    }
}

/// Every plant kept.
pub struct Table {
    texture: wgpu::Texture,
    rows: u32,
    groves: HashMap<PatchId, Grove>,
    /// Places given back, and the first never taken.
    free: Vec<u32>,
    next: u32,
}

impl Table {
    pub fn new(device: &wgpu::Device) -> Table {
        Table {
            texture: texture(device, ROWS),
            rows: ROWS,
            groves: HashMap::new(),
            free: Vec::new(),
            next: 0,
        }
    }

    pub fn view(&self) -> wgpu::TextureView {
        self.texture.create_view(&Default::default())
    }

    /// The plants of a patch, where any grow.
    pub fn grove(&self, id: PatchId) -> Option<&Grove> {
        self.groves.get(&id).filter(|grove| !grove.plots.is_empty())
    }

    /// Keeps a patch's plants, in place of any it had, each plot those next
    /// to each other in `records`. Whether the table is another: whatever
    /// reads it binds it again.
    pub fn add(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        id: PatchId,
        records: Vec<PlantRecord>,
    ) -> bool {
        self.remove(id);
        let plots: Vec<Plot> = records.chunks(PLOT).map(|own| self.plot(own)).collect();
        let radius_m = plots
            .iter()
            .map(|plot| plot.middle.length() + plot.radius_m)
            .fold(0.0, f32::max);
        let grove = Grove {
            records,
            plots,
            radius_m,
        };
        let grown = self.next > self.rows * ACROSS;
        if grown {
            while self.next > self.rows * ACROSS {
                self.rows *= 2;
            }
            self.texture = texture(device, self.rows);
            self.groves
                .values()
                .for_each(|kept| self.write(queue, kept));
        }
        self.write(queue, &grove);
        self.groves.insert(id, grove);
        grown
    }

    /// The plants of a patch once those of `gone` are off it and those of
    /// `come` on it, each beside the one it stands nearest: none where it is
    /// so already, or carries none.
    pub fn regrown(
        &self,
        id: PatchId,
        gone: &[PlantRecord],
        come: &[PlantRecord],
    ) -> Option<Vec<PlantRecord>> {
        let had = &self.groves.get(&id)?.records;
        let among = |plants: &[PlantRecord], one: &PlantRecord| {
            plants.iter().any(|plant| plant.position == one.position)
        };
        let mut plants: Vec<_> = had
            .iter()
            .filter(|one| !among(gone, one))
            .copied()
            .collect();
        let left = plants.len();
        for one in come.iter().filter(|one| !among(had, one)) {
            let foot = Vec3::from(one.position);
            let away = |plant: &PlantRecord| foot.distance_squared(plant.position.into());
            let beside =
                (0..plants.len()).min_by(|&a, &b| away(&plants[a]).total_cmp(&away(&plants[b])));
            plants.insert(beside.map_or(0, |at| at + 1), *one);
        }
        (left < had.len() || plants.len() > left).then_some(plants)
    }

    /// Whether a patch carries plants, though none grow on it.
    pub fn holds(&self, id: PatchId) -> bool {
        self.groves.contains_key(&id)
    }

    pub fn remove(&mut self, id: PatchId) {
        if let Some(grove) = self.groves.remove(&id) {
            self.free.extend(grove.plots.iter().map(|plot| plot.place));
        }
    }

    /// A plot of some plants, at a place of its own.
    fn plot(&mut self, records: &[PlantRecord]) -> Plot {
        let feet = || records.iter().map(|plant| Vec3::from(plant.position));
        let low = feet().fold(Vec3::MAX, Vec3::min);
        let high = feet().fold(Vec3::MIN, Vec3::max);
        let middle = (low + high) * 0.5;
        Plot {
            place: self.free.pop().unwrap_or_else(|| {
                self.next += 1;
                self.next - 1
            }),
            count: records.len() as u32,
            middle,
            radius_m: REACH_M + feet().map(|foot| foot.distance(middle)).fold(0.0, f32::max),
        }
    }

    fn write(&self, queue: &wgpu::Queue, grove: &Grove) {
        for (plot, records) in grove.plots() {
            let bytes: &[u8] = bytemuck::cast_slice(records);
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &self.texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d {
                        x: plot.place % ACROSS * PLOT as u32 * 2,
                        y: plot.place / ACROSS,
                        z: 0,
                    },
                    aspect: wgpu::TextureAspect::All,
                },
                bytes,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(bytes.len() as u32),
                    rows_per_image: None,
                },
                wgpu::Extent3d {
                    width: records.len() as u32 * 2,
                    height: 1,
                    depth_or_array_layers: 1,
                },
            );
        }
    }
}

fn texture(device: &wgpu::Device, rows: u32) -> wgpu::Texture {
    const { assert!(size_of::<PlantRecord>() == 32, "two texels of the table") };
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("plants"),
        size: wgpu::Extent3d {
            width: ACROSS * PLOT as u32 * 2,
            height: rows,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba32Uint,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    })
}
