//! The scene on the GPU. gpui does not share its device, so the scene uses its own. It draws into a
//! picture (four samples, with a depth buffer), which the CPU reads and gpui paints as an image. A
//! canvas draws again only when its picture has changed.

use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use glam::{Mat3, Mat4, Vec3};
use gpui::{App, Global, RenderImage};
use image::{Frame, RgbaImage};

use crate::geometry::{self, Triangles, Vertex};

const SAMPLES: u32 = 4;
/// As gpui keeps its pictures: blue first, in gamma.
const COLOR: wgpu::TextureFormat = wgpu::TextureFormat::Bgra8UnormSrgb;
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

/// The primitive kinds every scene shares, uploaded once.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Primitive {
    Box,
    Sphere,
    Cylinder,
    Cone,
    Plane,
    Torus,
}

impl Primitive {
    pub const ALL: [Primitive; 6] = [
        Primitive::Box,
        Primitive::Sphere,
        Primitive::Cylinder,
        Primitive::Cone,
        Primitive::Plane,
        Primitive::Torus,
    ];

    pub fn triangles(self) -> Triangles {
        match self {
            Primitive::Box => geometry::box_shape(),
            Primitive::Sphere => geometry::sphere(),
            Primitive::Cylinder => geometry::cylinder(),
            Primitive::Cone => geometry::cone(),
            Primitive::Plane => geometry::plane(),
            Primitive::Torus => geometry::torus(),
        }
    }
}

/// What one draw draws: a primitive, or an app's mesh known by the hash of its triangles.
#[derive(Clone, Debug)]
pub(crate) enum MeshRef {
    Primitive(Primitive),
    Mesh { key: u64, triangles: Arc<Triangles> },
}

/// One mesh drawn once: its model matrix, the matrix its normals turn by, and its linear color.
#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct Instance {
    model: [[f32; 4]; 4],
    normal: [[f32; 4]; 3],
    color: [f32; 4],
}

impl Instance {
    pub fn new(model: Mat4, color: [f32; 4]) -> Self {
        let n = Mat3::from_mat4(model).inverse().transpose();
        let column = |v: Vec3| [v.x, v.y, v.z, 0.0];
        Self {
            model: model.to_cols_array_2d(),
            normal: [column(n.x_axis), column(n.y_axis), column(n.z_axis)],
            color,
        }
    }

    /// Whether it is scaled by less than nothing along one axis or all three.
    fn mirrored(&self) -> bool {
        Mat4::from_cols_array_2d(&self.model).determinant() < 0.0
    }
}

/// One corner of a line, its color linear with straight alpha.
#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct LineVertex {
    pub position: [f32; 3],
    pub color: [f32; 4],
}

/// The frame's camera, lights and fog, as the shaders read them.
#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct Uniforms {
    pub view_proj: [[f32; 4]; 4],
    pub view: [[f32; 4]; 4],
    pub sun: [f32; 4],
    pub sky: [f32; 4],
    pub ground: [f32; 4],
    pub fog_color: [f32; 4],
    pub fog: [f32; 4],
    /// Where the camera stands, for the sun's highlight.
    pub eye: [f32; 4],
}

/// Everything one canvas draws in a frame.
#[derive(Clone, Debug)]
pub(crate) struct Picture {
    pub uniforms: Uniforms,
    /// The ground behind everything, linear.
    pub clear: [f32; 4],
    pub meshes: Vec<(MeshRef, Instance)>,
    /// Lines drawn over the meshes, tested against their depth: the grid and the outline.
    pub lines: Vec<LineVertex>,
}

impl Picture {
    /// What the picture is known by at `size`: the same key draws the same pixels.
    pub fn key(&self, size: [u32; 2]) -> u64 {
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        size.hash(&mut hasher);
        bytemuck::bytes_of(&self.uniforms).hash(&mut hasher);
        bytemuck::cast_slice::<f32, u8>(&self.clear).hash(&mut hasher);
        for (mesh, instance) in &self.meshes {
            match mesh {
                MeshRef::Primitive(primitive) => primitive.hash(&mut hasher),
                MeshRef::Mesh { key, .. } => key.hash(&mut hasher),
            }
            bytemuck::bytes_of(instance).hash(&mut hasher);
        }
        bytemuck::cast_slice::<LineVertex, u8>(&self.lines).hash(&mut hasher);
        hasher.finish()
    }
}

