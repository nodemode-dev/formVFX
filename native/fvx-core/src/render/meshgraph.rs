use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

use parking_lot::Mutex;
use serde_json::{Value as Json, json};

use super::mesh::Tri;
use crate::geom::Mat4;

pub const GROUP: &str = "meshRecipe";
pub const PROP: &str = "graph";

pub struct Kind {
    pub op: &'static str,
    pub help: &'static str,
}

pub const KINDS: &[Kind] = &[
    Kind { op: "primitive", help: "{kind: cube|sphere|plane|torus|cone|cylinder, width?, height?, depth?, radius?, tubeRadius?, segments?, rings?, mode?: replace|add (default replace)}: a primitive mesh" },
    Kind { op: "model", help: "{item: a 3D model footage item (id or name), mode?: replace|add}: another model's mesh, fitted like a model layer" },
    Kind { op: "subdivide", help: "{scheme?: catmullClark|bilinear, levels?: 1 to 4}: Catmull-Clark smooths and rounds; bilinear only splits faces" },
    Kind { op: "transform", help: "{translate?: [x, y, z], rotate?: [x, y, z] degrees, scale?: number or [x, y, z]}: moves the mesh in layer space" },
    Kind { op: "instance", help: "{points?: [[x, y, z]...], grid?: [columns, rows, layers], spacing?: [x, y, z], scale?}: copies the mesh onto points" },
    Kind { op: "cameraProject", help: "{}: sets every vertex's texture coordinates from where the active camera sees it, so a texture or a composition lands on the model as projected from the camera" },
    Kind { op: "smoothNormals", help: "{}: recomputes smooth normals" },
];

pub fn kinds_json() -> Json {
    json!(KINDS.iter().map(|k| json!({"op": k.op, "socket": "mesh", "help": k.help})).collect::<Vec<_>>())
}

pub fn validate(nodes: &[Json]) -> Vec<String> {
    let mut probs = vec![];
    for (i, n) in nodes.iter().enumerate() {
        let op = n.get("op").and_then(Json::as_str).unwrap_or("");
        if !KINDS.iter().any(|k| k.op == op) {
            probs.push(format!("mesh node {}: `{op}` is not a mesh node ({})", i + 1, KINDS.iter().map(|k| k.op).collect::<Vec<_>>().join(", ")));
            continue;
        }
        if let Some(Json::String(s)) = n.get("scheme")
            && s != "catmullClark"
            && s != "bilinear"
        {
            probs.push(format!("mesh node {}: scheme is catmullClark or bilinear", i + 1));
        }
        if op == "subdivide" && n.get("levels").and_then(Json::as_u64).is_some_and(|l| l > 4) {
            probs.push(format!("mesh node {}: at most 4 subdivision levels", i + 1));
        }
        if op == "primitive"
            && let Some(k) = n.get("kind").and_then(Json::as_str)
            && !crate::model::prop::PRIMITIVES.iter().any(|p| p.eq_ignore_ascii_case(k))
        {
            probs.push(format!("mesh node {}: no primitive `{k}` ({})", i + 1, crate::model::prop::PRIMITIVES.join(", ")));
        }
    }
    probs
}

fn v3(n: &Json, k: &str, d: [f64; 3]) -> [f64; 3] {
    match n.get(k) {
        Some(Json::Number(x)) => {
            let x = x.as_f64().unwrap_or(1.0);
            [x, x, x]
        }
        Some(Json::Array(a)) => [0, 1, 2].map(|i| a.get(i).and_then(Json::as_f64).unwrap_or(d[i])),
        _ => d,
    }
}

fn f(n: &Json, k: &str, d: f64) -> f64 {
    n.get(k).and_then(Json::as_f64).unwrap_or(d)
}

pub struct Ctx<'a> {
    pub model: &'a dyn Fn(&Json) -> Option<Vec<Tri>>,
    pub project_uv: Option<&'a (dyn Fn([f64; 3]) -> Option<[f32; 2]> + Sync)>,
}

