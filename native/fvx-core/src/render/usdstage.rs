use std::collections::HashMap;
use std::path::{Path, PathBuf};

use fsh_core::{Mat4, Quat, Vec3};
use fsh_io::usd::{Prim, Property, PropertyKind, Reference, Stage, Value};
use serde_json::{Value as Json, json};

use super::model3d::Model;

pub const EXT: [&str; 4] = ["usd", "usda", "usdc", "usdz"];
const MAX_DEPTH: u32 = 8;
const MAX_INSTANCES: usize = 10_000;

#[derive(Clone, Debug, Default)]
pub struct Opts {
    pub variants: Vec<(String, String)>,
    pub hidden: Vec<String>,
}

impl Opts {
    pub fn parse(s: &str) -> Opts {
        let j: Json = serde_json::from_str(s).unwrap_or(Json::Null);
        let variants = j.get("variants").and_then(Json::as_object).map(|m| m.iter().filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string()))).collect()).unwrap_or_default();
        let hidden = j.get("hidden").and_then(Json::as_array).map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect()).unwrap_or_default();
        Opts { variants, hidden }
    }

    pub fn to_json(&self) -> Json {
        json!({"variants": self.variants.iter().map(|(k, v)| (k.clone(), json!(v))).collect::<serde_json::Map<_, _>>(), "hidden": self.hidden})
    }
}

pub struct Composed {
    pub stage: Stage,
    pub notes: Vec<String>,
    pub variant_sets: Vec<(String, Vec<String>, Option<String>)>,
    pub assets: Option<Vec<(String, Vec<u8>)>>,
}

fn note(notes: &mut Vec<String>, n: impl Into<String>) {
    let n = n.into();
    if !notes.contains(&n) {
        notes.push(n);
    }
}

fn inside(root: &Path, rel: &str) -> Option<PathBuf> {
    let rel = rel.trim_start_matches("./");
    if rel.contains("://") || Path::new(rel).is_absolute() {
        return None;
    }
    let mut out = root.to_path_buf();
    for part in Path::new(rel).components() {
        match part {
            std::path::Component::Normal(p) => out.push(p),
            std::path::Component::CurDir => {}
            _ => return None,
        }
    }
    out.is_file().then_some(out)
}

struct Scan<'a> {
    b: &'a [u8],
    i: usize,
}

impl Scan<'_> {
    fn skip_string(&mut self) {
        let q = self.b[self.i];
        let triple = self.b.get(self.i..self.i + 3) == Some(&[q, q, q][..]);
        self.i += if triple { 3 } else { 1 };
        while self.i < self.b.len() {
            if self.b[self.i] == b'\\' {
                self.i += 2;
                continue;
            }
            if triple {
                if self.b.get(self.i..self.i + 3) == Some(&[q, q, q][..]) {
                    self.i += 3;
                    return;
                }
            } else if self.b[self.i] == q {
                self.i += 1;
                return;
            }
            self.i += 1;
        }
    }

    fn ws(&mut self) {
        while self.i < self.b.len() {
            match self.b[self.i] {
                b' ' | b'\t' | b'\r' | b'\n' => self.i += 1,
                b'#' => {
                    while self.i < self.b.len() && self.b[self.i] != b'\n' {
                        self.i += 1;
                    }
                }
                _ => return,
            }
        }
    }

    fn string(&mut self) -> Option<String> {
        self.ws();
        let q = *self.b.get(self.i)?;
        if q != b'"' && q != b'\'' {
            return None;
        }
        let start = self.i + 1;
        self.skip_string();
        Some(String::from_utf8_lossy(&self.b[start..self.i.saturating_sub(1)]).to_string())
    }

    fn block(&mut self, open: u8, close: u8) -> Option<(usize, usize)> {
        self.ws();
        if self.b.get(self.i) != Some(&open) {
            return None;
        }
        let start = self.i + 1;
        let mut depth = 0;
        while self.i < self.b.len() {
            let c = self.b[self.i];
            if c == b'"' || c == b'\'' {
                self.skip_string();
                continue;
            }
            if c == b'#' {
                while self.i < self.b.len() && self.b[self.i] != b'\n' {
                    self.i += 1;
                }
                continue;
            }
            if c == open {
                depth += 1;
            } else if c == close {
                depth -= 1;
                if depth == 0 {
                    self.i += 1;
                    return Some((start, self.i - 1));
                }
            }
            self.i += 1;
        }
        None
    }
}

