//! The trees and bushes that stand on the ground. Near, a plant is its own
//! mesh; past it, pictures of it taken from many ways, three of them blended
//! by where the eye stands, and far off the nearest alone. The sun's shadow
//! maps take the mesh near and past it the picture the sun sees.
//!
//! Nothing here holds up the first picture of a world: until it stands the
//! ground wears the wood's colour past the nearest trees, and then the
//! pipelines are made and the pictures taken a step a frame, and the wood
//! opens out from the eye.

mod pack;
mod pictures;
mod plots;
mod turns;

use std::ops::Range;

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3, Vec4};
use scene::{Effects, FOLIAGE_GOING, PLANTS, PatchId, PlantMesh, PlantRecord, PlantVertex, TREES};
use wgpu::util::DeviceExt;

use crate::measure::{self, Measure};
use crate::shadow::{self, CASCADES, LAYERS};
use pictures::{ACROSS, GRIDS, Pictures, Taking};
use plots::{PLOT, Table};
use turns::{Turns, WHOLE_TURN};

/// The ways a plant is drawn, nearest first: its mesh, its pictures each
/// pixel at its depth, its pictures as a card, and its nearest one alone.
pub const FORMS: usize = 4;

/// Texels a picture is across, and where a viewer draws the wood no farther
/// than [`NEAR_REACH_M`] or the device reads no blocks to pack them in.
const SIDES: [u32; 2] = [128, 64];
const NEAR_REACH_M: f32 = 600.0;
/// Plants nearer than this cast by themselves, not by a picture, metres.
const CAST_WHOLE_M: f32 = 64.0;
/// Pixels a texel of a picture spans where it takes over: there it holds all
/// the screen can show.
const TEXEL_PX: f32 = 1.3;
/// How long the wood takes to open out once its pictures are taken, seconds.
const OPENS_S: f64 = 1.5;
/// The least share of their reach plants take to go.
const GOING_LEAST: f32 = 0.15;
/// Pixels a crown of nine metres is high where one picture is enough.
const DOT_PX: f32 = 11.0;
/// Texels a side of each picture of the crowns from over them, and how far
/// each reaches from the eye, metres.
const CANOPY: u32 = 512;
const CANOPY_M: [f32; 2] = [180.0, 1800.0];

/// What every module reads the crowns by.
pub fn prelude() -> String {
    let [near, far] = CANOPY_M;
    format!(
        "const CANOPY_M: array<f32, 2> = array({near:?}, {far:?});\n\
         const CANOPY_SIZE: f32 = {CANOPY}.0;\n"
    )
}

const WHOLE: &str = crate::wgsl!("foliage_whole");
const CARD: &str = crate::wgsl!("foliage_card");
const DOT: &str = crate::wgsl!("foliage_dot");
const CROWN: &str = crate::wgsl!("foliage_crown");

/// A module of the plants', `casting` for the sun's passes and `exact` for
/// pictures each pixel of which stands at its depth.
fn source(own: &str, casting: bool, exact: bool) -> String {
    let [tree, bush] = GRIDS;
    let (steps, widths) = match exact {
        true => (3, "3.5, 2.2, 0.0"),
        false => (1, "2.2"),
    };
    let lit = match casting {
        // In the sun's passes nothing is lit.
        true => {
            "fn crown_sun(relative: vec3<f32>) -> f32 { return 1.0; }\n\
             fn air_at(root: vec3<f32>) -> vec2<f32> { return vec2<f32>(1.0); }"
        }
        false => crate::wgsl!("foliage_lit"),
    };
    let pictured = match own == CARD || own == DOT {
        true => crate::wgsl!("foliage_pictures"),
        false => "",
    };
    // The nearest plots say how far each of their plants has turned to its
    // picture; past them every plant is its picture alone.
    let (turned, turn) = match exact {
        true => (
            "@location(2) turned: vec4<u32>,",
            format!("f32((plot.turned[own / 8u] >> (own % 8u * 4u)) & 15u) / {WHOLE_TURN}.0"),
        ),
        false => ("", "1.0".to_owned()),
    };
    // A plot: the origin of the patch it stands on, from the eye, then its
    // place among the plots kept and the plants it holds.
    let planted = match own == WHOLE {
        true => String::new(),
        false => format!(
            "struct Plot {{ @location(0) center: vec3<f32>, @location(1) held: vec2<u32>, {turned} }}\n\
             fn turned(plot: Plot, own: u32) -> f32 {{ return {turn}; }}\n{}",
            crate::wgsl!("foliage_record")
        ),
    };
    format!(
        "const KINDS: u32 = {PLANTS}u;\nconst TREES: u32 = {TREES}u;\n\
         const TREE_GRID: f32 = {tree}.0;\nconst BUSH_GRID: f32 = {bush}.0;\n\
         const ACROSS: u32 = {ACROSS}u;\nconst PLOT: u32 = {PLOT}u;\n\
         const PLOTS_ACROSS: u32 = {}u;\nconst SPAN_M: f32 = {:?};\n\
         const LEAF_M: f32 = {:?};\nconst CASTING: bool = {casting};\n\
         const EXACT: bool = {exact};\nconst STEPS: i32 = {steps};\n\
         const WIDTHS: array<f32, {steps}> = array({widths});\n\
         const CAST_WHOLE_M: f32 = {CAST_WHOLE_M:?};\n{}\n{lit}\n{planted}\n{pictured}\n{own}",
        plots::ACROSS,
        scene::PLANT_SPAN_M,
        scene::PLANT_LEAF_M,
        crate::wgsl!("foliage"),
    )
}

