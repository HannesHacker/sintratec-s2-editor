//! GPU drawing for the 3D views (wgpu through egui's paint callback): shaded part meshes with a
//! depth buffer, uploaded once per shape, and cached line lists for the layer stack. Falls back
//! to the software view in view3d.rs when wgpu is not available.

use crate::geom::{Mesh, M3, V3};
use crate::view3d::View;
use eframe::egui::{Color32, Rect};
use eframe::egui_wgpu::{self, wgpu, CallbackResources, CallbackTrait, ScreenDescriptor};
use std::collections::HashMap;
use std::sync::{Arc, Weak};
use wgpu::util::DeviceExt;

pub const DEPTH_BITS: u8 = 24;
const NEAR: f32 = 1.0;
const FAR: f32 = 50_000.0;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct MeshVert {
    pos: [f32; 3],
    nrm: [f32; 3],
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Instance {
    cols: [[f32; 4]; 4],
    color: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct LineVert {
    pub pos: [f32; 3],
    pub color: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Uniforms {
    vp: [[f32; 4]; 4],
    /// xyz light direction, w = 1 when the target is an sRGB framebuffer
    light: [f32; 4],
}

/// Colour in gamma space, straight alpha (the shader premultiplies like egui).
pub fn rgba(c: Color32) -> [f32; 4] {
    let a = c.a() as f32 / 255.0;
    [c.r() as f32 / 255.0, c.g() as f32 / 255.0, c.b() as f32 / 255.0, a]
}

pub fn line_vert(p: V3, c: Color32) -> LineVert {
    LineVert { pos: [p.x as f32, p.y as f32, p.z as f32], color: rgba(c) }
}

enum Geom {
    /// A shape uploaded once and kept while the Arc lives.
    Mesh(Arc<Mesh>),
    /// A few triangles rebuilt every frame (keep-out zone, highlighted face).
    Tris(Vec<[V3; 3]>),
}

struct Item {
    geom: Geom,
    inst: Instance,
    blend: bool,
}

/// One frame of the 3D view, handed to the GPU in `paint`.
#[derive(Default)]
pub struct Scene {
    items: Vec<Item>,
    lines: Option<(u64, Arc<Vec<LineVert>>)>,
}

fn instance(m: &M3, pos: V3, c: Color32) -> Instance {
    let r = &m.0;
    let col = |j: usize| [r[0][j] as f32, r[1][j] as f32, r[2][j] as f32, 0.0];
    Instance { cols: [col(0), col(1), col(2), [pos.x as f32, pos.y as f32, pos.z as f32, 1.0]], color: rgba(c) }
}

impl Scene {
    pub fn mesh(&mut self, mesh: &Arc<Mesh>, m: &M3, pos: V3, color: Color32) {
        self.items.push(Item { geom: Geom::Mesh(mesh.clone()), inst: instance(m, pos, color), blend: color.a() < 255 });
    }
    /// Triangles in local coordinates of `m`/`pos`; drawn after the meshes, so a highlighted
    /// face on top of its part wins the depth test.
    pub fn tris(&mut self, tris: Vec<[V3; 3]>, m: &M3, pos: V3, color: Color32) {
        if !tris.is_empty() {
            self.items.push(Item { geom: Geom::Tris(tris), inst: instance(m, pos, color), blend: color.a() < 255 });
        }
    }
    /// A world-space line list, uploaded again only when `key` changes.
    pub fn lines(&mut self, key: u64, verts: Arc<Vec<LineVert>>) {
        self.lines = Some((key, verts));
    }
    pub fn into_shape(self, view: &View, rect: Rect) -> eframe::egui::Shape {
        let u = Uniforms { vp: view_proj(view, rect), light: [0.0; 4] };
        eframe::egui::Shape::Callback(egui_wgpu::Callback::new_paint_callback(rect, Frame { scene: self, uniforms: u }))
    }
}

/// Clip-space matrix that matches `View::project` inside `rect` (column-major for WGSL).
fn view_proj(v: &View, rect: Rect) -> [[f32; 4]; 4] {
    let sx = v.f / (rect.width() as f64 / 2.0);
    let sy = v.f / (rect.height() as f64 / 2.0);
    let (n, f) = (NEAR as f64, FAR as f64);
    let a = f / (f - n);
    let b = -n * f / (f - n);
    let rows = [
        [v.right.x * sx, v.right.y * sx, v.right.z * sx, -v.right.dot(v.eye) * sx],
        [v.up.x * sy, v.up.y * sy, v.up.z * sy, -v.up.dot(v.eye) * sy],
        [v.fwd.x * a, v.fwd.y * a, v.fwd.z * a, -v.fwd.dot(v.eye) * a + b],
        [v.fwd.x, v.fwd.y, v.fwd.z, -v.fwd.dot(v.eye)],
    ];
    let mut cols = [[0.0f32; 4]; 4];
    for (i, row) in rows.iter().enumerate() {
        for (j, x) in row.iter().enumerate() {
            cols[j][i] = *x as f32;
        }
    }
    cols
}

struct Resources {
    opaque: wgpu::RenderPipeline,
    blend: wgpu::RenderPipeline,
    lines: wgpu::RenderPipeline,
    uniform: wgpu::Buffer,
    bind: wgpu::BindGroup,
    srgb: bool,
    meshes: HashMap<usize, (Weak<Mesh>, wgpu::Buffer, u32)>,
    instances: Option<wgpu::Buffer>,
    /// per item: vertex buffer (for Tris) or None (Mesh) — rebuilt in prepare
    frame_tris: Vec<Option<(wgpu::Buffer, u32)>>,
    line_buf: Option<(u64, wgpu::Buffer, u32)>,
}

const SHADER: &str = r#"
struct U { vp: mat4x4<f32>, light: vec4<f32> };
@group(0) @binding(0) var<uniform> u: U;

struct MeshIn {
    @location(0) pos: vec3<f32>,
    @location(1) nrm: vec3<f32>,
    @location(2) m0: vec4<f32>,
    @location(3) m1: vec4<f32>,
    @location(4) m2: vec4<f32>,
    @location(5) m3: vec4<f32>,
    @location(6) color: vec4<f32>,
};
struct Out { @builtin(position) clip: vec4<f32>, @location(0) color: vec4<f32> };

fn to_target(c: vec4<f32>) -> vec4<f32> {
    // colours are gamma-space like egui's; convert when the framebuffer is sRGB
    var rgb = c.rgb;
    if (u.light.w > 0.5) { rgb = pow(rgb, vec3<f32>(2.2)); }
    return vec4<f32>(rgb * c.a, c.a);
}

@vertex fn vs_mesh(i: MeshIn) -> Out {
    let world = i.m0 * i.pos.x + i.m1 * i.pos.y + i.m2 * i.pos.z + i.m3;
    let n = normalize(i.m0.xyz * i.nrm.x + i.m1.xyz * i.nrm.y + i.m2.xyz * i.nrm.z);
    let k = 0.35 + 0.65 * abs(dot(n, normalize(vec3<f32>(-0.35, -0.5, 0.8))));
    var o: Out;
    o.clip = u.vp * vec4<f32>(world.xyz, 1.0);
    o.color = vec4<f32>(i.color.rgb * k, i.color.a);
    return o;
}

struct LineIn { @location(0) pos: vec3<f32>, @location(1) color: vec4<f32> };
@vertex fn vs_line(i: LineIn) -> Out {
    var o: Out;
    o.clip = u.vp * vec4<f32>(i.pos, 1.0);
    o.color = i.color;
    return o;
}

@fragment fn fs(i: Out) -> @location(0) vec4<f32> {
    return to_target(i.color);
}
"#;

/// Sets up the pipelines once; false when wgpu is not running (the software view is used then).
pub fn init(rs: &egui_wgpu::RenderState, msaa: u32) -> bool {
    let device = &rs.device;
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("s2-3d"), source: wgpu::ShaderSource::Wgsl(SHADER.into()) });
    let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("s2-3d-u"),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
            count: None,
        }],
    });
    let uniform = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("s2-3d-u"),
        size: std::mem::size_of::<Uniforms>() as u64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("s2-3d-u"),
        layout: &bgl,
        entries: &[wgpu::BindGroupEntry { binding: 0, resource: uniform.as_entire_binding() }],
    });
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("s2-3d"), bind_group_layouts: &[Some(&bgl)], immediate_size: 0 });
    let depth = egui_wgpu::depth_format_from_bits(DEPTH_BITS, 0);
    let premul = wgpu::BlendState {
        color: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::One, dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha, operation: wgpu::BlendOperation::Add },
        alpha: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::OneMinusDstAlpha, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add },
    };
    let mesh_layout = [
        Some(wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<MeshVert>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3],
        }),
        Some(wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Instance>() as u64,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &wgpu::vertex_attr_array![2 => Float32x4, 3 => Float32x4, 4 => Float32x4, 5 => Float32x4, 6 => Float32x4],
        }),
    ];
    let line_layout = [Some(wgpu::VertexBufferLayout {
        array_stride: std::mem::size_of::<LineVert>() as u64,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x4],
    })];
    let make = |label: &str, vs: &str, buffers: &[Option<wgpu::VertexBufferLayout>], topology: wgpu::PrimitiveTopology, write_depth: bool| {
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(label),
            layout: Some(&layout),
            vertex: wgpu::VertexState { module: &module, entry_point: Some(vs), buffers, compilation_options: Default::default() },
            primitive: wgpu::PrimitiveState { topology, cull_mode: None, ..Default::default() },
            depth_stencil: depth.map(|format| wgpu::DepthStencilState {
                format,
                depth_write_enabled: Some(write_depth),
                depth_compare: Some(wgpu::CompareFunction::LessEqual),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: wgpu::MultisampleState { count: msaa.max(1), mask: !0, alpha_to_coverage_enabled: false },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs"),
                targets: &[Some(wgpu::ColorTargetState { format: rs.target_format, blend: Some(premul), write_mask: wgpu::ColorWrites::ALL })],
                compilation_options: Default::default(),
            }),
            multiview_mask: None,
            cache: None,
        })
    };
    let opaque = make("s2-3d-opaque", "vs_mesh", &mesh_layout, wgpu::PrimitiveTopology::TriangleList, true);
    let blend = make("s2-3d-blend", "vs_mesh", &mesh_layout, wgpu::PrimitiveTopology::TriangleList, false);
    let lines = make("s2-3d-lines", "vs_line", &line_layout, wgpu::PrimitiveTopology::LineList, true);
    let res = Resources {
        opaque,
        blend,
        lines,
        uniform,
        bind,
        srgb: rs.target_format.is_srgb(),
        meshes: HashMap::new(),
        instances: None,
        frame_tris: Vec::new(),
        line_buf: None,
    };
    rs.renderer.write().callback_resources.insert(res);
    true
}