fn authored_selections(text: &str) -> HashMap<String, String> {
    let mut out = HashMap::new();
    let b = text.as_bytes();
    let mut s = Scan { b, i: 0 };
    while s.i < b.len() {
        let c = b[s.i];
        if c == b'"' || c == b'\'' {
            s.skip_string();
            continue;
        }
        if b[s.i..].starts_with(b"variants") && (s.i == 0 || !b[s.i - 1].is_ascii_alphanumeric()) {
            s.i += 8;
            s.ws();
            if b.get(s.i) == Some(&b'=') {
                s.i += 1;
                if let Some((a, z)) = s.block(b'{', b'}') {
                    let inner = &text[a..z];
                    for part in inner.split(['\n', ';']) {
                        let part = part.trim().trim_start_matches("string").trim();
                        if let Some((k, v)) = part.split_once('=') {
                            out.insert(k.trim().to_string(), v.trim().trim_matches('"').to_string());
                        }
                    }
                }
            }
            continue;
        }
        s.i += 1;
    }
    out
}

fn apply_variants(text: &str, picks: &HashMap<String, String>, sets: &mut Vec<(String, Vec<String>, Option<String>)>) -> String {
    let b = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut s = Scan { b, i: 0 };
    let mut copied = 0;
    while s.i < b.len() {
        let c = b[s.i];
        if c == b'"' || c == b'\'' {
            s.skip_string();
            continue;
        }
        if c == b'#' {
            while s.i < b.len() && b[s.i] != b'\n' {
                s.i += 1;
            }
            continue;
        }
        if b[s.i..].starts_with(b"variantSet") && (s.i == 0 || !b[s.i - 1].is_ascii_alphanumeric()) && b.get(s.i + 10).is_some_and(|c| c.is_ascii_whitespace()) {
            let at = s.i;
            s.i += 10;
            let Some(name) = s.string() else { continue };
            s.ws();
            if b.get(s.i) != Some(&b'=') {
                continue;
            }
            s.i += 1;
            let Some((a, z)) = s.block(b'{', b'}') else { break };
            let end = s.i;
            let mut inner = Scan { b: &b[..z], i: a };
            let mut choices: Vec<(String, (usize, usize))> = vec![];
            while let Some(choice) = inner.string() {
                inner.ws();
                if b.get(inner.i) == Some(&b'(') {
                    inner.block(b'(', b')');
                }
                let Some(body) = inner.block(b'{', b'}') else { break };
                choices.push((choice, body));
            }
            let pick = picks.get(&name).cloned();
            out.push_str(&text[copied..at]);
            if let Some((_, (ba, bz))) = pick.as_ref().and_then(|p| choices.iter().find(|c| &c.0 == p)) {
                out.push_str(&text[*ba..*bz]);
            }
            copied = end;
            if !sets.iter().any(|x| x.0 == name) {
                sets.push((name, choices.iter().map(|c| c.0.clone()).collect(), pick));
            }
            continue;
        }
        s.i += 1;
    }
    out.push_str(&text[copied..]);
    out
}

fn read_layer(bytes: &[u8], picks: &HashMap<String, String>, sets: &mut Vec<(String, Vec<String>, Option<String>)>, notes: &mut Vec<String>) -> Result<Stage, String> {
    if bytes.starts_with(b"PXR-USDC") {
        if bytes.windows(17).any(|w| w == b"variantSelection") {
            note(notes, "variant sets in binary (usdc) layers were not followed");
        }
        return fsh_io::usd::usdc::read(bytes).map_err(|e| e.to_string());
    }
    let text = std::str::from_utf8(bytes).map_err(|_| "the USD layer is neither usdc nor UTF-8 usda text".to_string())?;
    let mut authored = authored_selections(text);
    for (k, v) in picks {
        authored.insert(k.clone(), v.clone());
    }
    let text = apply_variants(text, &authored, sets);
    fsh_io::usd::usda::read(&text).map_err(|e| e.to_string())
}

fn merge(strong: &mut Prim, weak: &Prim) {
    if strong.type_name.is_empty() {
        strong.type_name = weak.type_name.clone();
    }
    for p in &weak.properties {
        if strong.property(&p.name).is_none() {
            strong.properties.push(p.clone());
        }
    }
    for (k, v) in &weak.metadata {
        if !strong.metadata.iter().any(|m| &m.0 == k) && k != "references" && k != "payload" {
            strong.metadata.push((k.clone(), v.clone()));
        }
    }
    for c in &weak.children {
        match strong.children.iter_mut().find(|x| x.name == c.name) {
            Some(s) => merge(s, c),
            None => strong.children.push(c.clone()),
        }
    }
}

