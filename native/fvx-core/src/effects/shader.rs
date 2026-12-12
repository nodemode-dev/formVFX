use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

use parking_lot::Mutex;

use super::{EffectSpec, FxCtx, color, slider, text};
use crate::render::image::Img;
use wgpu::naga;

pub const DEFAULT: &str = "void mainImage(out vec4 fragColor, in vec2 fragCoord) {\n  vec2 uv = fragCoord / iResolution.xy;\n  vec3 c = 0.5 + 0.5 * cos(iTime + uv.xyx + vec3(0.0, 2.0, 4.0));\n  fragColor = vec4(c * color.rgb, 1.0);\n}\n";

const PRELUDE: &str = "#version 450\nlayout(set = 0, binding = 0) uniform FvxUniforms { vec4 fvx_res; vec4 iMouse; vec4 iDate; vec4 params; vec4 color; vec4 fvx_time; };\n#define iResolution (fvx_res.xyz)\n#define iTime (fvx_time.x)\n#define iTimeDelta (fvx_time.y)\n#define iFrame (int(fvx_time.z))\n#define iFrameRate (fvx_time.w)\nlayout(set = 0, binding = 1) uniform texture2D fvx_c0;\nlayout(set = 0, binding = 2) uniform texture2D fvx_c1;\nlayout(set = 0, binding = 3) uniform sampler fvx_s;\n#define iChannel0 sampler2D(fvx_c0, fvx_s)\n#define iChannel1 sampler2D(fvx_c1, fvx_s)\nlayout(set = 0, binding = 4) uniform texture2D fvx_c2;\nlayout(set = 0, binding = 5) uniform texture2D fvx_c3;\n#define iChannel2 sampler2D(fvx_c2, fvx_s)\n#define iChannel3 sampler2D(fvx_c3, fvx_s)\nlayout(location = 0) out vec4 fvx_out;\n";

const MAIN: &str = "\nvoid main() {\n  vec4 c = vec4(0.0);\n  mainImage(c, vec2(gl_FragCoord.x, fvx_res.y - gl_FragCoord.y));\n  fvx_out = c;\n}\n";

const VS: &str = "@vertex fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> { let x = f32((i << 1u) & 2u); let y = f32(i & 2u); return vec4<f32>(x * 2.0 - 1.0, y * 2.0 - 1.0, 0.0, 1.0); }";

pub fn specs() -> Vec<EffectSpec> {
    vec![EffectSpec {
        id: "fx.recipe.shader",
        name: "GLSL Shader",
        category: "Recipe Nodes",
        params: vec![text("code", "Code", DEFAULT), slider("p1", "Parameter 1", 0.5, 0.0, 1.0, 3), slider("p2", "Parameter 2", 0.5, 0.0, 1.0, 3), slider("p3", "Parameter 3", 0.5, 0.0, 1.0, 3), slider("p4", "Parameter 4", 0.5, 0.0, 1.0, 3), color("color", "Colour", [1.0, 1.0, 1.0])],
        render,
        pad: super::no_pad,
    }]
}

struct Ctx {
    device: wgpu::Device,
    queue: wgpu::Queue,
    vs: wgpu::ShaderModule,
    layout: wgpu::BindGroupLayout,
    pipe_layout: wgpu::PipelineLayout,
    sampler: wgpu::Sampler,
}