pub fn run(nodes: &[Json], mut tris: Vec<Tri>, cx: &Ctx) -> Vec<Tri> {
    for n in nodes {
        let add = n.get("mode").and_then(Json::as_str) == Some("add");
        match n.get("op").and_then(Json::as_str).unwrap_or("") {
            "primitive" => {
                let kind = n.get("kind").and_then(Json::as_str).and_then(|k| crate::model::prop::PRIMITIVES.iter().position(|p| p.eq_ignore_ascii_case(k))).unwrap_or(0) as u32;
                let t = super::mesh::primitive(kind, f(n, "width", 200.0), f(n, "height", 200.0), f(n, "depth", 200.0), f(n, "radius", 100.0), f(n, "tubeRadius", 30.0), f(n, "segments", 48.0) as usize, f(n, "rings", 24.0) as usize);
                tris = if add { tris.into_iter().chain(t).collect() } else { t };
            }
            "model" => {
                if let Some(t) = (cx.model)(n) {
                    tris = if add { tris.into_iter().chain(t).collect() } else { t };
                }
            }
            "subdivide" => {
                let cc = n.get("scheme").and_then(Json::as_str) != Some("bilinear");
                for _ in 0..(n.get("levels").and_then(Json::as_u64).unwrap_or(1).clamp(1, 4)) {
                    tris = subdivide(&tris, cc);
                }
            }
            "transform" => {
                let (t, r, s) = (v3(n, "translate", [0.0; 3]), v3(n, "rotate", [0.0; 3]), v3(n, "scale", [1.0; 3]));
                let m = Mat4::translate(t[0], t[1], t[2]) * Mat4::rot_z(r[2]) * Mat4::rot_y(r[1]) * Mat4::rot_x(r[0]) * Mat4::scale(s[0], s[1], s[2]);
                tris = xform(tris, &m);
            }
            "instance" => {
                let pts: Vec<[f64; 3]> = match n.get("points").and_then(Json::as_array) {
                    Some(a) => a.iter().map(|p| [0, 1, 2].map(|i| p.get(i).and_then(Json::as_f64).unwrap_or(0.0))).collect(),
                    None => {
                        let g = v3(n, "grid", [3.0, 1.0, 1.0]).map(|x| x.round().clamp(1.0, 64.0) as i64);
                        let sp = v3(n, "spacing", [250.0, 250.0, 250.0]);
                        let mut out = vec![];
                        for z in 0..g[2] {
                            for y in 0..g[1] {
                                for x in 0..g[0] {
                                    out.push([(x as f64 - (g[0] - 1) as f64 / 2.0) * sp[0], (y as f64 - (g[1] - 1) as f64 / 2.0) * sp[1], (z as f64 - (g[2] - 1) as f64 / 2.0) * sp[2]]);
                                }
                            }
                        }
                        out
                    }
                };
                let s = f(n, "scale", 1.0);
                let src = std::mem::take(&mut tris);
                for p in pts.iter().take(4096) {
                    tris.extend(xform(src.clone(), &(Mat4::translate(p[0], p[1], p[2]) * Mat4::scale(s, s, s))));
                }
            }
            "smoothNormals" => smooth_normals(&mut tris),
            "cameraProject" => {
                if let Some(pr) = cx.project_uv {
                    for t in tris.iter_mut() {
                        for k in 0..3 {
                            if let Some(uv) = pr(t.v[k]) {
                                t.uv[k] = uv;
                            }
                        }
                    }
                }
            }
            _ => {}
        }
    }
    tris
}

fn xform(tris: Vec<Tri>, m: &Mat4) -> Vec<Tri> {
    let nm = m.inverse().map(|i| i.transpose()).unwrap_or(*m);
    tris.into_iter()
        .map(|t| Tri {
            v: t.v.map(|v| m.apply(v)),
            n: t.n.map(|n| {
                let o = nm.apply_dir([n[0] as f64, n[1] as f64, n[2] as f64]);
                let k = (o[0] * o[0] + o[1] * o[1] + o[2] * o[2]).sqrt().max(1e-12);
                [(o[0] / k) as f32, (o[1] / k) as f32, (o[2] / k) as f32]
            }),
            ..t
        })
        .collect()
}

fn key(p: [f64; 3]) -> [i64; 3] {
    p.map(|x| (x * 1024.0).round() as i64)
}

