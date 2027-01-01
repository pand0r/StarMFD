//! Draws the player's ship on the graphics card, into a texture that the skins paint like any other. A
//! tablet has four times the points of a PC's screen and a slower processor: drawn there (`model::picture`),
//! a ship whose gear moved took all of its time, and it no longer answered to the finger.
//!
//! `picture` stays for the tests, which have no graphics card, and for a window without one.

use std::cell::RefCell;
use std::mem::ManuallyDrop;
use std::sync::{Arc, Weak};

use eframe::egui::{mutex::RwLock, Color32, TextureId};
use eframe::egui_wgpu::{wgpu, RenderState, Renderer};
use wgpu::util::DeviceExt as _;

use crate::model::{Framed, Paint, Ship, Shown, View, FINE, LIGHT, STAY};

const COLOUR: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth24Plus;

struct Gpu {
    device: wgpu::Device,
    queue: wgpu::Queue,
    renderer: Arc<RwLock<Renderer>>,
    surfaces: wgpu::RenderPipeline,
    colours: wgpu::RenderPipeline,
    eye: wgpu::Buffer,
    ships: Vec<Mesh>,
}

/// A ship as the graphics card holds it.
struct Mesh {
    of: Weak<Ship>,
    corners: wgpu::Buffer,
    count: u32,
    places: wgpu::Texture,
    bind: wgpu::BindGroup,
}

/// A picture and what it takes to draw it.
pub struct Canvas {
    pub id: TextureId,
    size: [usize; 2],
    picture: wgpu::Texture,
    look: wgpu::TextureView,
    deep: wgpu::TextureView,
    depth: wgpu::TextureView,
    bind: wgpu::BindGroup,
    renderer: Arc<RwLock<Renderer>>,
}

impl Drop for Canvas {
    fn drop(&mut self) {
        self.renderer.write().free_texture(&self.id);
    }
}

// only the thread of the window draws. Never dropped: a thread drops what is its own at its very end, when the
// driver of the graphics card is gone already, and StarMFD crashed at every exit
thread_local! {
    static GPU: RefCell<Option<ManuallyDrop<Gpu>>> = const { RefCell::new(None) };
}

/// From now on `draw` works.
pub fn start(state: &RenderState) {
    GPU.set(Some(ManuallyDrop::new(Gpu::new(state.device.clone(), state.queue.clone(), Arc::clone(&state.renderer)))));
}

/// Whether ships are drawn on the graphics card.
pub fn ready() -> bool {
    GPU.with_borrow(Option::is_some)
}

/// The ship as large as fits into `size`, into `old` if that has the size. `None` without a graphics card.
pub fn draw(ship: &Arc<Ship>, out: [f32; 2], view: View, paint: Paint, size: [usize; 2], old: Option<Canvas>) -> Option<(Canvas, Shown)> {
    GPU.with_borrow_mut(|g| {
        let g = g.as_mut()?;
        let canvas = old.filter(|c| c.size == size).unwrap_or_else(|| g.canvas(size));
        let shown = g.draw(ship, out, view, paint, &canvas);
        Some((canvas, shown))
    })
}

fn texture(device: &wgpu::Device, [w, h]: [usize; 2], format: wgpu::TextureFormat, usage: wgpu::TextureUsages) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("ship"),
        size: wgpu::Extent3d { width: w as u32, height: h as u32, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage,
        view_formats: &[],
    })
}

fn floats(list: impl IntoIterator<Item = f32>) -> Vec<u8> {
    list.into_iter().flat_map(f32::to_le_bytes).collect()
}