fn ctx() -> Result<&'static Ctx, String> {
    static C: OnceLock<Result<Ctx, String>> = OnceLock::new();
    C.get_or_init(|| {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor { backends: wgpu::Backends::PRIMARY | wgpu::Backends::GL, ..wgpu::InstanceDescriptor::new_without_display_handle() });
        let adapter = pollster(instance.request_adapter(&wgpu::RequestAdapterOptions { power_preference: wgpu::PowerPreference::HighPerformance, force_fallback_adapter: false, compatible_surface: None, apply_limit_buckets: false })).map_err(|e| format!("no GPU for shader nodes: {e}"))?;
        let (device, queue) = pollster(adapter.request_device(&wgpu::DeviceDescriptor { label: Some("formvfx-shader"), ..wgpu::DeviceDescriptor::default() })).map_err(|e| format!("the GPU refused a device for shader nodes: {e}"))?;
        let vs = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("fvx-shader-vs"), source: wgpu::ShaderSource::Wgsl(VS.into()) });
        let tex = |b: u32| wgpu::BindGroupLayoutEntry { binding: b, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false }, count: None };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("fvx-shader"),
            entries: &[
                wgpu::BindGroupLayoutEntry { binding: 0, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None }, count: None },
                tex(1),
                tex(2),
                wgpu::BindGroupLayoutEntry { binding: 3, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering), count: None },
                tex(4),
                tex(5),
            ],
        });
        let pipe_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("fvx-shader"), bind_group_layouts: &[Some(&layout)], immediate_size: 0 });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor { mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear, address_mode_u: wgpu::AddressMode::ClampToEdge, address_mode_v: wgpu::AddressMode::ClampToEdge, ..Default::default() });
        Ok(Ctx { device, queue, vs, layout, pipe_layout, sampler })
    })
    .as_ref()
    .map_err(|e| e.clone())
}

fn pollster<F: std::future::Future>(f: F) -> F::Output {
    use std::task::{Context, Poll, Wake, Waker};
    struct W(std::thread::Thread);
    impl Wake for W {
        fn wake(self: Arc<Self>) {
            self.0.unpark();
        }
    }
    let mut f = std::pin::pin!(f);
    let waker = Waker::from(Arc::new(W(std::thread::current())));
    let mut cx = Context::from_waker(&waker);
    loop {
        if let Poll::Ready(v) = f.as_mut().poll(&mut cx) {
            return v;
        }
        std::thread::park_timeout(std::time::Duration::from_millis(2));
    }
}

pub struct ShaderParam {
    pub name: String,
    pub default: f64,
    pub min: f64,
    pub max: f64,
}

pub fn params_of(code: &str) -> Vec<ShaderParam> {
    let mut out: Vec<ShaderParam> = vec![];
    for line in code.lines() {
        let Some(rest) = line.trim().strip_prefix("//").map(str::trim).and_then(|r| r.strip_prefix("@param")) else { continue };
        let mut it = rest.split_whitespace();
        let Some(name) = it.next().filter(|n| n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') && !n.starts_with(|c: char| c.is_ascii_digit())) else { continue };
        if out.len() == 4 || out.iter().any(|p| p.name == name) {
            continue;
        }
        let nums: Vec<f64> = it.filter_map(|s| s.parse().ok()).collect();
        let default = nums.first().copied().unwrap_or(0.5);
        let (min, max) = match (nums.get(1), nums.get(2)) {
            (Some(a), Some(b)) => (*a, *b),
            _ => (0.0, if default > 1.0 { default * 2.0 } else { 1.0 }),
        };
        out.push(ShaderParam { name: name.to_string(), default, min, max });
    }
    out
}

fn defines(code: &str) -> String {
    let lanes = ["x", "y", "z", "w"];
    params_of(code).iter().enumerate().map(|(i, p)| format!("#define {} (params.{})\n", p.name, lanes[i])).collect()
}

pub fn source(code: &str) -> String {
    format!("{PRELUDE}{}{code}{MAIN}", defines(code))
}

pub fn check(code: &str) -> Result<(), String> {
    let src = source(code);
    let skip = PRELUDE.lines().count() + defines(code).lines().count();
    let module = naga::front::glsl::Frontend::default().parse(&naga::front::glsl::Options::from(naga::ShaderStage::Fragment), &src).map_err(|errs| {
        errs.errors
            .iter()
            .take(3)
            .map(|e| {
                let line = e.meta.location(&src).line_number as usize;
                format!("line {}: {}", line.saturating_sub(skip).max(1), e.kind)
            })
            .collect::<Vec<_>>()
            .join("; ")
    })?;
    naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all()).validate(&module).map_err(|e| format!("the shader does not validate: {}", e.as_inner()))?;
    Ok(())
}

