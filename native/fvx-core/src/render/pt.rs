use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use fsh_core::{Rgb, Transform, Vec2, Vec3};
use fsh_scene::fsh_materials::{ColourSpace, TextureImage, TextureSet};
use fsh_scene::{Command, Document, Editor, Material, MeshAdd, SurfaceParams, Trs};
use serde_json::{Value as Json, json};

use super::image::Img;
use super::light::{AMBIENT, ENVIRONMENT, Light, PARALLEL, SPOT, Surface};
use super::mesh::{MatEval, Tri};
use crate::eval::Camera;

const K: f64 = 0.01;
const PI: f64 = std::f64::consts::PI;

pub enum Obj {
    Mesh { name: String, tris: Vec<Tri>, mats: Vec<MatEval>, opacity: f32, surf: Surface },
    Card { name: String, corners: [[f64; 3]; 4], img: Arc<Img>, lit: bool, opacity: f32, surf: Surface },
}

fn apply_surface(p: &mut SurfaceParams, s: &Surface) {
    if s.reflection > 0.0 {
        p.base_metalness = p.base_metalness.max(s.reflection);
        p.specular_roughness = p.specular_roughness.min((1.0 - s.sharpness).clamp(0.02, 1.0));
    }
    if s.transparency > 0.0 {
        p.transmission_weight = s.transparency;
        p.specular_ior = s.ior.max(1.0);
        if s.ior <= 1.001 {
            p.geometry_thin_walled = true;
        }
    }
}

pub struct Job<'a> {
    pub objects: Vec<Obj>,
    pub lights: &'a [Light],
    pub cam: &'a Camera,
    pub w: usize,
    pub h: usize,
    pub comp_w: f64,
    pub samples: u32,
    pub bounces: u32,
    pub denoise: bool,
}

fn conv(p: [f64; 3]) -> Vec3 {
    Vec3::new((p[0] * K) as f32, (-p[1] * K) as f32, (-p[2] * K) as f32)
}

fn conv_dir(d: [f64; 3]) -> Vec3 {
    Vec3::new(d[0] as f32, -d[1] as f32, -d[2] as f32)
}