/// The crowns from over them, into one of their two pictures.
fn crown_source(layer: usize) -> String {
    let own = source(CROWN, true, false);
    format!("const LAYER: i32 = {layer};\n{own}")
}

/// Every module here by its label, for the floor they are held to.
#[cfg(test)]
pub fn modules() -> Vec<(&'static str, String, bool)> {
    vec![
        ("plant", source(WHOLE, false, false), true),
        ("plant casting", source(WHOLE, true, false), true),
        ("plant close", source(CARD, false, true), true),
        ("plant middle", source(CARD, false, false), true),
        ("plant far", source(DOT, false, false), true),
        ("plant far casting", source(DOT, true, false), true),
        ("crowns near", crown_source(0), true),
        ("crowns far", crown_source(1), true),
        ("plant reduce", pictures::reduce_source(), false),
    ]
}

/// The modules only a device over the floor runs: it draws the same plants
/// without.
#[cfg(test)]
pub fn over_floor() -> Vec<(&'static str, String)> {
    let astc = wgpu::TextureFormat::Astc {
        block: wgpu::AstcBlock::B4x4,
        channel: wgpu::AstcChannel::Unorm,
    };
    vec![
        (
            "plant blocks",
            pack::source(wgpu::TextureFormat::Bc7RgbaUnorm, 128),
        ),
        ("plant blocks, small", pack::source(astc, 64)),
    ]
}

/// What is the same for every plant of a frame.
#[derive(Clone, Copy, Pod, Zeroable)]
#[repr(C)]
struct Uniform {
    rings: [f32; 4],
    reach: [f32; 4],
    kinds: [[f32; 4]; PLANTS],
    leaves: [[f32; 4]; PLANTS],
    barks: [[f32; 4]; PLANTS],
    shown: [f32; 4],
}

/// A plant drawn whole.
#[derive(Clone, Copy, Pod, Zeroable)]
#[repr(C)]
struct Whole {
    /// Its foot from the eye, and its scale.
    root: [f32; 4],
    forward: [i16; 4],
    /// How far it has given way to its picture, how closed the wood about it
    /// is, its kind, and how the ground rises under it.
    look: [f32; 4],
}

impl Whole {
    fn new(plant: &PlantRecord, root: Vec3, gone: f32) -> Whole {
        Whole {
            root: root.extend(plant.scale).to_array(),
            forward: plant.forward,
            look: [
                gone,
                f32::from(plant.dense) / 255.0,
                f32::from(plant.kind),
                f32::from(plant.slope[0]) * 256.0 + f32::from(plant.slope[1]),
            ],
        }
    }
}

const WHOLE_BUFFERS: [Option<wgpu::VertexBufferLayout<'static>>; 2] = [
    Some(wgpu::VertexBufferLayout {
        array_stride: size_of::<PlantVertex>() as u64,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &[
            attribute(wgpu::VertexFormat::Snorm16x4, 0, 0),
            attribute(wgpu::VertexFormat::Snorm8x2, 6, 1),
            attribute(wgpu::VertexFormat::Snorm8x4, 8, 2),
            attribute(wgpu::VertexFormat::Snorm8x4, 12, 3),
        ],
    }),
    Some(wgpu::VertexBufferLayout {
        array_stride: size_of::<Whole>() as u64,
        step_mode: wgpu::VertexStepMode::Instance,
        attributes: &[
            attribute(wgpu::VertexFormat::Float32x4, 0, 4),
            attribute(wgpu::VertexFormat::Snorm16x4, 16, 5),
            attribute(wgpu::VertexFormat::Float32x4, 24, 6),
        ],
    }),
];

/// A plot as a pass draws it.
#[derive(Clone, Copy, Pod, Zeroable)]
#[repr(C)]
struct Drawn {
    center: [f32; 3],
    held: [u32; 2],
}

/// How far each plant of a plot has turned to its picture, four bits each.
type Turned = [u32; 4];
const _: () = assert!(size_of::<Turned>() * 2 == PLOT);

/// The nearest plots have [`Turned`] beside them.
const PLOT_BUFFERS: [Option<wgpu::VertexBufferLayout<'static>>; 2] = [
    Some(wgpu::VertexBufferLayout {
        array_stride: size_of::<Drawn>() as u64,
        step_mode: wgpu::VertexStepMode::Instance,
        attributes: &[
            attribute(wgpu::VertexFormat::Float32x3, 0, 0),
            attribute(wgpu::VertexFormat::Uint32x2, 12, 1),
        ],
    }),
    Some(wgpu::VertexBufferLayout {
        array_stride: size_of::<Turned>() as u64,
        step_mode: wgpu::VertexStepMode::Instance,
        attributes: &[attribute(wgpu::VertexFormat::Uint32x4, 0, 2)],
    }),
];

const fn attribute(
    format: wgpu::VertexFormat,
    offset: u64,
    shader_location: u32,
) -> wgpu::VertexAttribute {
    wgpu::VertexAttribute {
        format,
        offset,
        shader_location,
    }
}

/// One kind's mesh.
struct Kind {
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    count: u32,
    top: f32,
    middle: f32,
    radius: f32,
}

/// What one pass drew of the foliage.
#[derive(Clone, Copy, Debug, Default)]
pub struct Counted {
    /// Plants by the form they are drawn in; those of a plot drawn by
    /// pictures all count, those past its ring too.
    pub forms: [u32; FORMS],
    pub draws: u32,
    pub triangles: [u64; FORMS],
}

/// What the CPU spent placing the foliage, milliseconds.
#[derive(Clone, Copy, Debug, Default)]
pub struct Spent {
    pub gather_ms: f64,
    pub write_ms: f64,
}