struct Target {
    size: [u32; 2],
    color: wgpu::TextureView,
    depth: wgpu::TextureView,
    resolved: wgpu::Texture,
    read: wgpu::Buffer,
    uniforms: wgpu::Buffer,
    frame: wgpu::BindGroup,
}

/// What one canvas keeps on the GPU between its pictures.
#[derive(Default)]
pub(crate) struct Slot {
    /// The device it was made on.
    device: u64,
    target: Option<Target>,
    /// The app's meshes in the last picture.
    meshes: HashMap<u64, wgpu::Buffer>,
    /// The size of the picture that the device had no memory for.
    starved: Option<[u32; 2]>,
}

impl Slot {
    /// Whether the device had no memory for the last picture.
    pub fn starved(&self) -> bool {
        self.starved.is_some()
    }
}

/// What the device refused.
#[derive(Debug, PartialEq)]
enum Refused {
    /// It had no memory for a texture or a buffer.
    Memory,
    /// A fault in here.
    Fault(String),
}

impl Refused {
    fn of(error: &wgpu::Error) -> Self {
        match error {
            wgpu::Error::OutOfMemory { .. } => Self::Memory,
            fault => Self::Fault(fault.to_string()),
        }
    }
}

/// The device the scenes draw on, and what they all draw with.
pub(crate) struct Gpu {
    /// Which device of the app's it is, counted from 1.
    number: u64,
    /// Set when the driver takes the device away: a reset, or an unplugged GPU.
    lost: Arc<AtomicBool>,
    /// The first thing the device refused: a fault in here, unless the device is lost, which is
    /// told only after what it refused.
    refused: Arc<Mutex<Option<Refused>>>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    /// For a mesh as it is, and for one mirrored, whose corners turn the other way round.
    mesh_pipelines: [wgpu::RenderPipeline; 2],
    line_pipeline: wgpu::RenderPipeline,
    frame_layout: wgpu::BindGroupLayout,
    primitives: wgpu::Buffer,
    ranges: HashMap<Primitive, std::ops::Range<u32>>,
}

/// The one device of the app, made when its first scene is drawn and again after it is lost; `None`
/// where there is no GPU.
struct Shared(Option<Arc<Gpu>>);

impl Global for Shared {}

impl Gpu {
    pub fn of(cx: &mut App) -> Option<Arc<Self>> {
        let lost = |shared: &Shared| shared.0.as_ref().is_some_and(|gpu| gpu.lost());
        if cx.try_global::<Shared>().is_none_or(lost) {
            let gpu = gpui::block_on(Self::open()).map(Arc::new);
            cx.set_global(Shared(gpu));
        }
        cx.global::<Shared>().0.clone()
    }

