use rayon::prelude::*;
use serde_json::{Map, Value as Json};

use super::image::Img;

pub const RANKS: usize = 6;
pub const ALL: &[&str] = &["depth", "normal", "motion", "objectId", "cryptomatte"];

#[derive(Clone, Copy, Default)]
pub struct Px {
    pub z: f32,
    pub motion: [f32; 2],
    pub moving: bool,
    pub ranks: [(u32, f32); RANKS],
}

pub struct Passes {
    pub w: usize,
    pub h: usize,
    pub px: Vec<Px>,
    pub names: Vec<String>,
    pub ids: Vec<u64>,
    pub zoom: f64,
}

impl Passes {
    pub fn new(w: usize, h: usize, zoom: f64) -> Passes {
        Passes { w, h, px: vec![Px { z: f32::INFINITY, ..Px::default() }; w * h], names: vec![], ids: vec![], zoom }
    }

    pub fn object(&mut self, layer: u64, name: &str) -> u32 {
        if let Some(i) = self.ids.iter().position(|x| *x == layer) {
            return i as u32 + 1;
        }
        self.ids.push(layer);
        self.names.push(name.to_string());
        self.ids.len() as u32
    }

    pub fn cover(p: &mut Px, obj: u32, a: f32, z: Option<f32>, motion: Option<[f32; 2]>) {
        if a <= 1e-5 {
            return;
        }
        let k = 1.0 - a.min(1.0);
        for r in p.ranks.iter_mut() {
            r.1 *= k;
        }
        if let Some(slot) = p.ranks.iter_mut().find(|r| r.0 == obj) {
            slot.1 += a;
        } else if let Some(slot) = p.ranks.iter_mut().min_by(|x, y| x.1.total_cmp(&y.1))
            && (slot.0 == 0 || slot.1 < a)
        {
            *slot = (obj, a);
        }
        if a >= 0.5 {
            if let Some(z) = z {
                p.z = z;
            }
            match motion {
                Some(m) => {
                    p.motion = m;
                    p.moving = false;
                }
                None => p.moving = true,
            }
        }
    }

    pub fn front(&self, i: usize) -> (u32, f32) {
        let mut r = self.px[i].ranks;
        r.sort_by(|a, b| b.1.total_cmp(&a.1));
        r[0]
    }

