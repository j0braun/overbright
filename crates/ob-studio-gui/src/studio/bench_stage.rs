//! The Bench's stage: the game's own car models, textured and lit as the garage lights a car, drawn by the car renderer
//! into a picture each (read from the player's game files like the rest of Studio; nothing is shipped or saved). The
//! page asks for pictures ([`Want`]) while it draws; [`Stage::render`] draws them after the egui pass with the GPU
//! (`Studio::render_view`) and hands the page the textures for the next frame.

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::mpsc;

use glam::Mat4;
use ob_assets::car::Car;
use ob_core::draw::camera::Camera;
use ob_formats::exe_tables::constants::garage::IN_GAME_RIG;
use ob_render::render::car::CarRenderer;
use ob_render::render::car::lighting::CarLighting;
use ob_render::render::{Gpu, RenderOptions, create_depth};

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
/// Pictures are never drawn larger than this (pixels a side).
pub const MAX_PX: u32 = 1800;

/// A picture the page wants this frame.
#[derive(Clone, Debug)]
pub struct Want {
    /// 0 and 1: the turntable's car, or compare's A and B.
    pub slot: usize,
    pub model: String,
    pub camera: Camera,
    pub world: Mat4,
    pub size: (u32, u32),
}

/// A drawn picture: the egui texture and its size.
#[derive(Clone, Copy, Debug)]
pub struct Picture {
    pub id: egui::TextureId,
    pub size: (u32, u32),
}

enum Built {
    Loading(mpsc::Receiver<Result<Car, String>>),
    Ready(Box<Car>),
    Failed,
}

struct Slot {
    model: String,
    renderer: CarRenderer,
    colour: wgpu::TextureView,
    depth: wgpu::TextureView,
    size: (u32, u32),
    id: egui::TextureId,
}

#[derive(Default)]
pub struct Stage {
    root: Option<PathBuf>,
    built: HashMap<String, Built>,
    slots: [Option<Slot>; 2],
    /// The models are still loading (the window keeps drawing).
    pub busy: bool,
}

impl Stage {
    pub fn set_root(&mut self, root: Option<PathBuf>) {
        if self.root != root {
            self.root = root;
            self.built.clear();
            self.slots = [None, None];
        }
    }

    /// The picture of `slot` as drawn last, if it was drawn.
    pub fn picture(&self, slot: usize) -> Option<Picture> {
        self.slots.get(slot)?.as_ref().map(|s| Picture { id: s.id, size: s.size })
    }

    /// Drops the pictures and the models (the page is left).
    pub fn release(&mut self) {
        self.slots = [None, None];
    }

    fn load(&mut self, model: &str) {
        if self.built.contains_key(model) {
            return;
        }
        let Some(root) = self.root.clone() else { return };
        let (tx, rx) = mpsc::channel();
        let name = model.to_string();
        std::thread::spawn(move || {
            let r = Car::load_with(&root, &name, &BTreeMap::new()).map_err(|e| format!("{name}: {e:#}"));
            let _ = tx.send(r);
        });
        self.built.insert(model.to_string(), Built::Loading(rx));
    }

    /// Draws every wanted picture (before egui draws the frame).
    pub fn render(
        &mut self,
        gpu: &Gpu,
        egui_r: &mut egui_wgpu::Renderer,
        encoder: &mut wgpu::CommandEncoder,
        wants: &[Want],
    ) {
        for w in wants {
            self.load(&w.model);
        }
        self.busy = false;
        for b in self.built.values_mut() {
            if let Built::Loading(rx) = b {
                match rx.try_recv() {
                    Ok(Ok(car)) => *b = Built::Ready(Box::new(car)),
                    Ok(Err(e)) => {
                        log::warn!("bench car: {e}");
                        *b = Built::Failed;
                    }
                    Err(mpsc::TryRecvError::Empty) => self.busy = true,
                    Err(_) => *b = Built::Failed,
                }
            }
        }
        let opts = RenderOptions::default();
        for w in wants {
            let Some(Built::Ready(car)) = self.built.get(&w.model) else { continue };
            let size = (w.size.0.clamp(16, MAX_PX), w.size.1.clamp(16, MAX_PX));
            let fresh = self.slots[w.slot].as_ref().is_none_or(|s| s.model != w.model);
            let resized = self.slots[w.slot].as_ref().is_none_or(|s| s.size != size);
            if fresh || resized {
                let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
                    label: Some("bench car"),
                    size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: FORMAT,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                });
                let colour = texture.create_view(&Default::default());
                let depth = create_depth(gpu, size.0, size.1);
                let old = self.slots[w.slot].take();
                let id = match &old {
                    Some(o) => {
                        egui_r.update_egui_texture_from_wgpu_texture(
                            &gpu.device,
                            &colour,
                            wgpu::FilterMode::Linear,
                            o.id,
                        );
                        o.id
                    }
                    None => egui_r.register_native_texture(&gpu.device, &colour, wgpu::FilterMode::Linear),
                };
                let renderer = match old {
                    Some(o) if o.model == w.model => o.renderer,
                    _ => CarRenderer::new(gpu, car, FORMAT, &opts),
                };
                self.slots[w.slot] = Some(Slot { model: w.model.clone(), renderer, colour, depth, size, id });
            }
            let Some(slot) = self.slots[w.slot].as_ref() else { continue };
            let t = crate::editor::theme::tokens();
            let panel = crate::editor::theme::over(t.panel, t.slab.over(t.page));
            let clear = wgpu::Color {
                r: f64::from(panel.r()) / 255.0,
                g: f64::from(panel.g()) / 255.0,
                b: f64::from(panel.b()) / 255.0,
                a: 1.0,
            };
            drop(encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("bench clear"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &slot.colour,
                    resolve_target: None,
                    depth_slice: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(clear), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &slot.depth,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            }));
            let aspect = size.0 as f32 / size.1 as f32;
            let lighting = CarLighting::frontend(&IN_GAME_RIG, &w.camera, w.world);
            let poses = crate::editor::sim::cars::wheel_poses(None, car.camber);
            slot.renderer.render(
                gpu,
                encoder,
                &slot.colour,
                &slot.depth,
                w.camera.view_projection(aspect),
                w.camera.view(),
                &lighting,
                w.world,
                &poses,
                &opts,
            );
        }
        // A slot nobody asked for this frame keeps its last picture.
    }
}