pub fn smooth_normals(tris: &mut [Tri]) {
    let mut acc: HashMap<[i64; 3], [f64; 3]> = HashMap::new();
    for t in tris.iter() {
        let (a, b, c) = (t.v[0], t.v[1], t.v[2]);
        let e1 = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let e2 = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
        let n = [e1[1] * e2[2] - e1[2] * e2[1], e1[2] * e2[0] - e1[0] * e2[2], e1[0] * e2[1] - e1[1] * e2[0]];
        for v in t.v {
            let s = acc.entry(key(v)).or_insert([0.0; 3]);
            for i in 0..3 {
                s[i] += n[i];
            }
        }
    }
    let flip = tris.iter().map(|t| {
        let (a, b, c) = (t.v[0], t.v[1], t.v[2]);
        let e1 = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let e2 = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
        let n = [e1[1] * e2[2] - e1[2] * e2[1], e1[2] * e2[0] - e1[0] * e2[2], e1[0] * e2[1] - e1[1] * e2[0]];
        let o = t.n[0];
        n[0] * (o[0] as f64) + n[1] * (o[1] as f64) + n[2] * (o[2] as f64) < 0.0
    });
    let flips: Vec<bool> = flip.collect();
    for (t, fl) in tris.iter_mut().zip(flips) {
        for k in 0..3 {
            let s = acc.get(&key(t.v[k])).copied().unwrap_or([0.0, 0.0, 1.0]);
            let l = (s[0] * s[0] + s[1] * s[1] + s[2] * s[2]).sqrt().max(1e-12);
            let sg = if fl { -1.0 } else { 1.0 };
            t.n[k] = [(sg * s[0] / l) as f32, (sg * s[1] / l) as f32, (sg * s[2] / l) as f32];
        }
    }
}

struct Poly {
    v: Vec<usize>,
    uv: Vec<[f32; 2]>,
    mat: u16,
    n: [f32; 3],
}