impl Gpu {
    fn new(device: wgpu::Device, queue: wgpu::Queue, renderer: Arc<RwLock<Renderer>>) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("ship"), source: wgpu::ShaderSource::Wgsl(include_str!("ship.wgsl").into()) });
        let pipeline = |vertex: &str, fragment: &str, buffers: &[Option<wgpu::VertexBufferLayout>], targets: usize, depth: bool| {
            let target = Some(wgpu::ColorTargetState { format: COLOUR, blend: None, write_mask: wgpu::ColorWrites::ALL });
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("ship"),
                layout: None,
                vertex: wgpu::VertexState { module: &module, entry_point: Some(vertex), compilation_options: Default::default(), buffers },
                primitive: Default::default(),
                depth_stencil: depth.then(|| wgpu::DepthStencilState {
                    format: DEPTH,
                    depth_write_enabled: Some(true),
                    depth_compare: Some(wgpu::CompareFunction::Less),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState { module: &module, entry_point: Some(fragment), compilation_options: Default::default(), targets: &vec![target; targets] }),
                multiview_mask: None,
                cache: None,
            })
        };
        let corner = wgpu::VertexBufferLayout {
            array_stride: 24,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Snorm8x4, 2 => Snorm8x4, 3 => Uint32],
        };
        let surfaces = pipeline("corner", "surface", &[Some(corner)], 2, true);
        let colours = pipeline("whole", "colours", &[], 1, false);
        let eye = device.create_buffer(&wgpu::BufferDescriptor { label: Some("ship"), size: 96, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        Self { device, queue, renderer, surfaces, colours, eye, ships: Vec::new() }
    }

    fn canvas(&self, size: [usize; 2]) -> Canvas {
        use wgpu::TextureUsages as Use;
        let fine = size.map(|s| s * FINE);
        let view = |size, format, usage| texture(&self.device, size, format, usage).create_view(&Default::default());
        let picture = texture(&self.device, size, COLOUR, Use::RENDER_ATTACHMENT | Use::TEXTURE_BINDING | Use::COPY_SRC);
        let [look, deep] = [0, 1].map(|_| view(fine, COLOUR, Use::RENDER_ATTACHMENT | Use::TEXTURE_BINDING));
        let bind = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ship"),
            layout: &self.colours.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: self.eye.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&look) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&deep) },
            ],
        });
        let id = self.renderer.write().register_native_texture(&self.device, &picture.create_view(&Default::default()), wgpu::FilterMode::Linear);
        Canvas { id, size, picture, look, deep, depth: view(fine, DEPTH, Use::RENDER_ATTACHMENT), bind, renderer: Arc::clone(&self.renderer) }
    }

    fn mesh(&mut self, ship: &Arc<Ship>) -> usize {
        self.ships.retain(|m| m.of.strong_count() > 0);
        if let Some(at) = self.ships.iter().position(|m| std::ptr::eq(m.of.as_ptr(), Arc::as_ptr(ship))) {
            return at;
        }
        let small = |n: [f32; 3]| [n[0], n[1], n[2], 0.0].map(|v| (v * 127.0).round() as i8 as u8);
        let mut corners = Vec::with_capacity(ship.faces.len() * 72);
        for (f, soft) in ship.faces.iter().zip(&ship.soft) {
            let flat = small(ship.flat(f));
            for (i, soft) in f.iter().zip(soft) {
                let (p, part) = ship.points[*i as usize];
                p.iter().for_each(|v| corners.extend(v.to_le_bytes()));
                corners.extend(small(*soft));
                corners.extend(flat);
                corners.extend((part as u32).to_le_bytes());
            }
        }
        let places = texture(&self.device, [3, ship.parts.len()], wgpu::TextureFormat::Rgba32Float, wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST);
        let bind = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ship"),
            layout: &self.surfaces.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: self.eye.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&places.create_view(&Default::default())) },
            ],
        });
        let count = (corners.len() / 24) as u32;
        let corners = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("ship"), contents: &corners, usage: wgpu::BufferUsages::VERTEX });
        self.ships.push(Mesh { of: Arc::downgrade(ship), corners, count, places, bind });
        self.ships.len() - 1
    }

    fn draw(&mut self, ship: &Arc<Ship>, out: [f32; 2], view: View, paint: Paint, canvas: &Canvas) -> Shown {
        let mesh = self.mesh(ship);
        let mesh = &self.ships[mesh];
        let fine = canvas.size.map(|s| s * FINE);
        let f = Framed::new(ship, out, view, FINE, fine);
        // the nearest point a little behind the front, the farthest a little before the back
        let deep = 0.98 / f.span(2);
        let colour = |c: Color32| c.to_array().map(|v| v as f32 / 255.0);
        let [w, h] = fine.map(|s| s as f32);
        let eye = [
            [f.middle[0], f.middle[1], 2.0 * f.scale / w, 2.0 * f.scale / h],
            [f.middle[2], deep, f.far() * deep, 0.0],
            [LIGHT[0], LIGHT[1], LIGHT[2], 0.0],
            colour(paint.dark),
            colour(paint.light),
            colour(paint.line),
        ];
        self.queue.write_buffer(&self.eye, 0, &floats(eye.into_iter().flatten()));
        // a leg that is away: all of its corners in one point
        let away = STAY.map(|_| [0.0; 4]);
        let places = floats(f.seen_as.iter().flat_map(|m| m.unwrap_or(away)).flatten());
        let layout = wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(48), rows_per_image: None };
        self.queue.write_texture(mesh.places.as_image_copy(), &places, layout, mesh.places.size());

        let mut encoder = self.device.create_command_encoder(&Default::default());
        let clear = |view| {
            Some(wgpu::RenderPassColorAttachment { view, resolve_target: None, depth_slice: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store } })
        };
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("ship"),
                color_attachments: &[clear(&canvas.look), clear(&canvas.deep)],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &canvas.depth,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Discard }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            pass.set_pipeline(&self.surfaces);
            pass.set_bind_group(0, &mesh.bind, &[]);
            pass.set_vertex_buffer(0, mesh.corners.slice(..));
            pass.draw(0..mesh.count, 0..1);
        }
        {
            let picture = canvas.picture.create_view(&Default::default());
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor { label: Some("ship"), color_attachments: &[clear(&picture)], ..Default::default() });
            pass.set_pipeline(&self.colours);
            pass.set_bind_group(0, &canvas.bind, &[]);
            pass.draw(0..3, 0..1);
        }
        self.queue.submit([encoder.finish()]);
        f.shown()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{picture, sample_or_file};

    /// Both ways to draw a ship agree, so what the other tests and the pictures of `snap` show holds for the app.
    /// Without any graphics card (also none in software) there is nothing to compare.
    #[test]
    fn the_graphics_card_draws_what_the_processor_does() {
        let rt = tokio::runtime::Builder::new_current_thread().build().unwrap();
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let Ok(adapter) = rt.block_on(instance.request_adapter(&Default::default())) else { return eprintln!("no graphics card") };
        let (device, queue) = rt.block_on(adapter.request_device(&Default::default())).unwrap();
        let renderer = Arc::new(RwLock::new(Renderer::new(&device, COLOUR, Default::default())));
        GPU.set(Some(ManuallyDrop::new(Gpu::new(device.clone(), queue.clone(), renderer))));
        let ship = sample_or_file();
        let paint = Paint { dark: Color32::from_rgb(20, 45, 60), light: Color32::from_rgb(170, 230, 255), line: Color32::from_rgb(5, 15, 22) };
        // a row takes a multiple of 256 bytes
        let size = [192, 160];
        let mut old = None;
        for (out, pitch, turn) in [([0.0, 0.0], 0.95, 0.0), ([0.4, 0.6], 0.3, 0.0), ([1.0, 0.0], 0.0, 0.0), ([1.0, 1.0], 0.55, 1.57)] {
            let view = View { turn, pitch };
            let (canvas, shown) = draw(&ship, out, view, paint, size, old.take()).unwrap();
            let (want, at) = picture(&ship, out, view, paint, FINE, size);
            assert_eq!(shown.at([1.0, 2.0, 3.0]), at.at([1.0, 2.0, 3.0]));
            let buffer = device.create_buffer(&wgpu::BufferDescriptor { label: None, size: (size[0] * size[1] * 4) as u64, usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ, mapped_at_creation: false });
            let mut encoder = device.create_command_encoder(&Default::default());
            let layout = wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(size[0] as u32 * 4), rows_per_image: None };
            encoder.copy_texture_to_buffer(canvas.picture.as_image_copy(), wgpu::TexelCopyBufferInfo { buffer: &buffer, layout }, canvas.picture.size());
            queue.submit([encoder.finish()]);
            buffer.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
            device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
            let got = buffer.slice(..).get_mapped_range().unwrap().to_vec();
            let off: Vec<u32> = got.chunks(4).zip(want.pixels()).map(|(g, w)| g.iter().zip(w.to_array()).map(|(a, b)| a.abs_diff(b) as u32).max().unwrap()).collect();
            let (mean, wrong) = (off.iter().sum::<u32>() as f32 / off.len() as f32, off.iter().filter(|o| **o > 40).count());
            eprintln!("out {out:?} pitch {pitch}: {mean:.2} off on average, {wrong} points by more than 40");
            assert!(mean < 1.5 && wrong * 50 < off.len(), "out {out:?} pitch {pitch}: {mean} off on average, {wrong} points by more than 40");
            assert!(off.iter().zip(want.pixels()).any(|(_, w)| w.a() > 0));
            old = Some(canvas);
        }
        drop(old);
        GPU.set(None);
    }
}