fn merge_roots(strong: &mut Vec<Prim>, weak: &[Prim]) {
    for w in weak {
        match strong.iter_mut().find(|s| s.name == w.name) {
            Some(s) => merge(s, w),
            None => strong.push(w.clone()),
        }
    }
}

fn find<'a>(prims: &'a [Prim], path: &str) -> Option<&'a Prim> {
    let mut parts = path.trim_start_matches('/').split('/').filter(|s| !s.is_empty());
    let first = parts.next()?;
    let mut cur = prims.iter().find(|p| p.name == first)?;
    for part in parts {
        cur = cur.children.iter().find(|p| p.name == part)?;
    }
    Some(cur)
}

fn default_prim(stage: &Stage) -> Option<String> {
    match stage.meta("defaultPrim") {
        Some(Value::Token(s) | Value::String(s)) => Some(s.trim_start_matches('/').to_string()),
        _ => stage.roots.iter().find(|p| p.type_name != "Material" && !p.name.is_empty()).map(|p| p.name.clone()),
    }
}

fn load_stage(file: &Path, root: &Path, picks: &HashMap<String, String>, cx: &mut Composed, depth: u32) -> Result<Stage, String> {
    let bytes = std::fs::read(file).map_err(|e| format!("cannot read {}: {e}", file.display()))?;
    let mut stage = if bytes.starts_with(b"PK\x03\x04") {
        let pkg = fsh_io::usd::usdz::read(&bytes).map_err(|e| e.to_string())?;
        let s = read_layer(&pkg.layer, picks, &mut cx.variant_sets, &mut cx.notes)?;
        if depth == 0 {
            cx.assets = Some(pkg.assets);
        }
        s
    } else {
        read_layer(&bytes, picks, &mut cx.variant_sets, &mut cx.notes)?
    };
    let folder = file.parent().unwrap_or(root).to_path_buf();
    if let Some(Value::AssetArray(subs)) = stage.meta("subLayers").cloned() {
        for sub in subs {
            match (depth < MAX_DEPTH).then(|| inside(&folder, &sub)).flatten() {
                Some(p) => {
                    let weak = load_stage(&p, root, picks, cx, depth + 1)?;
                    merge_roots(&mut stage.roots, &weak.roots);
                }
                None => note(&mut cx.notes, format!("sublayer {sub} is outside the stage's folder or missing and was not loaded")),
            }
        }
        stage.metadata.retain(|m| m.0 != "subLayers");
    }
    let mut roots = std::mem::take(&mut stage.roots);
    for p in roots.iter_mut() {
        resolve_arcs(p, &folder, root, picks, cx, depth);
    }
    stage.roots = roots;
    Ok(stage)
}

fn resolve_arcs(p: &mut Prim, folder: &Path, root: &Path, picks: &HashMap<String, String>, cx: &mut Composed, depth: u32) {
    for arc in ["references", "payload"] {
        let Some(pos) = p.metadata.iter().position(|m| m.0 == arc) else { continue };
        let Value::References(refs) = p.metadata[pos].1.clone() else { continue };
        let mut keep: Vec<Reference> = vec![];
        for r in refs {
            if r.asset.is_empty() {
                keep.push(r);
                continue;
            }
            let Some(file) = (depth < MAX_DEPTH).then(|| inside(folder, &r.asset)).flatten() else {
                note(&mut cx.notes, format!("{} {} is outside the stage's folder or missing and was not loaded", if arc == "payload" { "payload" } else { "reference" }, r.asset));
                continue;
            };
            match load_stage(&file, root, picks, cx, depth + 1) {
                Ok(other) => {
                    let target = if r.prim.is_empty() { default_prim(&other).map(|d| format!("/{d}")) } else { Some(r.prim.clone()) };
                    match target.as_deref().and_then(|t| find(&other.roots, t)) {
                        Some(t) => merge(p, &t.clone()),
                        None => note(&mut cx.notes, format!("{} names a prim that is not there", r.asset)),
                    }
                }
                Err(e) => note(&mut cx.notes, format!("{}: {e}", r.asset)),
            }
        }
        if keep.is_empty() {
            p.metadata.remove(pos);
        } else {
            p.metadata[pos].1 = Value::References(keep);
        }
    }
    for c in p.children.iter_mut() {
        resolve_arcs(c, folder, root, picks, cx, depth);
    }
}

