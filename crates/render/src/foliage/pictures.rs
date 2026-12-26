//! The pictures plants are drawn by past the nearest: each kind taken from a
//! half sphere of ways, a few a frame, side by side in a few layers. They
//! hold no light, so the world's own falls on a plant and its picture alike.

use bytemuck::Zeroable;
use wgpu::util::DeviceExt;

use super::pack::{self, Packer};
use super::{Kind, Whole};
use scene::{PLANTS, TREES};

/// Ways a tree and a bush are pictured from, a side of their grids.
pub const GRIDS: [u32; 2] = [10, 6];
/// Pictures taken at once, a side of their square.
pub const CELLS: u32 = 2;
/// Pictures a side of a layer.
pub const ACROSS: u32 = 8;
/// How many times over a picture is taken.
const OVER: u32 = 4;
/// Levels kept large, in blocks where the device reads them.
pub const LARGE: u32 = 2;
pub(super) const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

/// The pictures there are, and the layers they fill.
const COUNT: u32 =
    TREES as u32 * GRIDS[0] * GRIDS[0] + (PLANTS - TREES) as u32 * GRIDS[1] * GRIDS[1];
const LAYERS: u32 = COUNT.div_ceil(ACROSS * ACROSS);
// WebGL2 takes an array of a multiple of six for cubes.
const _: () = assert!(LAYERS % 6 != 0 && COUNT % (CELLS * CELLS) == 0);

/// Levels a picture this many texels across has.
pub fn levels(side: u32) -> u32 {
    side.ilog2() + 1
}

/// The module that halves pictures and fills them past their rims.
pub fn reduce_source() -> String {
    let own = crate::wgsl!("foliage_reduce");
    format!("const CELLS: f32 = {CELLS:?}.0;\n{own}")
}

/// The pictures as they are kept.
pub struct Pictures {
    pub large: [wgpu::Texture; 2],
    pub small: [wgpu::Texture; 2],
}

/// The few pictures being taken, and their smaller selves.
pub struct Batch {
    pub side: u32,
    many: [wgpu::TextureView; 2],
    depth: wgpu::TextureView,
    taken: [wgpu::TextureView; 2],
    reduced: [wgpu::Texture; 2],
    pub bled: [wgpu::Texture; 2],
}

/// What is left of the pictures to take: a pipeline or a few pictures a
/// step, so none holds a frame up for long.
pub struct Taking {
    pictures: Pictures,
    packed: Option<wgpu::TextureFormat>,
    batch: Batch,
    ways: wgpu::Buffer,
    take: Option<wgpu::RenderPipeline>,
    reduce: Option<Reduce>,
    packer: Option<Packer>,
    next: u32,
}

/// What brings a batch from the size it is taken at to those it is kept at.
struct Reduce {
    /// To a quarter, then by halves, then past the rims: of a level with a
    /// coarser one under it, and of the last.
    pipelines: [wgpu::RenderPipeline; 4],
    finer: Vec<wgpu::BindGroup>,
    own: Vec<wgpu::BindGroup>,
    coarser: Vec<wgpu::BindGroup>,
}

pub fn read_entry(binding: u32, visibility: wgpu::ShaderStages) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    }
}

fn level(texture: &wgpu::Texture, level: u32) -> wgpu::TextureView {
    texture.create_view(&wgpu::TextureViewDescriptor {
        base_mip_level: level,
        mip_level_count: Some(1),
        ..Default::default()
    })
}

struct Sized {
    label: &'static str,
    side: u32,
    layers: u32,
    levels: u32,
    samples: u32,
    format: wgpu::TextureFormat,
    usage: wgpu::TextureUsages,
}

fn texture(device: &wgpu::Device, of: Sized) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some(of.label),
        size: wgpu::Extent3d {
            width: of.side,
            height: of.side,
            depth_or_array_layers: of.layers,
        },
        mip_level_count: of.levels,
        sample_count: of.samples,
        dimension: wgpu::TextureDimension::D2,
        format: of.format,
        usage: of.usage,
        view_formats: &[],
    })
}