fn mesh_verts<'a>(tris: impl Iterator<Item = &'a [V3; 3]>) -> Vec<MeshVert> {
    let mut v = Vec::new();
    for t in tris {
        let n = crate::geom::tri_normal(t).norm();
        let nrm = [n.x as f32, n.y as f32, n.z as f32];
        for p in t {
            v.push(MeshVert { pos: [p.x as f32, p.y as f32, p.z as f32], nrm });
        }
    }
    v
}

struct Frame {
    scene: Scene,
    uniforms: Uniforms,
}

impl CallbackTrait for Frame {
    fn prepare(&self, device: &wgpu::Device, queue: &wgpu::Queue, _sd: &ScreenDescriptor, _enc: &mut wgpu::CommandEncoder, res: &mut CallbackResources) -> Vec<wgpu::CommandBuffer> {
        let Some(r) = res.get_mut::<Resources>() else { return Vec::new() };
        let mut u = self.uniforms;
        u.light[3] = if r.srgb { 1.0 } else { 0.0 };
        queue.write_buffer(&r.uniform, 0, bytemuck::bytes_of(&u));
        // Shapes: upload new ones, forget those whose part is gone.
        r.meshes.retain(|_, (w, _, _)| w.strong_count() > 0);
        for it in &self.scene.items {
            if let Geom::Mesh(m) = &it.geom {
                let key = Arc::as_ptr(m) as usize;
                r.meshes.entry(key).or_insert_with(|| {
                    let verts = mesh_verts(m.tris.iter());
                    let buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: Some("s2-3d-mesh"),
                        contents: bytemuck::cast_slice(if verts.is_empty() { &[MeshVert { pos: [0.0; 3], nrm: [0.0; 3] }] } else { &verts[..] }),
                        usage: wgpu::BufferUsages::VERTEX,
                    });
                    (Arc::downgrade(m), buf, verts.len() as u32)
                });
            }
        }
        r.frame_tris = self
            .scene
            .items
            .iter()
            .map(|it| match &it.geom {
                Geom::Tris(t) => {
                    let verts = mesh_verts(t.iter());
                    let buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("s2-3d-tris"), contents: bytemuck::cast_slice(&verts), usage: wgpu::BufferUsages::VERTEX });
                    Some((buf, verts.len() as u32))
                }
                Geom::Mesh(_) => None,
            })
            .collect();
        let insts: Vec<Instance> = self.scene.items.iter().map(|i| i.inst).collect();
        if !insts.is_empty() {
            let need = (insts.len() * std::mem::size_of::<Instance>()) as u64;
            if r.instances.as_ref().is_none_or(|b| b.size() < need) {
                r.instances = Some(device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("s2-3d-inst"),
                    size: need.next_power_of_two(),
                    usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                }));
            }
            queue.write_buffer(r.instances.as_ref().unwrap(), 0, bytemuck::cast_slice(&insts));
        }
        match &self.scene.lines {
            Some((key, verts)) if !verts.is_empty() => {
                if r.line_buf.as_ref().is_none_or(|b| b.0 != *key) {
                    let buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("s2-3d-lines"), contents: bytemuck::cast_slice(&verts[..]), usage: wgpu::BufferUsages::VERTEX });
                    r.line_buf = Some((*key, buf, verts.len() as u32));
                }
            }
            _ => r.line_buf = None,
        }
        Vec::new()
    }

    fn paint(&self, _info: eframe::egui::PaintCallbackInfo, pass: &mut wgpu::RenderPass<'static>, res: &CallbackResources) {
        let Some(r) = res.get::<Resources>() else { return };
        pass.set_bind_group(0, &r.bind, &[]);
        if let (Some(_), Some((_, buf, n))) = (&self.scene.lines, &r.line_buf) {
            pass.set_pipeline(&r.lines);
            pass.set_vertex_buffer(0, buf.slice(..));
            pass.draw(0..*n, 0..1);
        }
        let Some(inst) = &r.instances else { return };
        for blend in [false, true] {
            pass.set_pipeline(if blend { &r.blend } else { &r.opaque });
            for (k, it) in self.scene.items.iter().enumerate() {
                if it.blend != blend {
                    continue;
                }
                let (buf, n) = match &it.geom {
                    Geom::Mesh(m) => match r.meshes.get(&(Arc::as_ptr(m) as usize)) {
                        Some((_, b, n)) => (b, *n),
                        None => continue,
                    },
                    Geom::Tris(_) => match r.frame_tris.get(k).and_then(|x| x.as_ref()) {
                        Some((b, n)) => (b, *n),
                        None => continue,
                    },
                };
                if n == 0 {
                    continue;
                }
                pass.set_vertex_buffer(0, buf.slice(..));
                pass.set_vertex_buffer(1, inst.slice(..));
                pass.draw(0..n, k as u32..k as u32 + 1);
            }
        }
    }
}