fn attr(name: &str, type_name: &str, value: Value) -> Property {
    Property { name: name.into(), kind: PropertyKind::Attribute { type_name: type_name.into(), value: Some(value), samples: vec![], connections: vec![], uniform: false, custom: false }, metadata: vec![] }
}

fn num(p: &Prim, name: &str, d: f64) -> f64 {
    match p.value(name) {
        Some(Value::Double(x)) => *x,
        Some(Value::Float(x) | Value::Half(x)) => *x as f64,
        Some(Value::Int(x)) => *x as f64,
        _ => d,
    }
}

fn shape_mesh(p: &mut Prim) {
    let kind = match p.type_name.as_str() {
        "Cube" => 0,
        "Sphere" => 1,
        "Plane" => 2,
        "Cone" => 4,
        "Cylinder" | "Capsule" => 5,
        _ => return,
    };
    let (r, h) = (num(p, "radius", 1.0), num(p, "height", 2.0));
    let size = num(p, "size", 2.0);
    let (w, len) = (num(p, "width", 2.0), num(p, "length", 2.0));
    let tris = match kind {
        0 => super::mesh::primitive(0, size, size, size, 0.0, 0.0, 4, 2),
        1 => super::mesh::primitive(1, 0.0, 0.0, 0.0, r, 0.0, 48, 24),
        2 => super::mesh::primitive(2, w, len, 0.0, 0.0, 0.0, 4, 2),
        _ => super::mesh::primitive(kind, 0.0, h, 0.0, r, 0.0, 48, 24),
    };
    let axis = match p.value("axis") {
        Some(Value::Token(t)) => t.clone(),
        _ => "Z".to_string(),
    };
    let orient = |v: [f64; 3]| -> [f32; 3] {
        let u = [v[0], -v[1], -v[2]];
        let r = match (kind, axis.as_str()) {
            (0 | 1, _) => u,
            (2, "Y") => [u[0], u[1], u[2]],
            (2, "X") => [u[1], u[0], u[2]],
            (2, _) => [u[0], u[2], -u[1]],
            (_, "X") => [u[1], u[0], u[2]],
            (_, "Y") => u,
            _ => [u[0], -u[2], u[1]],
        };
        [r[0] as f32, r[1] as f32, r[2] as f32]
    };
    let mut pts = Vec::with_capacity(tris.len() * 3);
    let mut nrm = Vec::with_capacity(tris.len() * 3);
    for t in &tris {
        for k in [0, 2, 1] {
            pts.push(orient(t.v[k]));
            nrm.push(orient([t.n[k][0] as f64, t.n[k][1] as f64, t.n[k][2] as f64]));
        }
    }
    let n = pts.len();
    p.type_name = "Mesh".into();
    p.properties.retain(|x| !["radius", "height", "size", "width", "length", "axis", "extent"].contains(&x.name.as_str()));
    p.properties.push(attr("points", "point3f[]", Value::Float3Array(pts)));
    let mut normals = attr("normals", "normal3f[]", Value::Float3Array(nrm));
    normals.metadata.push(("interpolation".into(), Value::Token("faceVarying".into())));
    p.properties.push(normals);
    p.properties.push(attr("faceVertexCounts", "int[]", Value::IntArray(vec![3; n / 3])));
    p.properties.push(attr("faceVertexIndices", "int[]", Value::IntArray((0..n as i32).collect())));
}

fn quat_of(v: &[f32; 4]) -> Quat {
    Quat::new(v[0], v[1], v[2], v[3]).normalize()
}