fn subdivide(tris: &[Tri], cc: bool) -> Vec<Tri> {
    let mut ids: HashMap<[i64; 3], usize> = HashMap::new();
    let mut pos: Vec<[f64; 3]> = vec![];
    let mut polys: Vec<Poly> = Vec::with_capacity(tris.len());
    for t in tris {
        let v: Vec<usize> = t
            .v
            .iter()
            .map(|p| {
                *ids.entry(key(*p)).or_insert_with(|| {
                    pos.push(*p);
                    pos.len() - 1
                })
            })
            .collect();
        if v[0] == v[1] || v[1] == v[2] || v[0] == v[2] {
            continue;
        }
        let s = [0, 1, 2].map(|k| t.n[0][k] + t.n[1][k] + t.n[2][k]);
        let l = (s[0] * s[0] + s[1] * s[1] + s[2] * s[2]).sqrt().max(1e-12);
        polys.push(Poly { v, uv: t.uv.to_vec(), mat: t.mat, n: s.map(|x| x / l) });
    }
    let nv = pos.len();
    let face_pt: Vec<[f64; 3]> = polys.iter().map(|p| avg(p.v.iter().map(|i| pos[*i]))).collect();
    let mut edges: HashMap<(usize, usize), Vec<usize>> = HashMap::new();
    for (fi, p) in polys.iter().enumerate() {
        for k in 0..p.v.len() {
            let (a, b) = (p.v[k], p.v[(k + 1) % p.v.len()]);
            edges.entry((a.min(b), a.max(b))).or_default().push(fi);
        }
    }
    let mut edge_pt: HashMap<(usize, usize), [f64; 3]> = HashMap::new();
    for (e, fs) in &edges {
        let mid = avg([pos[e.0], pos[e.1]].into_iter());
        let p = if cc && fs.len() == 2 { avg([pos[e.0], pos[e.1], face_pt[fs[0]], face_pt[fs[1]]].into_iter()) } else { mid };
        edge_pt.insert(*e, p);
    }
    let mut new_pos = pos.clone();
    if cc {
        let mut vf: Vec<Vec<usize>> = vec![vec![]; nv];
        let mut ve: Vec<Vec<(usize, usize)>> = vec![vec![]; nv];
        for (fi, p) in polys.iter().enumerate() {
            for v in &p.v {
                vf[*v].push(fi);
            }
        }
        for e in edges.keys() {
            ve[e.0].push(*e);
            ve[e.1].push(*e);
        }
        for v in 0..nv {
            let boundary: Vec<&(usize, usize)> = ve[v].iter().filter(|e| edges[e].len() == 1).collect();
            if !boundary.is_empty() {
                if boundary.len() == 2 {
                    let mids = boundary.iter().map(|e| avg([pos[e.0], pos[e.1]].into_iter()));
                    let m = avg(mids);
                    new_pos[v] = [0, 1, 2].map(|i| (pos[v][i] + m[i]) / 2.0);
                }
                continue;
            }
            let n = vf[v].len() as f64;
            if n < 3.0 {
                continue;
            }
            let fp = avg(vf[v].iter().map(|f| face_pt[*f]));
            let rp = avg(ve[v].iter().map(|e| avg([pos[e.0], pos[e.1]].into_iter())));
            new_pos[v] = [0, 1, 2].map(|i| (fp[i] + 2.0 * rp[i] + (n - 3.0) * pos[v][i]) / n);
        }
    }
    let mut out = Vec::with_capacity(polys.len() * 8);
    for (fi, p) in polys.iter().enumerate() {
        let n = p.v.len();
        let fuv = avg2(p.uv.iter().copied());
        for k in 0..n {
            let (prev, cur, next) = ((k + n - 1) % n, k, (k + 1) % n);
            let e_in = (p.v[prev].min(p.v[cur]), p.v[prev].max(p.v[cur]));
            let e_out = (p.v[cur].min(p.v[next]), p.v[cur].max(p.v[next]));
            let quad = [new_pos[p.v[cur]], edge_pt[&e_out], face_pt[fi], edge_pt[&e_in]];
            let uv_out = avg2([p.uv[cur], p.uv[next]].into_iter());
            let uv_in = avg2([p.uv[prev], p.uv[cur]].into_iter());
            let quv = [p.uv[cur], uv_out, fuv, uv_in];
            let nn = p.n;
            out.push(Tri { v: [quad[0], quad[1], quad[2]], n: [nn; 3], uv: [quv[0], quv[1], quv[2]], mat: p.mat });
            out.push(Tri { v: [quad[0], quad[2], quad[3]], n: [nn; 3], uv: [quv[0], quv[2], quv[3]], mat: p.mat });
        }
    }
    if cc {
        smooth_normals(&mut out);
    }
    out
}

fn avg(it: impl Iterator<Item = [f64; 3]>) -> [f64; 3] {
    let mut s = [0.0; 3];
    let mut n = 0.0;
    for p in it {
        for i in 0..3 {
            s[i] += p[i];
        }
        n += 1.0;
    }
    if n > 0.0 { s.map(|x| x / n) } else { s }
}

fn avg2(it: impl Iterator<Item = [f32; 2]>) -> [f32; 2] {
    let mut s = [0.0f32; 2];
    let mut n = 0.0f32;
    for p in it {
        s[0] += p[0];
        s[1] += p[1];
        n += 1.0;
    }
    if n > 0.0 { [s[0] / n, s[1] / n] } else { s }
}

type Cache = Mutex<Vec<(String, Arc<Vec<Tri>>)>>;

pub fn cached(key: String, make: impl FnOnce() -> Vec<Tri>) -> Arc<Vec<Tri>> {
    static C: OnceLock<Cache> = OnceLock::new();
    let c = C.get_or_init(Default::default);
    if let Some(hit) = c.lock().iter().find(|e| e.0 == key).map(|e| e.1.clone()) {
        return hit;
    }
    let v = Arc::new(make());
    let mut g = c.lock();
    if g.len() >= 16 {
        g.remove(0);
    }
    g.push((key, v.clone()));
    v
}

pub fn graph_of(l: &crate::model::Layer) -> Option<Vec<Json>> {
    let p = l.props.sub(GROUP)?.get(PROP)?;
    let crate::model::Value::Str(s) = &p.value else { return None };
    serde_json::from_str::<Json>(s).ok()?.as_array().cloned().filter(|a| !a.is_empty())
}