impl Pictures {
    fn new(device: &wgpu::Device, side: u32, packed: Option<wgpu::TextureFormat>) -> Pictures {
        let kept = |label, side, levels, format| {
            texture(
                device,
                Sized {
                    label,
                    side: side * ACROSS,
                    layers: LAYERS,
                    levels,
                    samples: 1,
                    format,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                },
            )
        };
        let format = packed.unwrap_or(FORMAT);
        Pictures {
            large: ["plant normals", "plant strokes"].map(|label| kept(label, side, LARGE, format)),
            small: ["small plant normals", "small plant strokes"]
                .map(|label| kept(label, side >> LARGE, levels(side) - LARGE, FORMAT)),
        }
    }
}

impl Batch {
    fn new(device: &wgpu::Device, side: u32) -> Batch {
        let target = wgpu::TextureUsages::RENDER_ATTACHMENT;
        let read = target | wgpu::TextureUsages::TEXTURE_BINDING;
        let big = side * OVER * CELLS;
        let one = |label, side, levels, samples, format, usage| {
            let layers = 1;
            texture(
                device,
                Sized {
                    label,
                    side,
                    layers,
                    levels,
                    samples,
                    format,
                    usage,
                },
            )
        };
        let whole = |t: wgpu::Texture| t.create_view(&Default::default());
        let wide = side * CELLS;
        Batch {
            side,
            many: [0, 1].map(|_| whole(one("plant taken", big, 1, 4, FORMAT, target))),
            depth: whole(one("plant depth", big, 1, 4, crate::DEPTH_FORMAT, target)),
            taken: [0, 1].map(|_| whole(one("plant resolved", big, 1, 1, FORMAT, read))),
            reduced: [0, 1].map(|_| one("plant reduced", wide, levels(side), 1, FORMAT, read)),
            bled: [0, 1].map(|_| {
                let usage = read | wgpu::TextureUsages::COPY_SRC;
                one("plant bled", wide, levels(side), 1, FORMAT, usage)
            }),
        }
    }
}

fn targets() -> [Option<wgpu::ColorTargetState>; 2] {
    [Some(FORMAT.into()), Some(FORMAT.into())]
}

impl Reduce {
    fn new(device: &wgpu::Device, batch: &Batch) -> Reduce {
        let fragment = wgpu::ShaderStages::FRAGMENT;
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("plant reduce"),
            entries: &[
                read_entry(0, fragment),
                read_entry(1, fragment),
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: fragment,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let past = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("plant past its rim"),
            entries: &[read_entry(0, fragment), read_entry(1, fragment)],
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("plant reduce"),
            source: wgpu::ShaderSource::Wgsl(reduce_source().into()),
        });
        let pipelines = ["fs_quarter", "fs_half", "fs_bleed", "fs_bleed_last"].map(|entry| {
            let bleeds = entry.starts_with("fs_bleed");
            let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("plant reduce"),
                bind_group_layouts: &[Some(&layout), bleeds.then_some(&past)],
                immediate_size: 0,
            });
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("plant reduce"),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some("vs"),
                    buffers: &[],
                    compilation_options: Default::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some(entry),
                    targets: &targets(),
                    compilation_options: Default::default(),
                }),
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                multiview_mask: None,
                cache: None,
            })
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("plant reduce"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let pair = |layout, [a, b]: [&wgpu::TextureView; 2], sampled: bool| {
            let entry = |binding, resource| wgpu::BindGroupEntry { binding, resource };
            let all = [
                entry(0, wgpu::BindingResource::TextureView(a)),
                entry(1, wgpu::BindingResource::TextureView(b)),
                entry(2, wgpu::BindingResource::Sampler(&sampler)),
            ];
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("plant reduce"),
                layout,
                entries: &all[..if sampled { 3 } else { 2 }],
            })
        };
        let count = levels(batch.side);
        let own: Vec<[wgpu::TextureView; 2]> = (0..count)
            .map(|k| [0, 1].map(|n: usize| level(&batch.reduced[n], k)))
            .collect();
        let bled: Vec<[wgpu::TextureView; 2]> = (0..count)
            .map(|k| [0, 1].map(|n: usize| level(&batch.bled[n], k)))
            .collect();
        let last = count as usize - 1;
        Reduce {
            pipelines,
            finer: core::iter::once(&batch.taken)
                .chain(&own[..last])
                .map(|[a, b]| pair(&layout, [a, b], true))
                .collect(),
            coarser: (0..=last)
                .map(|k| {
                    // The coarsest reads nothing past: its own stands there.
                    let [a, b] = if k < last { &bled[k + 1] } else { &own[k] };
                    pair(&past, [a, b], false)
                })
                .collect(),
            own: own
                .iter()
                .map(|[a, b]| pair(&layout, [a, b], true))
                .collect(),
        }
    }

    fn run(&self, encoder: &mut wgpu::CommandEncoder, batch: &Batch) {
        let last = self.own.len() - 1;
        let mut lay = |into: &[wgpu::Texture; 2], k: usize, stage: usize, bleeds: bool| {
            let views = [0, 1].map(|n: usize| level(&into[n], k as u32));
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("plant reduce"),
                color_attachments: &[0, 1].map(|n: usize| {
                    Some(wgpu::RenderPassColorAttachment {
                        view: &views[n],
                        resolve_target: None,
                        ops: wgpu::Operations::default(),
                        depth_slice: None,
                    })
                }),
                ..Default::default()
            });
            pass.set_pipeline(&self.pipelines[stage]);
            if bleeds {
                pass.set_bind_group(0, &self.own[k], &[]);
                pass.set_bind_group(1, &self.coarser[k], &[]);
            } else {
                pass.set_bind_group(0, &self.finer[k], &[]);
            }
            pass.draw(0..3, 0..1);
        };
        for k in 0..=last {
            lay(&batch.reduced, k, usize::from(k > 0), false);
        }
        for k in (0..=last).rev() {
            lay(&batch.bled, k, 2 + usize::from(k == last), true);
        }
    }
}

