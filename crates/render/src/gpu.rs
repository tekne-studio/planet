//! Bringing up a device, the same way on every platform.

/// An adapter's device and queue. Cheap to clone pieces out of.
pub struct Gpu {
    pub adapter: wgpu::Adapter,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
}

impl Gpu {
    /// With a `surface` the adapter is one that can present to it; without,
    /// any adapter will do (headless). The fastest adapter there is.
    pub async fn new(
        instance: &wgpu::Instance,
        surface: Option<&wgpu::Surface<'_>>,
    ) -> Result<Gpu, String> {
        let adapter = Self::adapter(instance, surface, wgpu::PowerPreference::HighPerformance);
        Self::open(adapter.await?).await
    }

    /// The first step of [`Gpu::new`], on its own for a shell that says each
    /// step as it is reached: the adapter `power` prefers.
    pub async fn adapter(
        instance: &wgpu::Instance,
        surface: Option<&wgpu::Surface<'_>>,
        power: wgpu::PowerPreference,
    ) -> Result<wgpu::Adapter, String> {
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: power,
                compatible_surface: surface,
                force_fallback_adapter: false,
                apply_limit_buckets: false,
            })
            .await
            .map_err(|error| format!("no compatible GPU adapter: {error}"))?;
        log::info!("adapter: {:?}", adapter.get_info());
        Ok(adapter)
    }

    /// The second step: the adapter's device and queue.
    pub async fn open(adapter: wgpu::Adapter) -> Result<Gpu, String> {
        // The renderer needs nothing beyond what WebGL2 offers, so the floor
        // is the downlevel defaults, raised to what this adapter has.
        let mut required_limits =
            wgpu::Limits::downlevel_webgl2_defaults().using_resolution(adapter.limits());
        // Where it runs compute shaders, those too: what the pictures of the
        // plants are packed by, and only where they are.
        let downlevel = adapter.get_downlevel_capabilities().flags;
        if downlevel.contains(wgpu::DownlevelFlags::COMPUTE_SHADERS) {
            required_limits = wgpu::Limits {
                max_texture_dimension_1d: required_limits.max_texture_dimension_1d,
                max_texture_dimension_2d: required_limits.max_texture_dimension_2d,
                max_texture_dimension_3d: required_limits.max_texture_dimension_3d,
                ..wgpu::Limits::downlevel_defaults()
            };
        }
        // Timestamps where the adapter writes them, for a measure: a frame
        // writes none unless one runs; and the packed textures it reads.
        let required_features = adapter.features()
            & (wgpu::Features::TIMESTAMP_QUERY
                | wgpu::Features::TEXTURE_COMPRESSION_BC
                | wgpu::Features::TEXTURE_COMPRESSION_ASTC);
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: Some("planet"),
                required_features,
                required_limits,
                experimental_features: wgpu::ExperimentalFeatures::disabled(),
                memory_hints: wgpu::MemoryHints::default(),
                trace: wgpu::Trace::Off,
            })
            .await
            .map_err(|error| format!("failed to open the GPU device: {error}"))?;
        Ok(Gpu {
            adapter,
            device,
            queue,
        })
    }
}

/// The configuration both windowed shells present with. The format is sRGB
/// when the surface offers one; when it does not (browsers), the renderer
/// encodes in the shader instead.
pub fn surface_configuration(
    surface: &wgpu::Surface<'_>,
    adapter: &wgpu::Adapter,
    width: u32,
    height: u32,
) -> wgpu::SurfaceConfiguration {
    let formats = surface.get_capabilities(adapter).formats;
    let srgb = formats.iter().copied().find(wgpu::TextureFormat::is_srgb);
    wgpu::SurfaceConfiguration {
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        format: srgb.unwrap_or(formats[0]),
        width: width.max(1),
        height: height.max(1),
        present_mode: wgpu::PresentMode::AutoVsync,
        desired_maximum_frame_latency: 2,
        alpha_mode: wgpu::CompositeAlphaMode::Auto,
        view_formats: vec![],
        color_space: wgpu::SurfaceColorSpace::default(),
    }
}