fn instancers(p: &mut Prim, roots: &[Prim], path: &str, notes: &mut Vec<String>) {
    if p.type_name == "PointInstancer" {
        let protos: Vec<String> = match p.property("prototypes").map(|x| &x.kind) {
            Some(PropertyKind::Relationship { targets }) => targets.clone(),
            _ => vec![],
        };
        let positions = match p.value("positions") {
            Some(Value::Float3Array(a)) => a.clone(),
            _ => vec![],
        };
        let idx = match p.value("protoIndices") {
            Some(Value::IntArray(a)) => a.clone(),
            _ => vec![0; positions.len()],
        };
        let orients: Vec<[f32; 4]> = match p.value("orientations") {
            Some(Value::Float4Array(a)) => a.clone(),
            _ => vec![],
        };
        let scales = match p.value("scales") {
            Some(Value::Float3Array(a)) => a.clone(),
            _ => vec![],
        };
        let resolve = |t: &str| -> Option<Prim> {
            let abs = if t.starts_with('/') { t.to_string() } else { format!("{path}/{t}") };
            find(roots, &abs).or_else(|| p.children.iter().find(|c| abs.ends_with(&format!("/{}", c.name)))).cloned()
        };
        let proto_prims: Vec<Option<Prim>> = protos.iter().map(|t| resolve(t)).collect();
        if positions.len() > MAX_INSTANCES {
            note(notes, format!("point instancers were cut to {MAX_INSTANCES} instances"));
        }
        let mut kids = vec![];
        for (i, pos) in positions.iter().take(MAX_INSTANCES).enumerate() {
            let Some(Some(proto)) = proto_prims.get(idx.get(i).copied().unwrap_or(0).max(0) as usize) else { continue };
            let mut m = Mat4::translation(Vec3::new(pos[0], pos[1], pos[2]));
            if let Some(q) = orients.get(i) {
                m = m * quat_of(q).to_mat4();
            }
            if let Some(s) = scales.get(i) {
                m = m * Mat4::scale(Vec3::new(s[0], s[1], s[2]));
            }
            let mut x = Prim::new("Xform", format!("instance_{i}"));
            let mut cols = [0.0f64; 16];
            for (c, v) in cols.iter_mut().enumerate() {
                *v = m.m[c % 4][c / 4] as f64;
            }
            x.properties.push(attr("xformOp:transform", "matrix4d", Value::Matrix4d(cols)));
            x.properties.push(attr("xformOpOrder", "token[]", Value::TokenArray(vec!["xformOp:transform".into()])));
            let mut child = proto.clone();
            child.metadata.retain(|m| m.0 != "active");
            x.children.push(child);
            kids.push(x);
        }
        p.type_name = "Xform".into();
        p.children.retain(|c| !protos.iter().any(|t| t.ends_with(&format!("/{}", c.name)) || *t == c.name));
        p.children.extend(kids);
        p.properties.retain(|x| !["positions", "protoIndices", "orientations", "scales", "prototypes"].contains(&x.name.as_str()));
    }
    let base = path.to_string();
    for c in p.children.iter_mut() {
        let cp = format!("{base}/{}", c.name);
        instancers(c, roots, &cp, notes);
        shape_mesh(c);
    }
}

fn hide(p: &mut Prim, path: &str, hidden: &[String]) {
    if hidden.iter().any(|h| h == path) {
        p.properties.retain(|x| x.name != "visibility");
        p.properties.push(attr("visibility", "token", Value::Token("invisible".into())));
    }
    for c in p.children.iter_mut() {
        let cp = format!("{path}/{}", c.name);
        hide(c, &cp, hidden);
    }
}

pub fn compose(file: &Path, opts: &Opts) -> Result<Composed, String> {
    let root = file.parent().map(Path::to_path_buf).unwrap_or_default();
    let picks: HashMap<String, String> = opts.variants.iter().cloned().collect();
    let mut cx = Composed { stage: Stage::default(), notes: vec![], variant_sets: vec![], assets: None };
    let mut stage = load_stage(file, &root, &picks, &mut cx, 0)?;
    let snapshot = stage.roots.clone();
    let mut notes = std::mem::take(&mut cx.notes);
    for p in stage.roots.iter_mut() {
        let path = format!("/{}", p.name);
        instancers(p, &snapshot, &path, &mut notes);
        shape_mesh(p);
        hide(p, &path, &opts.hidden);
    }
    cx.notes = notes;
    cx.stage = stage;
    Ok(cx)
}

pub fn load(path: &str, opts: &Opts) -> Result<Model, String> {
    let file = Path::new(path);
    let cx = compose(file, opts)?;
    let name = file.file_stem().and_then(|s| s.to_str()).unwrap_or("stage");
    let sib = fsh_io::Siblings::of(file);
    let assets = match &cx.assets {
        Some(a) => fsh_io::usd::Assets::Package(a),
        None => fsh_io::usd::Assets::Folder(&sib),
    };
    let raw = fsh_io::usd::raw_from_stage(&cx.stage, name, &assets, &fsh_io::Watch::new()).map_err(|e| format!("{path}: {e}"))?;
    super::fbx::from_raw(path, raw)
}