impl Taking {
    /// Begins to take the pictures, each `side` texels across.
    pub fn new(device: &wgpu::Device, side: u32) -> Taking {
        let packed = pack::blocks(device);
        let ways: Vec<Whole> = (0..PLANTS)
            .flat_map(|kind| {
                let grid = GRIDS[usize::from(kind >= TREES)];
                (0..grid * grid).map(move |way| Whole {
                    look: [
                        (way % grid) as f32,
                        (way / grid) as f32,
                        kind as f32,
                        grid as f32,
                    ],
                    ..Whole::zeroed()
                })
            })
            .collect();
        Taking {
            pictures: Pictures::new(device, side, packed),
            packed,
            batch: Batch::new(device, side),
            ways: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("plant ways"),
                contents: bytemuck::cast_slice(&ways),
                usage: wgpu::BufferUsages::VERTEX,
            }),
            take: None,
            reduce: None,
            packer: None,
            next: 0,
        }
    }

    /// One step more. Whether the pictures are all taken.
    pub fn step(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        kinds: &[Kind],
        layout: &wgpu::BindGroupLayout,
        group: &wgpu::BindGroup,
    ) -> bool {
        let Some(take) = &self.take else {
            self.take = Some(take(device, layout));
            return false;
        };
        let Some(reduce) = &self.reduce else {
            self.reduce = Some(Reduce::new(device, &self.batch));
            return false;
        };
        if let (Some(format), None) = (self.packed, &self.packer) {
            self.packer = Some(Packer::new(device, queue, format, &self.batch));
            return false;
        }
        self.taken(encoder, take, kinds, group);
        reduce.run(encoder, &self.batch);
        // Four pictures are a square of their layer.
        let square = self.next / (CELLS * CELLS);
        let squares = ACROSS / CELLS;
        let wide = self.batch.side * CELLS;
        let at = [
            square % squares * wide,
            square / squares % squares * wide,
            square / (squares * squares),
        ];
        if let Some(packer) = &self.packer {
            packer.pack(encoder, &self.pictures.large, at);
        }
        self.keep(encoder, at);
        self.next += CELLS * CELLS;
        self.next >= COUNT
    }

    /// The pictures, once [`Taking::step`] says they are all taken.
    pub fn done(self) -> Pictures {
        self.pictures
    }

    /// Draws the next few pictures, large.
    fn taken(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        take: &wgpu::RenderPipeline,
        kinds: &[Kind],
        group: &wgpu::BindGroup,
    ) {
        let batch = &self.batch;
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("plant taken"),
            color_attachments: &[0, 1].map(|k: usize| {
                Some(wgpu::RenderPassColorAttachment {
                    view: &batch.many[k],
                    resolve_target: Some(&batch.taken[k]),
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Discard,
                    },
                    depth_slice: None,
                })
            }),
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &batch.depth,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(0.0),
                    store: wgpu::StoreOp::Discard,
                }),
                stencil_ops: None,
            }),
            ..Default::default()
        });
        pass.set_pipeline(take);
        pass.set_bind_group(1, group, &[]);
        let side = (batch.side * OVER) as f32;
        for cell in 0..CELLS * CELLS {
            let kind = &kinds[kind_of(self.next + cell)];
            let [left, top] = [cell % CELLS, cell / CELLS].map(|n| n as f32 * side);
            pass.set_viewport(left, top, side, side, 0.0, 1.0);
            pass.set_vertex_buffer(0, kind.vertices.slice(..));
            let way = u64::from(self.next + cell) * size_of::<Whole>() as u64;
            pass.set_vertex_buffer(1, self.ways.slice(way..));
            pass.set_index_buffer(kind.indices.slice(..), wgpu::IndexFormat::Uint16);
            pass.draw_indexed(0..kind.count, 0, 0..1);
        }
    }

    /// Lays the levels that are not packed in their layer, `at` in texels of
    /// the largest.
    fn keep(&self, encoder: &mut wgpu::CommandEncoder, [x, y, z]: [u32; 3]) {
        let first = if self.packer.is_some() { LARGE } else { 0 };
        for (k, from) in self.batch.bled.iter().enumerate() {
            for level in first..levels(self.batch.side) {
                let (texture, mip_level) = match level < LARGE {
                    true => (&self.pictures.large[k], level),
                    false => (&self.pictures.small[k], level - LARGE),
                };
                let wide = (self.batch.side >> level) * CELLS;
                encoder.copy_texture_to_texture(
                    wgpu::TexelCopyTextureInfo {
                        texture: from,
                        mip_level: level,
                        origin: wgpu::Origin3d::ZERO,
                        aspect: wgpu::TextureAspect::All,
                    },
                    wgpu::TexelCopyTextureInfo {
                        texture,
                        mip_level,
                        origin: wgpu::Origin3d {
                            x: x >> level,
                            y: y >> level,
                            z,
                        },
                        aspect: wgpu::TextureAspect::All,
                    },
                    wgpu::Extent3d {
                        width: wide,
                        height: wide,
                        depth_or_array_layers: 1,
                    },
                );
            }
        }
    }
}