fn lin(c: f32) -> f32 {
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

fn rgb(c: [f32; 3]) -> Rgb {
    Rgb::from_linear_srgb([lin(c[0]), lin(c[1]), lin(c[2])])
}

fn texels(img: &Img) -> Vec<u8> {
    let mut out = Vec::with_capacity(img.w * img.h * 4);
    for p in img.px.chunks(4) {
        let a = p[3].clamp(0.0, 1.0);
        let un = |v: f32| if a > 1e-6 { (v / a).clamp(0.0, 1.0) } else { 0.0 };
        out.extend([un(p[0]), un(p[1]), un(p[2]), a].map(|v| (v * 255.0 + 0.5) as u8));
    }
    out
}

struct Build {
    ed: Editor,
    textures: HashMap<String, Arc<Img>>,
}

impl Build {
    fn run(&mut self, name: &str, args: Json) -> Result<Vec<u64>, String> {
        self.ed.dispatch(name, args).map(|o| o.created).map_err(|e| format!("{name}: {e}"))
    }

    fn texture(&mut self, img: &Arc<Img>) -> String {
        let key = format!("fvx-texture-{:x}.png", Arc::as_ptr(img) as usize);
        self.textures.entry(key.clone()).or_insert_with(|| img.clone());
        key
    }

    fn material(&mut self, name: &str, params: SurfaceParams, base_tex: Option<&Arc<Img>>, emit_tex: Option<&Arc<Img>>, alpha_tex: Option<&Arc<Img>>) -> Result<u64, String> {
        let m = Material::new(name, "generic", params);
        let key = *self.run("material.create", json!({"material": serde_json::to_value(&m).map_err(|e| e.to_string())?}))?.first().ok_or("material.create made nothing")?;
        for (input, img, cs, channel) in [("base_color", base_tex, "srgb", "rgb"), ("emission_color", emit_tex, "srgb", "rgb"), ("geometry_opacity", alpha_tex, "data", "a")] {
            if let Some(img) = img {
                let path = self.texture(img);
                self.run("material.set_slot", json!({"material": key, "input": input, "path": path, "colour_space": cs, "slot": {"channel": channel}}))?;
            }
        }
        Ok(key)
    }

    fn part(&mut self, name: &str, pos: Vec<Vec3>, nrm: Vec<Vec3>, uv: Vec<Vec2>, material: u64) -> Result<(), String> {
        let n = pos.len() as u32;
        let mut mesh = fsh_scene::Mesh::new(name, pos, (0..n).collect()).map_err(|e| e.to_string())?;
        mesh.normals = nrm;
        mesh.uvs = vec![uv];
        let key = *self.ed.execute(Command::MeshAdd(MeshAdd { key: None, mesh: Arc::new(mesh) })).map_err(|e| e.to_string())?.created.first().ok_or("mesh.add made nothing")?;
        self.run("scene.add_part", json!({"name": name, "mesh": key, "material": material}))?;
        Ok(())
    }
}

fn light_trs(pos: Vec3, dir: Vec3) -> Result<Json, String> {
    let up = if dir.y.abs() > 0.95 { Vec3::new(0.0, 0.0, 1.0) } else { Vec3::new(0.0, 1.0, 0.0) };
    let t = Transform::look_at(pos, pos + dir, up).map_err(|e| e.to_string())?;
    serde_json::to_value(Trs::from_matrix(&t.m).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
}

fn lum(c: [f32; 3]) -> f32 {
    0.2126 * lin(c[0].max(0.0)) + 0.7152 * lin(c[1].max(0.0)) + 0.0722 * lin(c[2].max(0.0))
}

pub fn render(job: Job) -> Result<Img, String> {
    let mut b = Build { ed: Editor::new(Document::new()), textures: HashMap::new() };
    let focus = {
        let inv = job.cam.view.inverse().unwrap_or(job.cam.view);
        inv.apply([0.0, 0.0, job.cam.zoom])
    };
    let mut ambient = [0.0f32; 3];
    let mut direct = 0;
    for l in job.lights {
        match l.kind {
            AMBIENT => {
                for (a, c) in ambient.iter_mut().zip(l.color) {
                    *a += lin(c);
                }
            }
            ENVIRONMENT => {}
            PARALLEL => {
                let e = 100.0 * PI * lum(l.color) as f64;
                b.run("scene.add_light", json!({"name": format!("Light {}", l.id), "transform": light_trs(Vec3::new(0.0, 0.0, 0.0), conv_dir(l.dir))?, "light": {"shape": {"kind": "sun", "angular_diameter": 0.53f64.to_radians()}, "power": e, "unit": "lux", "colour": {"mode": "rgb", "rgb": [lin(l.color[0]), lin(l.color[1]), lin(l.color[2])]}, "shadows": l.shadows}}))?;
                direct += 1;
            }
            kind => {
                let d = ((l.pos[0] - focus[0]).powi(2) + (l.pos[1] - focus[1]).powi(2) + (l.pos[2] - focus[2]).powi(2)).sqrt() * K;
                let cd = 100.0 * PI * lum(l.color) as f64 * d.max(0.1).powi(2);
                let radius = (l.diffusion * K).clamp(0.02, 10.0);
                let shape = if kind == SPOT {
                    let outer = (l.cos_outer.clamp(-1.0, 1.0).acos() * 2.0).clamp(0.001, PI - 0.002);
                    let blend = (1.0 - l.cos_inner.clamp(-1.0, 1.0).acos() * 2.0 / outer).clamp(0.0, 1.0);
                    json!({"kind": "spot", "radius": radius, "cone_angle": outer, "blend": blend})
                } else {
                    json!({"kind": "point", "radius": radius})
                };
                let dir = if kind == SPOT { conv_dir(l.dir) } else { Vec3::new(0.0, 0.0, -1.0) };
                b.run("scene.add_light", json!({"name": format!("Light {}", l.id), "transform": light_trs(conv(l.pos), dir)?, "light": {"shape": shape, "power": cd, "unit": "candela", "colour": {"mode": "rgb", "rgb": [lin(l.color[0]), lin(l.color[1]), lin(l.color[2])]}, "shadows": l.shadows}}))?;
                direct += 1;
            }
        }
    }
    if direct == 0 && ambient == [0.0; 3] {
        ambient = [0.3; 3];
        let inv = job.cam.view.inverse().unwrap_or(job.cam.view);
        let to_key = inv.apply_dir([0.0, -0.4, -1.0]);
        let e = 100.0 * PI * 0.85;
        b.run("scene.add_light", json!({"name": "Key", "transform": light_trs(Vec3::new(0.0, 0.0, 0.0), conv_dir([-to_key[0], -to_key[1], -to_key[2]]))?, "light": {"shape": {"kind": "sun", "angular_diameter": 2.0f64.to_radians()}, "power": e, "unit": "lux", "colour": {"mode": "rgb", "rgb": [1.0, 1.0, 1.0]}, "shadows": true}}))?;
    }
    b.run("environment.set", json!({"values": {"source": {"kind": "uniform", "colour": ambient}, "background": "transparent", "brightness": 1.0}}))?;
    b.run("render.set_settings", json!({"values": {"width": job.w, "height": job.h, "samples": job.samples, "max_bounces": job.bounces, "seed": 1, "denoise": job.denoise}}))?;
    b.run("image.set_style", json!({"values": {"tone_map": "srgb", "exposure": 0.0}}))?;
    let inv = job.cam.view.inverse().ok_or("the camera has no inverse")?;
    let fwd = inv.apply_dir([0.0, 0.0, 1.0]);
    let down = inv.apply_dir([0.0, 1.0, 0.0]);
    let eye = conv(job.cam.eye);
    let target = conv([job.cam.eye[0] + fwd[0] * 1000.0, job.cam.eye[1] + fwd[1] * 1000.0, job.cam.eye[2] + fwd[2] * 1000.0]);
    let up = conv_dir([-down[0], -down[1], -down[2]]);
    let focal = (job.cam.zoom / job.comp_w.max(1.0) * 36.0) as f32;
    b.run("camera.set", json!({"index": 0, "values": {"position": [eye.x, eye.y, eye.z], "target": [target.x, target.y, target.z], "up": [up.x, up.y, up.z], "focal_length_mm": focal, "sensor_width_mm": 36.0}}))?;
    for (oi, o) in job.objects.iter().enumerate() {
        match o {
            Obj::Mesh { name, tris, mats, opacity, surf } => {
                let mut by: HashMap<u16, Vec<&Tri>> = HashMap::new();
                for t in tris {
                    by.entry(t.mat).or_default().push(t);
                }
                for (mi, list) in by {
                    let m = mats.get(mi as usize).or(mats.first());
                    let mut params = match m {
                        Some(m) => SurfaceParams {
                            base_color: rgb([m.base[0], m.base[1], m.base[2]]),
                            base_metalness: m.metallic,
                            specular_roughness: m.roughness.clamp(0.02, 1.0),
                            emission_color: rgb(m.emissive),
                            emission_luminance: if m.emissive.iter().any(|v| *v > 0.0) { 100.0 } else { 0.0 },
                            geometry_opacity: (m.base[3] * opacity).clamp(0.0, 1.0),
                            ..SurfaceParams::default()
                        },
                        None => SurfaceParams::default(),
                    };
                    apply_surface(&mut params, m.and_then(|m| m.surf.as_ref()).unwrap_or(surf));
                    let tex = m.and_then(|m| m.texture.clone());
                    let glow = m.is_some_and(|m| m.glow);
                    let mat = if glow {
                        let p = SurfaceParams { base_color: Rgb::BLACK, specular_weight: 0.0, emission_color: Rgb::WHITE, emission_luminance: 100.0, ..params };
                        b.material(&format!("{name} {mi}"), p, None, tex.as_ref(), None)?
                    } else {
                        b.material(&format!("{name} {mi}"), params, tex.as_ref(), None, None)?
                    };
                    let mut pos = Vec::with_capacity(list.len() * 3);
                    let mut nrm = Vec::with_capacity(list.len() * 3);
                    let mut uv = Vec::with_capacity(list.len() * 3);
                    let scale = m.map(|m| m.uv_scale).unwrap_or([1.0; 2]);
                    for t in list {
                        for k in [0, 2, 1] {
                            pos.push(conv(t.v[k]));
                            let n = t.n[k];
                            nrm.push(conv_dir([n[0] as f64, n[1] as f64, n[2] as f64]));
                            uv.push(Vec2::new(t.uv[k][0] * scale[0], 1.0 - t.uv[k][1] * scale[1]));
                        }
                    }
                    b.part(&format!("{name} {oi}.{mi}"), pos, nrm, uv, mat)?;
                }
            }
            Obj::Card { name, corners, img, lit, opacity, surf } => {
                let mut params = if *lit {
                    SurfaceParams { base_color: Rgb::WHITE, specular_weight: 0.2, geometry_opacity: opacity.clamp(0.0, 1.0), geometry_thin_walled: true, ..SurfaceParams::default() }
                } else {
                    SurfaceParams { base_color: Rgb::BLACK, specular_weight: 0.0, emission_color: Rgb::WHITE, emission_luminance: 100.0, geometry_opacity: opacity.clamp(0.0, 1.0), geometry_thin_walled: true, ..SurfaceParams::default() }
                };
                apply_surface(&mut params, surf);
                let mat = if *lit { b.material(name, params, Some(img), None, Some(img))? } else { b.material(name, params, None, Some(img), Some(img))? };
                let c = corners.map(conv);
                let e1 = c[1] - c[0];
                let e2 = c[3] - c[0];
                let n = e1.cross(e2).normalize();
                let uvs = [Vec2::new(0.0, 1.0), Vec2::new(1.0, 1.0), Vec2::new(1.0, 0.0), Vec2::new(0.0, 0.0)];
                let order = [0usize, 2, 1, 0, 3, 2];
                b.part(name, order.iter().map(|i| c[*i]).collect(), vec![-n; 6], order.iter().map(|i| uvs[*i]).collect(), mat)?;
            }
        }
    }
    let doc = b.ed.into_document();
    let snap = fsh_scene::flatten(&doc);
    let mut images = Vec::with_capacity(snap.textures.len());
    for t in &snap.textures {
        let img = b.textures.get(&t.path).and_then(|i| TextureImage::from_rgba8(i.w as u32, i.h as u32, texels(i), if t.colour_space == ColourSpace::Data { ColourSpace::Data } else { ColourSpace::Srgb }, t.mipmaps));
        images.push(img.map(Arc::new));
    }
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1);
    let mut r = fsh_render_cpu::Renderer::with_threads(snap, threads).map_err(|e| e.to_string())?;
    r.set_textures(Some(TextureSet { images }));
    let never = AtomicBool::new(false);
    while r.stats().samples < job.samples {
        let n = (job.samples - r.stats().samples).min(8);
        r.render_pass(n, &never);
    }
    let dn = job.denoise.then_some(fsh_render_cpu::DenoiseOptions { quality: fsh_render_cpu::DEFAULT_QUALITY, strength: 1.0 });
    let out = r.develop(dn);
    let (w, h) = (out.width as usize, out.height as usize);
    let mut img = Img::new(w, h);
    for (i, p) in out.rgba8.chunks(4).enumerate() {
        let a = p[3] as f32 / 255.0;
        img.px[i * 4] = p[0] as f32 / 255.0 * a;
        img.px[i * 4 + 1] = p[1] as f32 / 255.0 * a;
        img.px[i * 4 + 2] = p[2] as f32 / 255.0 * a;
        img.px[i * 4 + 3] = a;
    }
    Ok(img)
}