/// What one sight draws, and what it is written to.
pub struct Instances {
    uniform: wgpu::Buffer,
    /// What the shaders read, and which table it was made for.
    group: Option<(wgpu::BindGroup, u32)>,
    whole: Kept,
    plots: Kept,
    /// Of the nearest plots, in the order they are drawn.
    turned: Kept,
    turns: Turns,
    /// What was drawn: in view, then into each cascade.
    pub counted: [Counted; 1 + CASCADES],
    pub spent: Spent,
}

/// A buffer of instances, made larger as a frame asks.
struct Kept {
    buffer: wgpu::Buffer,
}

impl Kept {
    fn new(device: &wgpu::Device, label: &'static str, bytes: u64) -> Kept {
        Kept {
            buffer: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: bytes,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
        }
    }

    fn write(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, bytes: &[u8]) {
        let asked = bytes.len() as u64;
        if asked > self.buffer.size() {
            *self = Kept::new(device, "plants drawn", asked.next_power_of_two());
        }
        if asked > 0 {
            queue.write_buffer(&self.buffer, 0, bytes);
        }
    }
}

impl Instances {
    pub fn new(device: &wgpu::Device) -> Instances {
        Instances {
            uniform: uniform(device),
            group: None,
            whole: Kept::new(device, "plants whole", 1024 * size_of::<Whole>() as u64),
            plots: Kept::new(device, "plots drawn", 4096 * size_of::<Drawn>() as u64),
            turned: Kept::new(device, "plots turned", 512 * size_of::<Turned>() as u64),
            turns: Turns::default(),
            counted: Default::default(),
            spent: Spent::default(),
        }
    }
}

fn uniform(device: &wgpu::Device) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("foliage"),
        size: size_of::<Uniform>() as u64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

/// Where each pass finds its plants among the frame's instances.
#[derive(Default)]
pub struct Placed {
    /// By kind: those that stand, those that give way to their pictures, and
    /// those that cast into each layer.
    whole: [Range<u32>; PLANTS],
    fading: [Range<u32>; PLANTS],
    casting: [[Range<u32>; PLANTS]; LAYERS],
    /// Plots: by the way they are drawn, by the layer they cast into, and
    /// by the picture their crowns are seen from over in.
    pictured: [Range<u32>; FORMS - 1],
    shading: [Range<u32>; LAYERS],
    crowns: [Range<u32>; 2],
}

/// How a sight sees the plants.
#[derive(Clone, Copy)]
pub struct Sight {
    /// Pixels high.
    pub height: f32,
    pub fov_y: f32,
    pub near: f32,
    /// How far off what it sees of the ground carries every tree, and every
    /// bush, metres.
    pub plants_m: [f32; 2],
    /// The world's clock, seconds.
    pub clock_s: f64,
    pub clip: Mat4,
}

impl Sight {
    /// Pixels a metre is high, a metre from the eye.
    fn line(&self) -> f32 {
        self.height / (2.0 * (self.fov_y / 2.0).tan())
    }
}

/// What casts: the patches, the maps' matrices, and what of them is seen.
pub type Casting<'a, I> = (I, &'a [Mat4], &'a shadow::Seen);

/// The pipelines, each made in its turn.
#[derive(Default)]
struct Pipelines {
    whole: Option<wgpu::RenderPipeline>,
    fading: Option<wgpu::RenderPipeline>,
    whole_casting: Option<wgpu::RenderPipeline>,
    pictured: [Option<wgpu::RenderPipeline>; FORMS - 1],
    shading: Option<wgpu::RenderPipeline>,
    crowns: [Option<wgpu::RenderPipeline>; 2],
}

pub struct Foliage {
    kinds: Vec<Kind>,
    /// The look of the kinds, the frame's own numbers zero.
    base: Uniform,
    table: Table,
    /// Raised where the table is another texture.
    tables: u32,
    /// The kinds alone, for the pictures to be taken by.
    still: wgpu::Buffer,
    layout: wgpu::BindGroupLayout,
    pictures_layout: wgpu::BindGroupLayout,
    view_layout: wgpu::BindGroupLayout,
    shadow_layout: wgpu::BindGroupLayout,
    format: wgpu::TextureFormat,
    pipelines: Pipelines,
    taking: Option<Taking>,
    /// The pictures, bound, and how many texels one is across.
    pictures: Option<(wgpu::BindGroup, u32)>,
    /// Whether the world has stood once.
    stood: bool,
    /// How far the wood has opened out, 0 to 1, and the clock it was told by.
    opened: f64,
    clock_s: Option<f64>,
    /// The corners of a plot's quads, each worked out once.
    quads: wgpu::Buffer,
    canopy: [wgpu::TextureView; 3],
}