    pub fn normals(&self) -> Vec<[f32; 3]> {
        let (w, h) = (self.w, self.h);
        let (cx, cy, f) = (w as f32 / 2.0, h as f32 / 2.0, self.zoom.max(1e-6) as f32);
        let pos = |x: usize, y: usize| -> Option<[f32; 3]> {
            let z = self.px[y * w + x].z;
            z.is_finite().then(|| [(x as f32 + 0.5 - cx) * z / f, (y as f32 + 0.5 - cy) * z / f, z])
        };
        (0..w * h)
            .into_par_iter()
            .map(|i| {
                let (x, y) = (i % w, i / w);
                let Some(c) = pos(x, y) else { return [0.0; 3] };
                let side = |dx: i64, dy: i64| -> Option<[f32; 3]> {
                    let (nx, ny) = (x as i64 + dx, y as i64 + dy);
                    if nx < 0 || ny < 0 || nx >= w as i64 || ny >= h as i64 {
                        return None;
                    }
                    let p = pos(nx as usize, ny as usize)?;
                    ((p[2] - c[2]).abs() < c[2].abs().max(1.0) * 0.05).then_some(p)
                };
                let sub = |a: [f32; 3], b: [f32; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
                let dx = match (side(1, 0), side(-1, 0)) {
                    (Some(r), _) => sub(r, c),
                    (None, Some(l)) => sub(c, l),
                    _ => return [0.0, 0.0, -1.0],
                };
                let dy = match (side(0, 1), side(0, -1)) {
                    (Some(d), _) => sub(d, c),
                    (None, Some(u)) => sub(c, u),
                    _ => return [0.0, 0.0, -1.0],
                };
                let n = [dy[1] * dx[2] - dy[2] * dx[1], dy[2] * dx[0] - dy[0] * dx[2], dy[0] * dx[1] - dy[1] * dx[0]];
                let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
                if l < 1e-12 { [0.0, 0.0, -1.0] } else { [n[0] / l, n[1] / l, n[2] / l] }
            })
            .collect()
    }

    pub fn needs_flow(&self) -> bool {
        self.px.iter().any(|p| p.moving)
    }

    pub fn fill_motion(&mut self, at: impl Fn(f32, f32) -> [f32; 2]) {
        let w = self.w;
        for (i, p) in self.px.iter_mut().enumerate() {
            if p.moving {
                p.motion = at((i % w) as f32 + 0.5, (i / w) as f32 + 0.5);
            }
        }
    }
}

pub fn crypto_hash(name: &str) -> f32 {
    let mut h = crate::effects::auxfx::murmur3(name.as_bytes(), 0);
    let exp = (h >> 23) & 255;
    if exp == 0 || exp == 255 {
        h ^= 1 << 23;
    }
    f32::from_bits(h)
}

pub fn wanted(list: Option<&Json>) -> Result<Vec<String>, String> {
    let Some(Json::Array(a)) = list else { return Ok(ALL.iter().map(|s| s.to_string()).collect()) };
    let mut out = vec![];
    for v in a {
        let s = v.as_str().unwrap_or("");
        let k = match s.to_ascii_lowercase().as_str() {
            "depth" | "z" => "depth",
            "normal" | "normals" | "n" => "normal",
            "motion" | "vector" | "velocity" => "motion",
            "objectid" | "id" | "object" => "objectId",
            "cryptomatte" | "crypto" => "cryptomatte",
            _ => return Err(format!("`{s}` is not a pass (depth, normal, motion, objectId, cryptomatte)")),
        };
        if !out.iter().any(|x| x == k) {
            out.push(k.to_string());
        }
    }
    Ok(out)
}

pub type Planes = Vec<(String, Vec<f32>)>;

pub fn planes(p: &Passes, beauty: Option<&Img>, which: &[String]) -> (Planes, Vec<(String, String)>) {
    let n = p.w * p.h;
    let mut planes: Vec<(String, Vec<f32>)> = vec![];
    let mut attrs: Vec<(String, String)> = vec![("formvfx/passes".into(), which.join(","))];
    if let Some(b) = beauty.filter(|b| b.w == p.w && b.h == p.h) {
        for (k, c) in ["R", "G", "B", "A"].iter().enumerate() {
            planes.push((c.to_string(), b.px.chunks(4).map(|q| q[k]).collect()));
        }
    }
    let has = |k: &str| which.iter().any(|x| x == k);
    if has("depth") {
        planes.push(("Z".into(), p.px.iter().map(|q| if q.z.is_finite() { q.z } else { 1.0e10 }).collect()));
    }
    if has("normal") {
        let nn = p.normals();
        for (k, c) in ["X", "Y", "Z"].iter().enumerate() {
            planes.push((format!("N.{c}"), nn.iter().map(|v| v[k]).collect()));
        }
    }
    if has("motion") {
        planes.push(("motion.X".into(), p.px.iter().map(|q| q.motion[0]).collect()));
        planes.push(("motion.Y".into(), p.px.iter().map(|q| q.motion[1]).collect()));
    }
    if has("objectId") {
        let fronts: Vec<(u32, f32)> = (0..n).map(|i| p.front(i)).collect();
        planes.push(("objectId".into(), fronts.iter().map(|f| f.0 as f32).collect()));
        planes.push(("coverage".into(), fronts.iter().map(|f| f.1.clamp(0.0, 1.0)).collect()));
        let mut m = Map::new();
        for (i, name) in p.names.iter().enumerate() {
            m.insert(name.clone(), Json::from(i + 1));
        }
        attrs.push(("formvfx/objectIds".into(), Json::Object(m).to_string()));
    }
    if has("cryptomatte") {
        let hashes: Vec<f32> = p.names.iter().map(|s| crypto_hash(s)).collect();
        let layer = "CryptoObject";
        for part in 0..RANKS / 2 {
            let mut ch: [Vec<f32>; 4] = [vec![0.0; n], vec![0.0; n], vec![0.0; n], vec![0.0; n]];
            for (i, px) in p.px.iter().enumerate() {
                let mut r = px.ranks;
                r.sort_by(|a, b| b.1.total_cmp(&a.1));
                for k in 0..2 {
                    let (obj, cov) = r[part * 2 + k];
                    if obj > 0 && cov > 0.0 {
                        ch[k * 2][i] = hashes[obj as usize - 1];
                        ch[k * 2 + 1][i] = cov.min(1.0);
                    }
                }
            }
            for (k, c) in ["R", "G", "B", "A"].iter().enumerate() {
                planes.push((format!("{layer}{part:02}.{c}"), std::mem::take(&mut ch[k])));
            }
        }
        let key = format!("{:08x}", crate::effects::auxfx::murmur3(layer.as_bytes(), 0))[..7].to_string();
        let mut m = Map::new();
        for (name, h) in p.names.iter().zip(&hashes) {
            m.insert(name.clone(), Json::from(format!("{:08x}", h.to_bits())));
        }
        attrs.push((format!("cryptomatte/{key}/name"), layer.into()));
        attrs.push((format!("cryptomatte/{key}/hash"), "MurmurHash3_32".into()));
        attrs.push((format!("cryptomatte/{key}/conversion"), "uint32_to_float32".into()));
        attrs.push((format!("cryptomatte/{key}/manifest"), Json::Object(m).to_string()));
    }
    (planes, attrs)
}