struct Pipe {
    pipe: wgpu::RenderPipeline,
}

type PipeCache = Mutex<HashMap<String, Result<Arc<Pipe>, String>>>;

fn pipe(code: &str) -> Result<Arc<Pipe>, String> {
    static P: OnceLock<PipeCache> = OnceLock::new();
    let cache = P.get_or_init(Default::default);
    if let Some(r) = cache.lock().get(code) {
        return r.clone();
    }
    let r = (|| {
        check(code)?;
        let c = ctx()?;
        let scope = c.device.push_error_scope(wgpu::ErrorFilter::Validation);
        let fs = c.device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("fvx-shader-fs"), source: wgpu::ShaderSource::Glsl { shader: source(code).into(), stage: naga::ShaderStage::Fragment, defines: &[] } });
        let pipe = c.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("fvx-shader"),
            layout: Some(&c.pipe_layout),
            vertex: wgpu::VertexState { module: &c.vs, entry_point: Some("vs"), buffers: &[], compilation_options: Default::default() },
            fragment: Some(wgpu::FragmentState { module: &fs, entry_point: Some("main"), targets: &[Some(wgpu::ColorTargetState { format: wgpu::TextureFormat::Rgba8Unorm, blend: None, write_mask: wgpu::ColorWrites::ALL })], compilation_options: Default::default() }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        if let Some(e) = pollster(scope.pop()) {
            return Err(format!("the GPU refused the shader: {e}"));
        }
        Ok(Arc::new(Pipe { pipe }))
    })();
    cache.lock().insert(code.to_string(), r.clone());
    r
}

fn upload(c: &Ctx, img: Option<&Img>, w: usize, h: usize) -> wgpu::Texture {
    let (tw, th) = img.map(|i| (i.w.max(1), i.h.max(1))).unwrap_or((1, 1));
    let tex = c.device.create_texture(&wgpu::TextureDescriptor { label: None, size: wgpu::Extent3d { width: tw as u32, height: th as u32, depth_or_array_layers: 1 }, mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2, format: wgpu::TextureFormat::Rgba8Unorm, usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST, view_formats: &[] });
    let mut bytes = vec![0u8; tw * th * 4];
    if let Some(i) = img {
        for y in 0..th {
            let sy = th - 1 - y;
            for x in 0..tw {
                let p = &i.px[(sy * i.w + x) * 4..(sy * i.w + x) * 4 + 4];
                let a = p[3].clamp(0.0, 1.0);
                let un = |v: f32| if a > 1e-6 { (v / a).clamp(0.0, 1.0) } else { 0.0 };
                let o = (y * tw + x) * 4;
                bytes[o] = (un(p[0]) * 255.0 + 0.5) as u8;
                bytes[o + 1] = (un(p[1]) * 255.0 + 0.5) as u8;
                bytes[o + 2] = (un(p[2]) * 255.0 + 0.5) as u8;
                bytes[o + 3] = (a * 255.0 + 0.5) as u8;
            }
        }
    }
    let _ = (w, h);
    c.queue.write_texture(wgpu::TexelCopyTextureInfo { texture: &tex, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All }, &bytes, wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(tw as u32 * 4), rows_per_image: Some(th as u32) }, wgpu::Extent3d { width: tw as u32, height: th as u32, depth_or_array_layers: 1 });
    tex
}