impl Foliage {
    pub fn new(
        device: &wgpu::Device,
        view_layout: &wgpu::BindGroupLayout,
        shadow_layout: &wgpu::BindGroupLayout,
        format: wgpu::TextureFormat,
    ) -> Foliage {
        let both = wgpu::ShaderStages::VERTEX_FRAGMENT;
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("foliage"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: both,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Uint,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
            ],
        });
        let picture = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2Array,
                multisampled: false,
            },
            count: None,
        };
        let pictures_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("plant pictures"),
            entries: &[
                picture(0),
                picture(1),
                picture(2),
                picture(3),
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let quads: Vec<u16> = (0..PLOT as u16)
            .flat_map(|quad| [0, 1, 2, 0, 2, 3].map(|corner| quad * 4 + corner))
            .collect();
        Foliage {
            kinds: Vec::new(),
            base: Uniform::zeroed(),
            table: Table::new(device),
            tables: 0,
            still: uniform(device),
            layout,
            pictures_layout,
            view_layout: view_layout.clone(),
            shadow_layout: shadow_layout.clone(),
            format,
            pipelines: Pipelines::default(),
            taking: None,
            pictures: None,
            stood: false,
            opened: 0.0,
            clock_s: None,
            quads: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("plot quads"),
                contents: bytemuck::cast_slice(&quads),
                usage: wgpu::BufferUsages::INDEX,
            }),
            canopy: canopy(device),
        }
    }

    /// Takes the meshes the plants are drawn with.
    pub fn plants(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, meshes: &[PlantMesh]) {
        let buffer = |contents: &[u8], usage| {
            let mut contents = contents.to_vec();
            contents.resize(contents.len().next_multiple_of(4), 0);
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("plant"),
                contents: &contents,
                usage,
            })
        };
        assert_eq!(meshes.len(), PLANTS, "a mesh a kind");
        for (k, mesh) in meshes.iter().enumerate() {
            let [r, g, b] = mesh.leaf;
            self.base.leaves[k] = [r, g, b, 1.0];
            let [r, g, b] = mesh.bark;
            self.base.barks[k] = [r, g, b, 1.0];
            self.base.kinds[k] = [mesh.middle, mesh.radius, mesh.top, mesh.wide / mesh.radius];
        }
        self.kinds = meshes
            .iter()
            .map(|mesh| Kind {
                vertices: buffer(
                    bytemuck::cast_slice(&mesh.vertices),
                    wgpu::BufferUsages::VERTEX,
                ),
                indices: buffer(
                    bytemuck::cast_slice(&mesh.indices),
                    wgpu::BufferUsages::INDEX,
                ),
                count: mesh.indices.len() as u32,
                top: mesh.top,
                middle: mesh.middle,
                radius: mesh.radius,
            })
            .collect();
        queue.write_buffer(&self.still, 0, bytemuck::bytes_of(&self.base));
        (self.taking, self.pictures) = (None, None);
    }

    /// Keeps the plants of a patch, in place of any it had, or lets them go.
    pub fn grow(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        id: PatchId,
        plants: Option<Vec<PlantRecord>>,
    ) {
        match plants {
            None => self.table.remove(id),
            Some(plants) => {
                if self.table.add(device, queue, id, plants) {
                    self.tables += 1;
                }
            }
        }
    }

    /// Takes some of the plants of a patch away, and puts others on it.
    pub fn regrow(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        id: PatchId,
        gone: &[PlantRecord],
        come: &[PlantRecord],
    ) {
        if let Some(plants) = self.table.regrown(id, gone, come) {
            self.grow(device, queue, id, Some(plants));
        }
    }

    /// How far from its origin a patch's plants are drawn, metres: none
    /// where it carries none.
    pub fn drawn_m(&self, id: PatchId) -> Option<f32> {
        let grown_m = self.table.grove(id).map(|grove| grove.radius_m);
        self.table.holds(id).then_some(grown_m.unwrap_or(0.0))
    }

    /// The crowns from over them, both pictures as one.
    pub fn canopy(&self) -> &wgpu::TextureView {
        &self.canopy[0]
    }

    /// One step more towards drawing the whole wood: what the first view
    /// needs at once, and the rest only once the world has stood. Whether it
    /// is all made.
    pub fn prepare(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        effects: &Effects,
        clock_s: f64,
        stands: bool,
    ) -> bool {
        let passed = clock_s - self.clock_s.replace(clock_s).unwrap_or(clock_s);
        if self.kinds.is_empty() || !(effects.trees || effects.shrubs) {
            return true;
        }
        self.first(device);
        self.stood |= stands;
        if !self.stood {
            return false;
        }
        if self.pipeline(device) {
            return false;
        }
        let side = side(device, effects);
        if self.pictures.as_ref().is_some_and(|&(_, own)| own == side) {
            self.opened = (self.opened + passed.max(0.0) / OPENS_S).min(1.0);
            return true;
        }
        let group = self.group(device, &self.still);
        let taking = self.taking.get_or_insert_with(|| Taking::new(device, side));
        if taking.step(device, queue, encoder, &self.kinds, &self.layout, &group) {
            let pictures = self.taking.take().expect("being taken").done();
            self.pictures = Some((self.pictured(device, &pictures), side));
        }
        false
    }

    /// Opens the wood out at once, its pictures taken.
    pub fn open(&mut self) {
        self.opened = 1.0;
    }

    /// How far the wood has opened out, 0 to 1.
    pub fn opened(&self) -> f32 {
        self.opened as f32
    }

    /// The pipelines the nearest plants need.
    fn first(&mut self, device: &wgpu::Device) {
        if self.pipelines.whole.is_none() {
            self.pipelines.whole = Some(self.made(device, Way::Whole));
            self.pipelines.fading = Some(self.made(device, Way::Fading));
            self.pipelines.whole_casting = Some(self.made(device, Way::WholeCasting));
        }
    }

    /// Makes one of the pipelines still to be made; whether there was one.
    fn pipeline(&mut self, device: &wgpu::Device) -> bool {
        for k in 0..FORMS - 1 {
            if self.pipelines.pictured[k].is_none() {
                self.pipelines.pictured[k] = Some(self.made(device, Way::Pictured(k)));
                return true;
            }
        }
        if self.pipelines.shading.is_none() {
            self.pipelines.shading = Some(self.made(device, Way::Shading));
            return true;
        }
        for k in 0..2 {
            if self.pipelines.crowns[k].is_none() {
                self.pipelines.crowns[k] = Some(self.made(device, Way::Crown(k)));
                return true;
            }
        }
        false
    }

    /// How far trees are drawn now, then bushes, each from where they begin
    /// to go to where none is left, metres: as far as a viewer asks and the
    /// ground carries them, and until the wood has opened out as far as they
    /// stand whole.
    pub fn reach_m(&self, effects: &Effects, sight: &Sight) -> [[f32; 2]; 2] {
        if self.kinds.is_empty() || !(effects.trees || effects.shrubs) {
            return [[0.0; 2]; 2];
        }
        let whole = self.rings(sight)[1];
        sight.plants_m.map(|carried_m| {
            let gone = effects.plants_reach_m.min(carried_m);
            let near = whole.min(gone);
            let gone = match self.pictures {
                None => near,
                Some(_) => near + (gone - near) * self.opened as f32,
            };
            let asked = effects.plants_reach_m * (1.0 - FOLIAGE_GOING);
            [asked.min(gone * (1.0 - GOING_LEAST)), gone]
        })
    }

    /// Where a picture begins and is whole, where its depth is a card's, and
    /// from where one alone is drawn, metres.
    fn rings(&self, sight: &Sight) -> [f32; 4] {
        // By the larger pictures: smaller ones are softer, never nearer.
        let texel_m = 2.0 * self.kinds[0].radius / SIDES[0] as f32;
        let begins = TEXEL_PX * texel_m * sight.line();
        let whole = begins * 1.25;
        let far = (DOT_PX * sight.line() / 9.0).max(whole * 4.0);
        [begins, whole, whole * 2.0, far]
    }

    /// Gathers what a sight sees of the plants of its patches, each by where
    /// its origin is from the eye, and what of them casts.
    #[expect(
        clippy::too_many_arguments,
        reason = "a sight, what it sees and what casts"
    )]
    pub fn place(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        instances: &mut Instances,
        effects: &Effects,
        sight: &Sight,
        seen: impl Iterator<Item = (PatchId, Vec3)>,
        casting: Option<Casting<'_, impl Iterator<Item = (PatchId, Vec3)>>>,
        clock: Option<fn() -> f64>,
    ) -> Placed {
        let now = || clock.map_or(0.0, |clock| clock());
        let begun = now();
        instances.counted = Default::default();
        let [trees_m, bushes_m] = self.reach_m(effects, sight);
        let reach_m = trees_m[1].max(bushes_m[1]);
        let mut placed = Placed::default();
        if reach_m <= 0.0 {
            return placed;
        }
        let rings = self.rings(sight);
        let bushes = if effects.shrubs {
            effects.undergrowth
        } else {
            0.0
        };
        let mut uniform = self.base;
        uniform.rings = rings;
        // A share of one draws the last of them too.
        uniform.reach = [trees_m[1], trees_m[0], sight.near, bushes * 1.01];
        uniform.shown = [
            f32::from(u8::from(effects.trees)),
            bushes_m[1],
            bushes_m[0],
            0.0,
        ];
        queue.write_buffer(&instances.uniform, 0, bytemuck::bytes_of(&uniform));
        let shown = |plant: &PlantRecord| match usize::from(plant.kind) < TREES {
            true => effects.trees,
            false => f32::from(plant.rank) < bushes * 1.01 * 255.0,
        };

        let mut whole: Vec<Whole> = Vec::new();
        let mut plots: Vec<Drawn> = Vec::new();
        let groves = |of: Vec<(PatchId, Vec3)>| {
            of.into_iter()
                .filter_map(|(id, center)| Some((center, self.table.grove(id)?)))
                .collect::<Vec<_>>()
        };
        let planes = planes(sight.clip);
        let [begins, ends, exact, plain] = rings;

        // In view: the nearest whole, and every plot by the rings it is in.
        let mut near: Vec<(u8, f32, f32, Whole)> = Vec::new();
        let mut by_form: [Vec<(f32, Drawn, Turned)>; FORMS - 1] = Default::default();
        instances.turns.begin(sight.clock_s);
        let turned_m = (begins + (ends - begins) * turns::FAR) * LARGEST;
        let groves_seen = groves(seen.collect());
        for &(center, grove) in &groves_seen {
            if out(&planes, center, grove.radius_m) {
                continue;
            }
            for (plot, records) in grove.plots() {
                let middle = center + plot.middle;
                let away = middle.length();
                let [least, most] = [away - plot.radius_m, away + plot.radius_m];
                if least > reach_m || out(&planes, middle, plot.radius_m) {
                    continue;
                }
                let drawn = Drawn {
                    center: center.to_array(),
                    held: [plot.place, plot.count],
                };
                let mut turned: Turned = [u32::MAX; 4];
                // The tallest tree gives way the farthest.
                if least <= turned_m {
                    turned = [0; 4];
                    for (own, plant) in records.iter().enumerate() {
                        if !shown(plant) {
                            continue;
                        }
                        let root = center + Vec3::from(plant.position);
                        let kind = &self.kinds[usize::from(plant.kind)];
                        let away = root.length();
                        let past = (away / self.size(plant) - begins) / (ends - begins);
                        let gone = match self.pictures {
                            None => past.clamp(0.0, 1.0),
                            Some(_) => {
                                let turn = instances.turns.turn(plant, past);
                                turned[own / 8] |= turn << (own % 8 * 4);
                                turn as f32 / WHOLE_TURN as f32
                            }
                        };
                        let [goes, ends] = match usize::from(plant.kind) < TREES {
                            true => trees_m,
                            false => bushes_m,
                        };
                        // What its picture draws of it is its share of what
                        // is left, so the two make one until it goes.
                        let gone = 1.0 - (1.0 - gone) * (1.0 - smoothstep(goes, ends, away));
                        let radius_m = (kind.middle + kind.radius) * plant.scale + 1.0;
                        if gone < 1.0 && !out(&planes, root, radius_m) {
                            near.push((plant.kind, gone, away, Whole::new(plant, root, gone)));
                        }
                    }
                }
                if self.pictures.is_none() {
                    continue;
                }
                let rings = [[0.0, exact], [exact, plain], [plain, reach_m]];
                for (run, [from, to]) in by_form.iter_mut().zip(rings) {
                    if most > from && least < to && turned != [0; 4] {
                        run.push((away, drawn, turned));
                    }
                }
            }
        }
        near.sort_unstable_by(|a, b| {
            let stands = |gone: f32| gone > 0.0;
            (a.0, stands(a.1))
                .cmp(&(b.0, stands(b.1)))
                .then(a.2.total_cmp(&b.2))
        });
        for (kind, gone, _, plant) in near {
            let runs = if gone > 0.0 {
                &mut placed.fading
            } else {
                &mut placed.whole
            };
            push(&mut runs[usize::from(kind)], &mut whole, plant);
        }
        for (run, drawn) in placed.pictured.iter_mut().zip(&mut by_form) {
            drawn.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
            for &(_, plot, _) in drawn.iter() {
                push(run, &mut plots, plot);
            }
        }

        if let Some((casters, matrices, seen)) = casting {
            let casters = groves(casters.collect());
            for (layer, matrix) in matrices.iter().enumerate() {
                let cascade = shadow::cascade_of(layer);
                let mut cast: Vec<(u8, Whole)> = Vec::new();
                for &(center, grove) in &casters {
                    for (plot, records) in grove.plots() {
                        let middle = center + plot.middle;
                        let least = middle.length() - plot.radius_m;
                        if least > reach_m
                            || !shadow::intersects(*matrix, middle, plot.radius_m)
                            || !seen.reaches(cascade, middle, plot.radius_m)
                        {
                            continue;
                        }
                        let covered = !shadow::finer(layer).is_empty()
                            && shadow::finer(layer)
                                .iter()
                                .filter_map(|&k| matrices.get(k))
                                .all(|&finer| shadow::within(finer, middle, plot.radius_m));
                        if self.pictures.is_some() && !covered {
                            let drawn = Drawn {
                                center: center.to_array(),
                                held: [plot.place, plot.count],
                            };
                            push(&mut placed.shading[layer], &mut plots, drawn);
                        }
                        if cascade != 0 || least > CAST_WHOLE_M {
                            continue;
                        }
                        for plant in records.iter().filter(|plant| shown(plant)) {
                            let root = center + Vec3::from(plant.position);
                            let top = self.kinds[usize::from(plant.kind)].top * plant.scale;
                            if root.length() < CAST_WHOLE_M
                                && shadow::intersects(*matrix, root, top)
                            {
                                cast.push((plant.kind, Whole::new(plant, root, 0.0)));
                            }
                        }
                    }
                }
                cast.sort_by_key(|(kind, _)| *kind);
                for (kind, plant) in cast {
                    push(
                        &mut placed.casting[layer][usize::from(kind)],
                        &mut whole,
                        plant,
                    );
                }
            }
            for (run, across) in placed.crowns.iter_mut().zip(CANOPY_M) {
                for &(center, grove) in &groves_seen {
                    for plot in &grove.plots {
                        // To the corner of the square the picture is.
                        let away = (center + plot.middle).length() - plot.radius_m;
                        if away < across * core::f32::consts::SQRT_2 {
                            let held = [plot.place, plot.count];
                            let center = center.to_array();
                            push(run, &mut plots, Drawn { center, held });
                        }
                    }
                }
            }
        }
        let turned: Vec<Turned> = by_form[0].iter().map(|&(_, _, turned)| turned).collect();
        let gathered = now();
        instances
            .whole
            .write(device, queue, bytemuck::cast_slice(&whole));
        instances
            .plots
            .write(device, queue, bytemuck::cast_slice(&plots));
        instances
            .turned
            .write(device, queue, bytemuck::cast_slice(&turned));
        if instances
            .group
            .as_ref()
            .is_none_or(|&(_, table)| table != self.tables)
        {
            instances.group = Some((self.group(device, &instances.uniform), self.tables));
        }
        instances.counted = self.counted(&placed, &plots);
        instances.spent = Spent {
            gather_ms: gathered - begun,
            write_ms: now() - gathered,
        };
        placed
    }

    /// A plant's size as its rings go by it: a small one turns to its
    /// picture nearer.
    fn size(&self, plant: &PlantRecord) -> f32 {
        match usize::from(plant.kind) < TREES {
            true => plant.scale,
            false => {
                plant.scale * self.kinds[usize::from(plant.kind)].radius / self.kinds[0].radius
            }
        }
    }

    fn counted(&self, placed: &Placed, plots: &[Drawn]) -> [Counted; 1 + CASCADES] {
        let mut counted = [Counted::default(); 1 + CASCADES];
        let mut meshes = |of: usize, runs: &[Range<u32>; PLANTS]| {
            for (kind, run) in self
                .kinds
                .iter()
                .zip(runs)
                .filter(|(_, run)| !run.is_empty())
            {
                counted[of].forms[0] += run.len() as u32;
                counted[of].draws += 1;
                counted[of].triangles[0] += u64::from(kind.count / 3) * run.len() as u64;
            }
        };
        meshes(0, &placed.whole);
        meshes(0, &placed.fading);
        for (layer, casting) in placed.casting.iter().take(CASCADES).enumerate() {
            meshes(1 + layer, casting);
        }
        let mut quads = |of: usize, form: usize, run: &Range<u32>| {
            if !run.is_empty() {
                let held = &plots[run.start as usize..run.end as usize];
                let plants: u32 = held.iter().map(|plot| plot.held[1]).sum();
                counted[of].forms[form] += plants;
                counted[of].draws += 1;
                counted[of].triangles[form] += u64::from(plants) * 2;
            }
        };
        for (k, run) in placed.pictured.iter().enumerate() {
            quads(0, k + 1, run);
        }
        for (layer, shading) in placed.shading.iter().take(CASCADES).enumerate() {
            quads(1 + layer, FORMS - 1, shading);
        }
        counted
    }

    /// Draws what a sight sees, but the forms `without` leaves out.
    pub fn draw(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        instances: &Instances,
        placed: &Placed,
        without: [bool; FORMS],
    ) {
        if !without[0] {
            self.meshes(pass, instances, &placed.whole, &self.pipelines.whole);
            self.meshes(pass, instances, &placed.fading, &self.pipelines.fading);
        }
        for (k, run) in placed.pictured.iter().enumerate() {
            if !without[k + 1] {
                self.plots(pass, instances, run, &self.pipelines.pictured[k]);
            }
        }
    }

    /// Draws what casts into one of the shadow maps' layers.
    pub fn draw_shadow(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        instances: &Instances,
        placed: &Placed,
        layer: usize,
    ) {
        let casting = &self.pipelines.whole_casting;
        self.meshes(pass, instances, &placed.casting[layer], casting);
        self.plots(
            pass,
            instances,
            &placed.shading[layer],
            &self.pipelines.shading,
        );
    }

    /// Draws the crowns from over them, for the ground to be shaded by:
    /// `view` is any group of the view's uniform alone.
    pub fn draw_crowns(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        view: &wgpu::BindGroup,
        instances: &Instances,
        placed: &Placed,
        mut measure: Option<&mut Measure>,
    ) {
        for (k, run) in placed.crowns.iter().enumerate() {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("crowns"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.canopy[1 + k],
                    resolve_target: None,
                    ops: wgpu::Operations {
                        // Open to the sky, and no crown over anything.
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: 1.0,
                            g: 1.0,
                            b: 1.0,
                            a: -1.0e4,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                    depth_slice: None,
                })],
                timestamp_writes: measure
                    .as_deref_mut()
                    .and_then(|measure| measure.writes(measure::CROWNS)),
                ..Default::default()
            });
            pass.set_bind_group(0, view, &[]);
            self.plots(&mut pass, instances, run, &self.pipelines.crowns[k]);
        }
    }

    fn meshes(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        instances: &Instances,
        runs: &[Range<u32>; PLANTS],
        pipeline: &Option<wgpu::RenderPipeline>,
    ) {
        let (Some(pipeline), Some((group, _))) = (pipeline, &instances.group) else {
            return;
        };
        if runs.iter().all(Range::is_empty) {
            return;
        }
        pass.set_pipeline(pipeline);
        pass.set_bind_group(1, group, &[]);
        for (kind, run) in self
            .kinds
            .iter()
            .zip(runs)
            .filter(|(_, run)| !run.is_empty())
        {
            pass.set_vertex_buffer(0, kind.vertices.slice(..));
            pass.set_vertex_buffer(1, instances.whole.buffer.slice(bytes::<Whole>(run)));
            pass.set_index_buffer(kind.indices.slice(..), wgpu::IndexFormat::Uint16);
            pass.draw_indexed(0..kind.count, 0, 0..run.len() as u32);
        }
    }

    fn plots(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        instances: &Instances,
        run: &Range<u32>,
        pipeline: &Option<wgpu::RenderPipeline>,
    ) {
        let (Some(pipeline), Some((group, _))) = (pipeline, &instances.group) else {
            return;
        };
        if run.is_empty() {
            return;
        }
        pass.set_pipeline(pipeline);
        pass.set_bind_group(1, group, &[]);
        if let Some((pictures, _)) = &self.pictures {
            pass.set_bind_group(2, pictures, &[]);
        }
        pass.set_vertex_buffer(0, instances.plots.buffer.slice(bytes::<Drawn>(run)));
        pass.set_vertex_buffer(1, instances.turned.buffer.slice(..));
        pass.set_index_buffer(self.quads.slice(..), wgpu::IndexFormat::Uint16);
        pass.draw_indexed(0..6 * PLOT as u32, 0, 0..run.len() as u32);
    }

    fn group(&self, device: &wgpu::Device, uniform: &wgpu::Buffer) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("foliage"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniform.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&self.table.view()),
                },
            ],
        })
    }

    fn pictured(&self, device: &wgpu::Device, pictures: &Pictures) -> wgpu::BindGroup {
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("plant pictures"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        let views: Vec<wgpu::TextureView> = pictures
            .large
            .iter()
            .chain(&pictures.small)
            .map(|texture| {
                texture.create_view(&wgpu::TextureViewDescriptor {
                    dimension: Some(wgpu::TextureViewDimension::D2Array),
                    ..Default::default()
                })
            })
            .collect();
        let mut entries: Vec<wgpu::BindGroupEntry<'_>> = (0u32..)
            .zip(&views)
            .map(|(binding, view)| wgpu::BindGroupEntry {
                binding,
                resource: wgpu::BindingResource::TextureView(view),
            })
            .collect();
        entries.push(wgpu::BindGroupEntry {
            binding: 4,
            resource: wgpu::BindingResource::Sampler(&sampler),
        });
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("plant pictures"),
            layout: &self.pictures_layout,
            entries: &entries,
        })
    }

    fn made(&self, device: &wgpu::Device, way: Way) -> wgpu::RenderPipeline {
        let (label, text, entry) = match way {
            Way::Whole => ("plant", source(WHOLE, false, false), Some("fs")),
            Way::Fading => (
                "plant fading",
                source(WHOLE, false, false),
                Some("fs_fading"),
            ),
            Way::WholeCasting => ("plant casting", source(WHOLE, true, false), None),
            Way::Pictured(0) => ("plant close", source(CARD, false, true), Some("fs_exact")),
            Way::Pictured(1) => ("plant middle", source(CARD, false, false), Some("fs")),
            Way::Pictured(_) => ("plant far", source(DOT, false, false), Some("fs")),
            Way::Shading => (
                "plant far casting",
                source(DOT, true, false),
                Some("fs_shadow"),
            ),
            Way::Crown(k) => ("crowns", crown_source(k), Some("fs")),
        };
        let casting = matches!(way, Way::WholeCasting | Way::Shading);
        let crown = matches!(way, Way::Crown(_));
        let meshes = matches!(way, Way::Whole | Way::Fading | Way::WholeCasting);
        let first = if casting || crown {
            &self.shadow_layout
        } else {
            &self.view_layout
        };
        let pictured = !meshes && !crown;
        let module = crate::shader(device, label, &text);
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some(label),
            bind_group_layouts: &[
                Some(first),
                Some(&self.layout),
                pictured.then_some(&self.pictures_layout),
            ],
            immediate_size: 0,
        });
        let targets = [Some(wgpu::ColorTargetState {
            format: self.format,
            // Each crown takes its own share of what is left open, and the
            // highest over a place is the one kept.
            blend: crown.then_some(wgpu::BlendState {
                color: wgpu::BlendComponent {
                    src_factor: wgpu::BlendFactor::Zero,
                    dst_factor: wgpu::BlendFactor::OneMinusSrc,
                    operation: wgpu::BlendOperation::Add,
                },
                alpha: wgpu::BlendComponent {
                    src_factor: wgpu::BlendFactor::One,
                    dst_factor: wgpu::BlendFactor::One,
                    operation: wgpu::BlendOperation::Max,
                },
            }),
            write_mask: wgpu::ColorWrites::ALL,
        })];
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(label),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs"),
                buffers: match way {
                    _ if meshes => &WHOLE_BUFFERS,
                    Way::Pictured(0) => &PLOT_BUFFERS,
                    _ => &PLOT_BUFFERS[..1],
                },
                compilation_options: Default::default(),
            },
            fragment: entry.map(|entry| wgpu::FragmentState {
                module: &module,
                entry_point: Some(entry),
                targets: if casting { &[] } else { &targets },
                compilation_options: Default::default(),
            }),
            primitive: Default::default(),
            depth_stencil: (!crown).then(|| wgpu::DepthStencilState {
                format: crate::DEPTH_FORMAT,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::GreaterEqual),
                stencil: Default::default(),
                bias: if casting {
                    shadow::BIAS
                } else {
                    Default::default()
                },
            }),
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        })
    }
}