    async fn open() -> Option<Self> {
        let adapter = wgpu::Instance::default()
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                ..Default::default()
            })
            .await
            .ok()?;
        let wanted = wgpu::DeviceDescriptor {
            required_limits: wgpu::Limits {
                max_buffer_size: adapter.limits().max_buffer_size,
                ..Default::default()
            },
            ..Default::default()
        };
        let (device, queue) = adapter.request_device(&wanted).await.ok()?;
        Some(Self::new(device, queue))
    }

    pub fn lost(&self) -> bool {
        self.lost.load(Ordering::Relaxed)
    }

    fn new(device: wgpu::Device, queue: wgpu::Queue) -> Self {
        static COUNT: AtomicU64 = AtomicU64::new(0);
        let lost = Arc::new(AtomicBool::new(false));
        let told = lost.clone();
        device.set_device_lost_callback(move |_, _| told.store(true, Ordering::Relaxed));
        let refused = Arc::<Mutex<Option<Refused>>>::default();
        let hears = refused.clone();
        device.on_uncaptured_error(Arc::new(move |error: wgpu::Error| {
            hears.lock().unwrap().get_or_insert(Refused::of(&error));
        }));
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("scene shaders"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders.wgsl").into()),
        });
        let frame_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("scene frame"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let scene_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("scene"),
            bind_group_layouts: &[Some(&frame_layout)],
            immediate_size: 0,
        });
        let depth = |write: bool| wgpu::DepthStencilState {
            format: DEPTH,
            depth_write_enabled: Some(write),
            depth_compare: Some(wgpu::CompareFunction::LessEqual),
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        };
        let multisample = wgpu::MultisampleState {
            count: SAMPLES,
            ..Default::default()
        };
        let mesh_pipeline = |front_face| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("scene meshes"),
                layout: Some(&scene_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("mesh_vs"),
                    compilation_options: Default::default(),
                    buffers: &[
                        Some(wgpu::VertexBufferLayout {
                            array_stride: std::mem::size_of::<Vertex>() as u64,
                            step_mode: wgpu::VertexStepMode::Vertex,
                            attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3],
                        }),
                        Some(wgpu::VertexBufferLayout {
                            array_stride: std::mem::size_of::<Instance>() as u64,
                            step_mode: wgpu::VertexStepMode::Instance,
                            attributes: &wgpu::vertex_attr_array![
                                2 => Float32x4, 3 => Float32x4, 4 => Float32x4, 5 => Float32x4,
                                6 => Float32x4, 7 => Float32x4, 8 => Float32x4, 9 => Float32x4
                            ],
                        }),
                    ],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some("mesh_fs"),
                    compilation_options: Default::default(),
                    targets: &[Some(COLOR.into())],
                }),
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleList,
                    front_face,
                    cull_mode: Some(wgpu::Face::Back),
                    ..Default::default()
                },
                depth_stencil: Some(depth(true)),
                multisample,
                multiview_mask: None,
                cache: None,
            })
        };
        let mesh_pipelines = [wgpu::FrontFace::Ccw, wgpu::FrontFace::Cw].map(mesh_pipeline);
        let line_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("scene lines"),
            layout: Some(&scene_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("line_vs"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<LineVertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x4],
                })],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("line_fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: COLOR,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::LineList,
                ..Default::default()
            },
            depth_stencil: Some(depth(false)),
            multisample,
            multiview_mask: None,
            cache: None,
        });
        let mut vertices = Vec::new();
        let mut ranges = HashMap::new();
        for primitive in Primitive::ALL {
            let start = vertices.len() as u32;
            vertices.extend(primitive.triangles().vertices);
            ranges.insert(primitive, start..vertices.len() as u32);
        }
        let primitives = buffer(&device, &queue, "scene primitives", &vertices);
        Self {
            number: COUNT.fetch_add(1, Ordering::Relaxed) + 1,
            lost,
            refused,
            device,
            queue,
            mesh_pipelines,
            line_pipeline,
            frame_layout,
            primitives,
            ranges,
        }
    }

    fn target(&self, size: [u32; 2]) -> Target {
        let texture = |label, samples, format, usage| {
            self.device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: extent(size),
                mip_level_count: 1,
                sample_count: samples,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage,
                texture_binding_view_dimension: None,
                view_formats: &[],
            })
        };
        let drawn = wgpu::TextureUsages::RENDER_ATTACHMENT;
        let view = |texture: wgpu::Texture| texture.create_view(&Default::default());
        let uniforms = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("scene frame"),
            size: std::mem::size_of::<Uniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Target {
            size,
            color: view(texture("scene color", SAMPLES, COLOR, drawn)),
            depth: view(texture("scene depth", SAMPLES, DEPTH, drawn)),
            resolved: texture("scene picture", 1, COLOR, drawn | wgpu::TextureUsages::COPY_SRC),
            read: self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("scene picture"),
                size: u64::from(stride(size)) * u64::from(size[1]),
                usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            frame: self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("scene frame"),
                layout: &self.frame_layout,
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniforms.as_entire_binding(),
                }],
            }),
            uniforms,
        }
    }

    fn vertices<T: bytemuck::Pod>(&self, label: &str, data: &[T]) -> wgpu::Buffer {
        buffer(&self.device, &self.queue, label, data)
    }

    /// Draws `picture` at `size` pixels and reads it back, ready for the window to paint; `None`
    /// when the device is lost on the way, or has no memory for the picture.
    pub fn draw(&self, slot: &mut Slot, size: [u32; 2], picture: &Picture) -> Option<Arc<RenderImage>> {
        let limits = self.device.limits();
        let size = size.map(|side| side.min(limits.max_texture_dimension_2d));
        if slot.device != self.number {
            *slot = Slot {
                device: self.number,
                ..Slot::default()
            };
        }
        if slot.starved == Some(size) {
            // the same size gets the same answer, so it is not asked for again
            return None;
        }
        if slot.target.as_ref().is_none_or(|target| target.size != size) {
            slot.target = Some(self.target(size));
        }
        let mut kept = HashMap::new();
        for (mesh, _) in &picture.meshes {
            if let MeshRef::Mesh { key, triangles } = mesh
                && !kept.contains_key(key)
                && !triangles.vertices.is_empty()
                // one larger than the GPU holds is left out
                && size_of_val(&triangles.vertices[..]) as u64 <= limits.max_buffer_size
            {
                let buffer = slot
                    .meshes
                    .remove(key)
                    .unwrap_or_else(|| self.vertices("scene mesh", &triangles.vertices));
                kept.insert(*key, buffer);
            }
        }
        slot.meshes = kept;
        let target = slot.target.as_ref()?;
        self.queue
            .write_buffer(&target.uniforms, 0, bytemuck::bytes_of(&picture.uniforms));
        let instances: Vec<Instance> = picture.meshes.iter().map(|(_, instance)| *instance).collect();
        let instances = (!instances.is_empty()).then(|| self.vertices("scene instances", &instances));
        let lines = (!picture.lines.is_empty()).then(|| self.vertices("scene lines", &picture.lines));

        let [r, g, b, a] = picture.clear.map(f64::from);
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("scene") });
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("scene"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &target.color,
                resolve_target: Some(&target.resolved.create_view(&Default::default())),
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color { r, g, b, a }),
                    store: wgpu::StoreOp::Discard,
                },
                depth_slice: None,
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &target.depth,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Discard,
                }),
                stencil_ops: None,
            }),
            ..Default::default()
        });
        pass.set_bind_group(0, &target.frame, &[]);
        if let Some(instances) = &instances {
            pass.set_vertex_buffer(1, instances.slice(..));
            for (index, (mesh, one)) in picture.meshes.iter().enumerate() {
                let instance = index as u32..index as u32 + 1;
                pass.set_pipeline(&self.mesh_pipelines[usize::from(one.mirrored())]);
                match mesh {
                    MeshRef::Primitive(primitive) => {
                        pass.set_vertex_buffer(0, self.primitives.slice(..));
                        pass.draw(self.ranges[primitive].clone(), instance);
                    }
                    MeshRef::Mesh { key, triangles } => {
                        if let Some(buffer) = slot.meshes.get(key) {
                            pass.set_vertex_buffer(0, buffer.slice(..));
                            pass.draw(0..triangles.vertices.len() as u32, instance);
                        }
                    }
                }
            }
        }
        if let Some(lines) = &lines {
            pass.set_pipeline(&self.line_pipeline);
            pass.set_vertex_buffer(0, lines.slice(..));
            pass.draw(0..picture.lines.len() as u32, 0..1);
        }
        drop(pass);
        encoder.copy_texture_to_buffer(
            target.resolved.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &target.read,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(stride(size)),
                    rows_per_image: None,
                },
            },
            extent(size),
        );
        self.queue.submit([encoder.finish()]);
        let image = self.read(target);
        let refused = self.refused.lock().unwrap().take().filter(|_| !self.lost());
        match refused {
            Some(Refused::Memory) => {
                // the slot gives back what it holds, and the canvas says that it cannot draw
                *slot = Slot {
                    device: self.number,
                    starved: Some(size),
                    ..Slot::default()
                };
                return None;
            }
            Some(Refused::Fault(error)) => panic!("the scene's GPU: {error}"),
            None => slot.starved = None,
        }
        image.map(|image| Arc::new(RenderImage::new([Frame::new(image)])))
    }

    /// The picture as the GPU left it, once it is done, its rows without the padding between them.
    fn read(&self, target: &Target) -> Option<RgbaImage> {
        let [width, height] = target.size;
        target.read.map_async(wgpu::MapMode::Read, .., |_| {});
        self.device.poll(wgpu::PollType::wait_indefinitely()).ok()?;
        let pixels = {
            let mapped = target.read.get_mapped_range(..).ok()?;
            let (row, stride) = (width as usize * 4, stride(target.size) as usize);
            let mut pixels = Vec::with_capacity(row * height as usize);
            for line in mapped.chunks_exact(stride) {
                pixels.extend_from_slice(&line[..row]);
            }
            pixels
        };
        target.read.unmap();
        RgbaImage::from_raw(width, height, pixels)
    }
}