pub fn run(code: &str, uniforms: [f32; 24], input: &Img, more: [Option<&Img>; 3]) -> Result<Img, String> {
    let p = pipe(code)?;
    let c = ctx()?;
    let (w, h) = (input.w.max(1), input.h.max(1));
    let t0 = upload(c, Some(input), w, h);
    let t1 = upload(c, more[0], w, h);
    let t2 = upload(c, more[1], w, h);
    let t3 = upload(c, more[2], w, h);
    let target = c.device.create_texture(&wgpu::TextureDescriptor { label: None, size: wgpu::Extent3d { width: w as u32, height: h as u32, depth_or_array_layers: 1 }, mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2, format: wgpu::TextureFormat::Rgba8Unorm, usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC, view_formats: &[] });
    let ubuf = c.device.create_buffer(&wgpu::BufferDescriptor { label: None, size: 96, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
    let ub: Vec<u8> = uniforms.iter().flat_map(|f| f.to_le_bytes()).collect();
    c.queue.write_buffer(&ubuf, 0, &ub);
    let v0 = t0.create_view(&Default::default());
    let v1 = t1.create_view(&Default::default());
    let v2 = t2.create_view(&Default::default());
    let v3 = t3.create_view(&Default::default());
    let bind = c.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &c.layout,
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: ubuf.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&v0) },
            wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&v1) },
            wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::Sampler(&c.sampler) },
            wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(&v2) },
            wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::TextureView(&v3) },
        ],
    });
    let row = (w * 4).div_ceil(256) * 256;
    let out = c.device.create_buffer(&wgpu::BufferDescriptor { label: None, size: (row * h) as u64, usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ, mapped_at_creation: false });
    let tv = target.create_view(&Default::default());
    let mut enc = c.device.create_command_encoder(&Default::default());
    {
        let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: None,
            color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &tv, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store } })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(&p.pipe);
        pass.set_bind_group(0, &bind, &[]);
        pass.draw(0..3, 0..1);
    }
    enc.copy_texture_to_buffer(wgpu::TexelCopyTextureInfo { texture: &target, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All }, wgpu::TexelCopyBufferInfo { buffer: &out, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row as u32), rows_per_image: Some(h as u32) } }, wgpu::Extent3d { width: w as u32, height: h as u32, depth_or_array_layers: 1 });
    c.queue.submit([enc.finish()]);
    let slice = out.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |r| {
        let _ = tx.send(r);
    });
    let _ = c.device.poll(wgpu::PollType::wait_indefinitely());
    rx.recv().map_err(|e| e.to_string())?.map_err(|e| e.to_string())?;
    let data = slice.get_mapped_range().map_err(|e| format!("reading the shader's result: {e:?}"))?;
    let mut img = Img::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let s = &data[y * row + x * 4..y * row + x * 4 + 4];
            let a = s[3] as f32 / 255.0;
            let o = (y * w + x) * 4;
            img.px[o] = s[0] as f32 / 255.0 * a;
            img.px[o + 1] = s[1] as f32 / 255.0 * a;
            img.px[o + 2] = s[2] as f32 / 255.0 * a;
            img.px[o + 3] = a;
        }
    }
    drop(data);
    out.unmap();
    Ok(img)
}

fn last_error() -> &'static Mutex<Option<String>> {
    static E: OnceLock<Mutex<Option<String>>> = OnceLock::new();
    E.get_or_init(Default::default)
}

pub fn error() -> Option<String> {
    last_error().lock().clone()
}

fn render(c: &FxCtx, img: &mut Img) {
    let code = c.s("code");
    let col = c.c_raw("color");
    let t = c.t as f32;
    let fps = c.fps.max(1.0) as f32;
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
    let day = (now % 86400.0) as f32;
    let u: [f32; 24] = [img.w as f32, img.h as f32, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 2026.0, 0.0, 1.0, day, c.f("p1") as f32, c.f("p2") as f32, c.f("p3") as f32, c.f("p4") as f32, col[0], col[1], col[2], col[3], t, 1.0 / fps, (t * fps).floor(), fps];
    let more = super::recipe::inputs();
    match run(&code, u, img, [more[0].as_ref(), more[1].as_ref(), more[2].as_ref()]) {
        Ok(out) => {
            *img = out;
            *last_error().lock() = None;
        }
        Err(e) => *last_error().lock() = Some(e),
    }
}
