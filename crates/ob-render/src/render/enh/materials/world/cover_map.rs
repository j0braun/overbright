//! Wet Roads under cover: the cover zones around the eye in a top-down map (cover_map.wgsl), drawn when the
//! map's window or its zones change, read once a pixel by the main view (binding 17 of the world views'
//! group 0, wet_road_world.wgsl `wet_cover`). See [`super::cover`].
use glam::Vec2;

use super::cover::{Cover, MAP_SIZE, MAP_TEXELS, MAX_COVERS};
use crate::render::Gpu;

pub(crate) const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rg16Float;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct MapUniform {
    window: [f32; 4],
    zones: [Cover; MAX_COVERS],
}

/// The map a world renderer draws into ([`CoverMap::update`]).
pub(crate) struct CoverMap {
    pub(crate) view: wgpu::TextureView,
    uniform: wgpu::Buffer,
    /// The window and zones last drawn.
    drawn: Option<(Vec2, Vec<Cover>)>,
    pass: Option<(wgpu::RenderPipeline, wgpu::BindGroup)>,
}

/// A texture of `texels` a side in the map's format (1: the placeholder, which reads 0).
pub(crate) fn texture_view(device: &wgpu::Device, texels: u32) -> wgpu::TextureView {
    device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some("wet road cover map"),
            size: wgpu::Extent3d { width: texels, height: texels, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        })
        .create_view(&Default::default())
}

/// The map's pass and its group's layout, from the device's shared sets: a load makes them ahead
/// ([`crate::render::warm_scene_programs`]), so the first wet frame makes none.
pub(crate) fn programs(gpu: &Gpu) -> (wgpu::RenderPipeline, wgpu::BindGroupLayout) {
    let layout = crate::render::core::device_cache::bind_group_layout(gpu, &wgpu::BindGroupLayoutDescriptor {
        label: Some("wet road cover map"),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
            count: None,
        }],
    });
    let module = crate::render::core::device_cache::module(gpu, wgpu::ShaderModuleDescriptor {
        label: Some("wet road cover map"),
        source: wgpu::ShaderSource::Wgsl(include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/render/cover_map.wgsl")).into()),
    });
    let pl = crate::render::core::device_cache::pipeline_layout(gpu, &wgpu::PipelineLayoutDescriptor {
        label: Some("wet road cover map"),
        bind_group_layouts: &[Some(&layout)],
        immediate_size: 0,
    });
    let pipeline = crate::render::core::device_cache::render_pipeline(gpu, &wgpu::RenderPipelineDescriptor {
        label: Some("wet road cover map"),
        layout: Some(&pl),
        vertex: wgpu::VertexState { module: &module, entry_point: Some("vs_full"), compilation_options: Default::default(), buffers: &[] },
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some("fs_cover"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState { format: FORMAT, blend: None, write_mask: wgpu::ColorWrites::ALL })],
        }),
        primitive: Default::default(),
        depth_stencil: None,
        multisample: Default::default(),
        multiview_mask: None,
        cache: gpu.disk_pipeline_cache(),
    });
    (pipeline, layout)
}

impl CoverMap {
    pub(crate) fn new(device: &wgpu::Device) -> CoverMap {
        let uniform = crate::render::zeroed_buffer(
            device,
            &wgpu::BufferDescriptor {
                label: Some("wet road cover zones"),
                size: std::mem::size_of::<MapUniform>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            },
        );
        CoverMap { view: texture_view(device, MAP_TEXELS), uniform, drawn: None, pass: None }
    }

    fn pass(&mut self, gpu: &Gpu) -> &(wgpu::RenderPipeline, wgpu::BindGroup) {
        let uniform = &self.uniform;
        self.pass.get_or_insert_with(|| {
            let (pipeline, layout) = programs(gpu);
            let group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("wet road cover map"),
                layout: &layout,
                entries: &[wgpu::BindGroupEntry { binding: 0, resource: uniform.as_entire_binding() }],
            });
            (pipeline, group)
        })
    }

    /// Draw the map for the window at `centre` with `zones`, unless it holds them already (its own command
    /// buffer, submitted before the frame's). Returns the window the main view reads: centre x, y, size, on.
    pub(crate) fn update(&mut self, gpu: &Gpu, centre: Vec2, zones: &[Cover]) -> [f32; 4] {
        let window = [centre.x, centre.y, MAP_SIZE, 1.0];
        if self.drawn.as_ref().is_some_and(|(c, z)| *c == centre && z == zones) {
            return window;
        }
        let mut u = MapUniform { window: [centre.x, centre.y, MAP_SIZE, 0.0], zones: [Cover::default(); MAX_COVERS] };
        let n = zones.len().min(MAX_COVERS);
        u.zones[..n].copy_from_slice(&zones[..n]);
        u.window[3] = n as f32;
        gpu.queue.write_buffer(&self.uniform, 0, bytemuck::bytes_of(&u));
        let (pipeline, group) = self.pass(gpu).clone();
        let mut encoder =
            gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("wet road cover map") });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("wet road cover map"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&pipeline);
            pass.set_bind_group(0, &group, &[]);
            pass.draw(0..3, 0..1);
        }
        crate::prof::gpu::mark(&mut encoder, "graphics: wet road cover map");
        gpu.queue.submit([encoder.finish()]);
        self.drawn = Some((centre, zones.to_vec()));
        window
    }
}