/// The kind a picture is of.
fn kind_of(picture: u32) -> usize {
    let [tree, bush] = GRIDS.map(|grid| grid * grid);
    let trees = TREES as u32 * tree;
    match picture < trees {
        true => (picture / tree) as usize,
        false => TREES + ((picture - trees) / bush) as usize,
    }
}

/// The pipeline that draws a plant as its pictures keep it.
fn take(device: &wgpu::Device, layout: &wgpu::BindGroupLayout) -> wgpu::RenderPipeline {
    let source = super::source(super::WHOLE, true, false);
    let module = crate::shader(device, "plant pictures", &source);
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("plant pictures"),
        bind_group_layouts: &[None, Some(layout)],
        immediate_size: 0,
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("plant pictures"),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some("vs_bake"),
            buffers: &super::WHOLE_BUFFERS,
            compilation_options: Default::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some("fs_bake"),
            targets: &targets(),
            compilation_options: Default::default(),
        }),
        primitive: Default::default(),
        depth_stencil: Some(wgpu::DepthStencilState {
            format: crate::DEPTH_FORMAT,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::GreaterEqual),
            stencil: Default::default(),
            bias: Default::default(),
        }),
        multisample: wgpu::MultisampleState {
            count: 4,
            ..Default::default()
        },
        multiview_mask: None,
        cache: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The pictures of a kind follow one another, in the order their ways
    /// are laid, and fill whole squares.
    #[test]
    fn every_kind_has_its_pictures() {
        let mut counted = [0; PLANTS];
        for picture in 0..COUNT {
            counted[kind_of(picture)] += 1;
        }
        let [tree, bush] = GRIDS.map(|grid| grid * grid);
        assert_eq!(counted, [tree, tree, tree, bush, bush, bush]);
    }
}