/// The largest a plant is against its mesh, as they are sown: what a plot
/// is passed over by.
const LARGEST: f32 = 1.8;

/// A way the plants are drawn, as a pipeline is made for it.
#[derive(Clone, Copy)]
enum Way {
    Whole,
    Fading,
    WholeCasting,
    Pictured(usize),
    Shading,
    Crown(usize),
}

/// Texels a picture is across for a viewer, on a device.
fn side(device: &wgpu::Device, effects: &Effects) -> u32 {
    let small = effects.plants_reach_m <= NEAR_REACH_M || pack::blocks(device).is_none();
    SIDES[usize::from(small)]
}

fn smoothstep(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from).max(1e-3)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Puts one more at the end of a run that ends where `all` does.
fn push<T>(run: &mut Range<u32>, all: &mut Vec<T>, one: T) {
    let at = all.len() as u32;
    if run.start == run.end {
        *run = at..at;
    }
    debug_assert_eq!(run.end, at, "a run is of those pushed one after another");
    run.end = at + 1;
    all.push(one);
}

fn bytes<T>(run: &Range<u32>) -> Range<u64> {
    let size = size_of::<T>() as u64;
    u64::from(run.start) * size..u64::from(run.end) * size
}

/// The crowns from over them: both pictures, then each.
fn canopy(device: &wgpu::Device) -> [wgpu::TextureView; 3] {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("crowns"),
        size: wgpu::Extent3d {
            width: CANOPY,
            height: CANOPY,
            depth_or_array_layers: 2,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: crate::compose::SCENE_FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    });
    [None, Some(0), Some(1)].map(|layer| {
        texture.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(match layer {
                None => wgpu::TextureViewDimension::D2Array,
                Some(_) => wgpu::TextureViewDimension::D2,
            }),
            base_array_layer: layer.unwrap_or(0),
            array_layer_count: layer.map(|_| 1),
            ..Default::default()
        })
    })
}

/// The side planes of what a matrix sees, each turned in and of length one.
fn planes(clip: Mat4) -> [Vec4; 4] {
    let [x, y, w] = [clip.row(0), clip.row(1), clip.row(3)];
    [w + x, w - x, w + y, w - y].map(|p| p / p.truncate().length().max(1e-9))
}

fn out(planes: &[Vec4; 4], at: Vec3, radius_m: f32) -> bool {
    planes
        .iter()
        .any(|p| p.truncate().dot(at) + p.w < -radius_m)
}