/// A buffer of vertices written through the queue: `create_buffer_init` panics on a lost device.
fn buffer<T: bytemuck::Pod>(device: &wgpu::Device, queue: &wgpu::Queue, label: &str, data: &[T]) -> wgpu::Buffer {
    let bytes = bytemuck::cast_slice(data);
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size: bytes.len() as u64,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    queue.write_buffer(&buffer, 0, bytes);
    buffer
}

fn extent([width, height]: [u32; 2]) -> wgpu::Extent3d {
    wgpu::Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    }
}

/// The bytes from one row to the next as a texture is copied out.
fn stride([width, _]: [u32; 2]) -> u32 {
    (width * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A box through a sphere, under a camera looking down at both: the depth buffer decides which
    /// covers which, so the picture shows the sphere's cap above the box and the box's corners past it.
    fn proof_picture(aspect: f32) -> Picture {
        let view = glam::camera::rh::view::look_at_mat4(Vec3::new(2.5, 2.0, 3.0), Vec3::ZERO, Vec3::Y);
        let projection = glam::camera::rh::proj::directx::perspective(42f32.to_radians(), aspect, 0.1, 1000.0);
        let srgb = |r: u8, g: u8, b: u8| {
            let [r, g, b] = [r, g, b].map(|c| ((f32::from(c) / 255.0 + 0.055) / 1.055).powf(2.4));
            [r, g, b, 1.0]
        };
        let ground = srgb(0xf4, 0xf6, 0xf8);
        Picture {
            uniforms: Uniforms {
                view_proj: (projection * view).to_cols_array_2d(),
                view: view.to_cols_array_2d(),
                sun: Vec3::new(-8.0, 14.0, 6.0).normalize().extend(2.2).to_array(),
                sky: [1.0, 1.0, 1.0, 1.6],
                ground: srgb(0x44, 0x55, 0x66),
                fog_color: ground,
                fog: [40.0, 90.0, 0.0, 0.0],
                eye: [2.5, 2.0, 3.0, 1.0],
            },
            clear: ground,
            meshes: vec![
                (
                    MeshRef::Primitive(Primitive::Box),
                    Instance::new(Mat4::from_scale(Vec3::splat(1.2)), srgb(70, 130, 180)),
                ),
                (
                    MeshRef::Primitive(Primitive::Sphere),
                    Instance::new(
                        Mat4::from_translation(Vec3::new(0.0, 0.3, 0.0)) * Mat4::from_scale(Vec3::splat(1.5)),
                        srgb(178, 34, 34),
                    ),
                ),
            ],
            lines: vec![
                LineVertex {
                    position: [-2.0, 0.0, 0.0],
                    color: [1.0, 0.0, 0.0, 1.0],
                },
                LineVertex {
                    position: [2.0, 0.0, 0.0],
                    color: [1.0, 0.0, 0.0, 1.0],
                },
            ],
        }
    }

    #[test]
    fn a_depth_tested_scene_is_drawn_and_read_back() {
        let Some(gpu) = gpui::block_on(Gpu::open()) else {
            return;
        };
        // a width whose rows are padded
        let size = [330, 240];
        let mut slot = Slot::default();
        let image = gpu.draw(&mut slot, size, &proof_picture(330.0 / 240.0)).unwrap();
        let bytes = image.as_bytes(0).unwrap();
        assert_eq!(bytes.len(), 330 * 240 * 4);
        let at = |x: usize, y: usize| {
            let i = (y * 330 + x) * 4;
            [bytes[i + 2], bytes[i + 1], bytes[i], bytes[i + 3]]
        };
        assert_eq!(at(2, 2), [0xf4, 0xf6, 0xf8, 0xff]);
        // the sphere's cap stands over the box, the box's near side under it
        let [r, _, b, _] = at(165, 80);
        assert!(r > b, "the sphere is red");
        let [r, _, b, _] = at(165, 165);
        assert!(b > r, "the box is blue");
    }

    #[test]
    fn a_lost_device_is_said_and_another_draws_on() {
        let Some(gpu) = gpui::block_on(Gpu::open()) else {
            return;
        };
        let mut slot = Slot::default();
        let mut picture = proof_picture(1.0);
        gpu.draw(&mut slot, [64, 64], &picture).unwrap();
        gpu.device.destroy();
        picture.meshes.push((
            MeshRef::Mesh {
                key: 1,
                triangles: Arc::new(geometry::cone()),
            },
            Instance::new(Mat4::IDENTITY, [1.0; 4]),
        ));
        assert!(gpu.draw(&mut slot, [80, 64], &picture).is_none());
        assert!(gpu.lost());
        let next = gpui::block_on(Gpu::open()).unwrap();
        assert!(next.draw(&mut slot, [80, 64], &picture).is_some());
    }

    #[test]
    fn a_mirrored_mesh_shows_its_outside() {
        let Some(gpu) = gpui::block_on(Gpu::open()) else {
            return;
        };
        let drawn = |scale: Vec3| {
            let mut picture = proof_picture(1.0);
            picture.lines.clear();
            picture.meshes = vec![(
                MeshRef::Primitive(Primitive::Box),
                Instance::new(Mat4::from_scale(scale), [0.2, 0.4, 0.6, 1.0]),
            )];
            let image = gpu.draw(&mut Slot::default(), [64, 64], &picture).unwrap();
            image.as_bytes(0).unwrap().to_vec()
        };
        // a box mirrored is the same box
        assert_eq!(drawn(Vec3::new(-1.0, 1.0, 1.0)), drawn(Vec3::ONE));
    }

    /// `cargo test -p sokkel-gpui-scene --release -- --ignored --nocapture` for the numbers in
    /// `docs/parts/scene.md`.
    #[test]
    #[ignore = "measures, and checks nothing"]
    fn the_time_a_picture_takes() {
        let gpu = gpui::block_on(Gpu::open()).expect("a GPU");
        let mut slot = Slot::default();
        let picture = proof_picture(1.5);
        for size in [[1200, 800], [2400, 1600]] {
            gpu.draw(&mut slot, size, &picture);
            let began = std::time::Instant::now();
            for _ in 0..60 {
                gpu.draw(&mut slot, size, &picture);
            }
            println!("{size:?}: {:.2} ms", began.elapsed().as_secs_f64() * 1000.0 / 60.0);
        }
    }

    #[test]
    fn a_device_without_memory_draws_nothing_and_the_app_goes_on() {
        let Some(gpu) = gpui::block_on(Gpu::open()) else {
            return;
        };
        let mut slot = Slot::default();
        let picture = proof_picture(1.0);
        gpu.draw(&mut slot, [64, 64], &picture).unwrap();
        // as the device tells it when it has no memory for a texture or a buffer
        *gpu.refused.lock().unwrap() = Some(Refused::Memory);
        assert!(gpu.draw(&mut slot, [80, 64], &picture).is_none());
        assert!(slot.starved());
        // the same size is not asked for again, and another size is
        assert!(gpu.draw(&mut slot, [80, 64], &picture).is_none());
        assert!(gpu.draw(&mut slot, [64, 64], &picture).is_some());
        assert!(!slot.starved());
    }

    #[test]
    fn no_memory_is_not_a_fault() {
        let none = wgpu::Error::OutOfMemory {
            source: "no memory".into(),
        };
        assert_eq!(Refused::of(&none), Refused::Memory);
        let fault = wgpu::Error::Validation {
            source: "a fault".into(),
            description: "a buffer is too small".to_owned(),
        };
        assert_eq!(Refused::of(&fault), Refused::Fault("a buffer is too small".to_owned()));
    }
}
