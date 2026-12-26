//! Packs the pictures of the plants in blocks on the GPU, as they are taken:
//! BC7 where it reads that, else ASTC.

use super::pictures::{Batch, CELLS, LARGE, read_entry};

/// The blocks a device reads that this can pack: none where it cannot run
/// the shader that packs them.
pub fn blocks(device: &wgpu::Device) -> Option<wgpu::TextureFormat> {
    let has = |feature| device.features().contains(feature);
    if device.limits().max_storage_buffers_per_shader_stage == 0 {
        None
    } else if has(wgpu::Features::TEXTURE_COMPRESSION_BC) {
        Some(wgpu::TextureFormat::Bc7RgbaUnorm)
    } else if has(wgpu::Features::TEXTURE_COMPRESSION_ASTC) {
        Some(wgpu::TextureFormat::Astc {
            block: wgpu::AstcBlock::B4x4,
            channel: wgpu::AstcChannel::Unorm,
        })
    } else {
        None
    }
}

/// The module that packs a batch whose pictures are `side` texels across.
pub fn source(format: wgpu::TextureFormat, side: u32) -> String {
    let astc = matches!(format, wgpu::TextureFormat::Astc { .. });
    format!(
        "const ASTC: bool = {astc};\nconst CELLS: u32 = {}u;\nconst SIDE: u32 = {side}u;\n{}",
        CELLS,
        crate::wgsl!("foliage_pack")
    )
}

pub struct Packer {
    pipeline: wgpu::ComputePipeline,
    group: wgpu::BindGroup,
    blocks: wgpu::Buffer,
    side: u32,
}

impl Packer {
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        format: wgpu::TextureFormat,
        batch: &Batch,
    ) -> Packer {
        let compute = wgpu::ShaderStages::COMPUTE;
        let buffer = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: compute,
            ty: wgpu::BindingType::Buffer {
                ty,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("plant blocks"),
            entries: &[
                read_entry(0, compute),
                read_entry(1, compute),
                buffer(2, wgpu::BufferBindingType::Storage { read_only: false }),
                buffer(3, wgpu::BufferBindingType::Uniform),
            ],
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("plant blocks"),
            source: wgpu::ShaderSource::Wgsl(source(format, batch.side).into()),
        });
        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("plant blocks"),
            layout: Some(
                &device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                    label: Some("plant blocks"),
                    bind_group_layouts: &[Some(&layout)],
                    immediate_size: 0,
                }),
            ),
            module: &module,
            entry_point: Some("cs"),
            compilation_options: Default::default(),
            cache: None,
        });
        let blocks = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("plant blocks"),
            size: u64::from(count(batch.side)) * 2 * 16,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let table = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("plant block tables"),
            size: 2048,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        queue.write_buffer(&table, 0, &tables());
        let whole = [0, 1].map(|k: usize| batch.bled[k].create_view(&Default::default()));
        let entry = |binding, resource| wgpu::BindGroupEntry { binding, resource };
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("plant blocks"),
            layout: &layout,
            entries: &[
                entry(0, wgpu::BindingResource::TextureView(&whole[0])),
                entry(1, wgpu::BindingResource::TextureView(&whole[1])),
                entry(2, blocks.as_entire_binding()),
                entry(3, table.as_entire_binding()),
            ],
        });
        Packer {
            pipeline,
            group,
            blocks,
            side: batch.side,
        }
    }

    /// Packs the two large levels of a batch and lays them in their layer,
    /// `at` in texels of the largest.
    pub fn pack(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        large: &[wgpu::Texture; 2],
        [x, y, z]: [u32; 3],
    ) {
        {
            let mut pass = encoder.begin_compute_pass(&Default::default());
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &self.group, &[]);
            pass.dispatch_workgroups((count(self.side) * 2).div_ceil(64), 1, 1);
        }
        for (k, texture) in large.iter().enumerate() {
            let mut offset = u64::from(count(self.side)) * 16 * k as u64;
            for level in 0..LARGE {
                let wide = (self.side >> level) * CELLS;
                let rows = wide / 4;
                encoder.copy_buffer_to_texture(
                    wgpu::TexelCopyBufferInfo {
                        buffer: &self.blocks,
                        layout: wgpu::TexelCopyBufferLayout {
                            offset,
                            bytes_per_row: Some(rows * 16),
                            rows_per_image: Some(rows),
                        },
                    },
                    wgpu::TexelCopyTextureInfo {
                        texture,
                        mip_level: level,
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
                offset += u64::from(rows * rows * 16);
            }
        }
    }
}

/// Blocks of the two large levels of a batch, as the shader lays them.
fn count(side: u32) -> u32 {
    let rows = side / 4 * CELLS;
    rows * rows + (rows / 2) * (rows / 2)
}

/// What ASTC's numbers of 192 steps ask of the packer: for each byte the
/// nearest number, for each number the byte it reads as, and for each five
/// threes the eight bits they share.
fn tables() -> [u8; 2048] {
    let mut out = [0; 2048];
    let read = |number: u32| {
        let a = (number & 1) * 0x1FF;
        let high = number >> 1 & 31;
        let b = high << 4 | high >> 4;
        let t = ((number >> 6) * 5 + b) ^ a;
        (a & 0x80 | t >> 2) as u8
    };
    for number in 0..192 {
        out[256 + number as usize] = read(number);
    }
    for byte in 0..=255u8 {
        out[byte as usize] = (0..192)
            .min_by_key(|&number| read(number).abs_diff(byte))
            .expect("some") as u8;
    }
    for t in (0..=255usize).rev() {
        let (c, d, e);
        if t >> 2 & 7 == 7 {
            c = (t >> 5) << 2 | t & 3;
            (d, e) = (2, 2);
        } else {
            c = t & 31;
            (d, e) = match t >> 5 & 3 {
                3 => (t >> 7, 2),
                low => (low, t >> 7),
            };
        }
        let [n0, n1, n2, n3, n4] = [0, 1, 2, 3, 4].map(|k| c >> k & 1);
        let (x, y, z) = if n0 + n1 == 2 {
            (n3 * 2 + (n2 & (1 - n3)), n4, 2)
        } else if n2 + n3 == 2 {
            (c & 3, 2, 2)
        } else {
            (n1 * 2 + (n0 & (1 - n1)), c >> 2 & 3, n4)
        };
        out[512 + x + 3 * y + 9 * z + 27 * d + 81 * e] = t as u8;
    }
    out
}