fn local(p: &Prim) -> Mat4 {
    let Some(Value::TokenArray(order)) = p.value("xformOpOrder") else { return Mat4::IDENTITY };
    let mut m = Mat4::IDENTITY;
    for op in order {
        if op == "!resetXformStack!" {
            m = Mat4::IDENTITY;
            continue;
        }
        let (inv, name) = match op.strip_prefix("!invert!") {
            Some(n) => (true, n),
            None => (false, op.as_str()),
        };
        let kind = name.strip_prefix("xformOp:").and_then(|k| k.split(':').next()).unwrap_or("");
        let v = p.value(name);
        let v3 = |v: Option<&Value>| -> Option<Vec3> {
            match v? {
                Value::Float3(a) => Some(Vec3::new(a[0], a[1], a[2])),
                Value::Double3(a) => Some(Vec3::new(a[0] as f32, a[1] as f32, a[2] as f32)),
                _ => None,
            }
        };
        let sc = |v: Option<&Value>| -> Option<f32> {
            match v? {
                Value::Float(x) | Value::Half(x) => Some(*x),
                Value::Double(x) => Some(*x as f32),
                _ => None,
            }
        };
        let x = match kind {
            "translate" => v3(v).map(Mat4::translation),
            "scale" => v3(v).map(Mat4::scale),
            "rotateX" => sc(v).map(|a| Mat4::rotation_x(a.to_radians())),
            "rotateY" => sc(v).map(|a| Mat4::rotation_y(a.to_radians())),
            "rotateZ" => sc(v).map(|a| Mat4::rotation_z(a.to_radians())),
            k if k.starts_with("rotate") && k.len() == 9 => v3(v).map(|d| {
                let mut r = Mat4::IDENTITY;
                for c in k[6..].chars() {
                    let a = match c {
                        'X' => Mat4::rotation_x(d.x.to_radians()),
                        'Y' => Mat4::rotation_y(d.y.to_radians()),
                        _ => Mat4::rotation_z(d.z.to_radians()),
                    };
                    r = a * r;
                }
                r
            }),
            "orient" => match v {
                Some(Value::Float4(q)) => Some(quat_of(q).to_mat4()),
                _ => None,
            },
            "transform" => match v {
                Some(Value::Matrix4d(a)) => Some(Mat4::from_cols_array(&a.map(|x| x as f32))),
                _ => None,
            },
            _ => None,
        };
        if let Some(mut x) = x {
            if inv {
                x = x.inverse().unwrap_or(Mat4::IDENTITY);
            }
            m = m * x;
        }
    }
    m
}

pub struct Found {
    pub path: String,
    pub kind: String,
    pub world: Mat4,
    pub prim: Prim,
}

fn walk(p: &Prim, path: &str, parent: Mat4, out: &mut Vec<Found>, tree: &mut Vec<Json>, depth: usize) {
    if depth > 64 {
        return;
    }
    let world = parent * local(p);
    let visible = !matches!(p.value("visibility"), Some(Value::Token(t)) if t == "invisible");
    tree.push(json!({"path": path, "type": p.type_name, "visible": visible}));
    if p.type_name == "Camera" || p.type_name.ends_with("Light") {
        out.push(Found { path: path.to_string(), kind: p.type_name.clone(), world, prim: p.clone() });
    }
    for c in &p.children {
        walk(c, &format!("{path}/{}", c.name), world, out, tree, depth + 1);
    }
}

pub fn scan(cx: &Composed) -> (Vec<Found>, Vec<Json>) {
    let mut out = vec![];
    let mut tree = vec![];
    let up_z = matches!(cx.stage.meta("upAxis"), Some(Value::Token(t) | Value::String(t)) if t == "Z");
    let base = if up_z { Mat4::rotation_x(-std::f32::consts::FRAC_PI_2) } else { Mat4::IDENTITY };
    for p in &cx.stage.roots {
        walk(p, &format!("/{}", p.name), base, &mut out, &mut tree, 0);
    }
    (out, tree)
}

pub fn prim_num(p: &Prim, name: &str, d: f64) -> f64 {
    num(p, name, d)
}

pub fn prim_colour(p: &Prim) -> [f64; 3] {
    match p.value("inputs:color").or(p.value("color")) {
        Some(Value::Float3(c)) => [c[0] as f64, c[1] as f64, c[2] as f64],
        _ => [1.0; 3],
    }
}
