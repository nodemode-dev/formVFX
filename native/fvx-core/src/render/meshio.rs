use super::model3d::{Material, Mesh, Model};

pub fn stl(data: &[u8]) -> Result<Model, String> {
    let ascii = data.starts_with(b"solid") && std::str::from_utf8(&data[..data.len().min(4096)]).is_ok_and(|s| s.contains("facet"));
    let mut mesh = Mesh::default();
    if ascii {
        let text = String::from_utf8_lossy(data);
        let mut tri: Vec<[f32; 3]> = vec![];
        for line in text.lines() {
            let mut it = line.split_whitespace();
            if it.next() != Some("vertex") {
                continue;
            }
            let v: Vec<f32> = it.filter_map(|x| x.parse().ok()).collect();
            if v.len() >= 3 {
                tri.push([v[0], v[1], v[2]]);
            }
        }
        if tri.len() < 3 {
            return Err("no triangles in this STL".into());
        }
        mesh.pos = tri[..tri.len() / 3 * 3].to_vec();
    } else {
        let n = data.get(80..84).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])).ok_or("short STL file")? as usize;
        if data.len() < 84 + n * 50 {
            return Err(format!("this STL says it has {n} triangles but the file is shorter"));
        }
        let f = |at: usize| f32::from_le_bytes([data[at], data[at + 1], data[at + 2], data[at + 3]]);
        for t in 0..n {
            let at = 84 + t * 50 + 12;
            for k in 0..3 {
                let p = at + k * 12;
                mesh.pos.push([f(p), f(p + 4), f(p + 8)]);
            }
        }
        if n == 0 {
            return Err("no triangles in this STL".into());
        }
    }
    mesh.idx = (0..mesh.pos.len() as u32).collect();
    Ok(Model { meshes: vec![mesh], ..Model::default() })
}

pub fn ply(data: &[u8]) -> Result<Model, String> {
    let end = data.windows(10).position(|w| w == b"end_header").ok_or("not a PLY file (no end_header)")?;
    let head = String::from_utf8_lossy(&data[..end]);
    let mut body = end + 10;
    if data.get(body) == Some(&b'\r') {
        body += 1;
    }
    if data.get(body) == Some(&b'\n') {
        body += 1;
    }
    let mut format = "ascii";
    type PlyProp = (String, String, Option<(String, String)>);
    let mut elements: Vec<(String, usize, Vec<PlyProp>)> = vec![];
    for line in head.lines() {
        let w: Vec<&str> = line.split_whitespace().collect();
        match w.as_slice() {
            ["format", f, ..] => format = if f.starts_with("binary_little") { "le" } else if f.starts_with("binary_big") { "be" } else { "ascii" },
            ["element", name, n] => elements.push((name.to_string(), n.parse().unwrap_or(0), vec![])),
            ["property", "list", ct, it, name] => {
                if let Some(e) = elements.last_mut() {
                    e.2.push((name.to_string(), String::new(), Some((ct.to_string(), it.to_string()))));
                }
            }
            ["property", t, name] => {
                if let Some(e) = elements.last_mut() {
                    e.2.push((name.to_string(), t.to_string(), None));
                }
            }
            _ => {}
        }
    }
    let size = |t: &str| match t {
        "char" | "uchar" | "int8" | "uint8" => 1,
        "short" | "ushort" | "int16" | "uint16" => 2,
        "double" | "float64" => 8,
        _ => 4,
    };
    let mut at = body;
    let text = if format == "ascii" { String::from_utf8_lossy(&data[body..]).to_string() } else { String::new() };
    let mut words = text.split_whitespace();
    let mut read = |t: &str, at: &mut usize| -> Result<f64, String> {
        if format == "ascii" {
            return words.next().and_then(|w| w.parse::<f64>().ok()).ok_or_else(|| "PLY data ends early".to_string());
        }
        let n = size(t);
        let b = data.get(*at..*at + n).ok_or("PLY data ends early")?;
        *at += n;
        let mut a = [0u8; 8];
        a[..n].copy_from_slice(b);
        if format == "be" {
            a[..n].reverse();
        }
        Ok(match t {
            "char" | "int8" => a[0] as i8 as f64,
            "uchar" | "uint8" => a[0] as f64,
            "short" | "int16" => i16::from_le_bytes([a[0], a[1]]) as f64,
            "ushort" | "uint16" => u16::from_le_bytes([a[0], a[1]]) as f64,
            "int" | "int32" => i32::from_le_bytes([a[0], a[1], a[2], a[3]]) as f64,
            "uint" | "uint32" => u32::from_le_bytes([a[0], a[1], a[2], a[3]]) as f64,
            "double" | "float64" => f64::from_le_bytes(a),
            _ => f32::from_le_bytes([a[0], a[1], a[2], a[3]]) as f64,
        })
    };
    let mut mesh = Mesh::default();
    let mut colours: Vec<[f32; 3]> = vec![];
    for (name, count, props) in &elements {
        for _ in 0..*count {
            let mut v = [0.0f32; 3];
            let mut n = [0.0f32; 3];
            let mut c = [-1.0f32; 3];
            let mut has_n = false;
            for (pname, t, list) in props {
                if let Some((ct, it)) = list {
                    let k = read(ct, &mut at)? as usize;
                    let ids: Vec<u32> = (0..k).map(|_| read(it, &mut at).map(|x| x as u32)).collect::<Result<_, _>>()?;
                    if name == "face" && (pname == "vertex_indices" || pname == "vertex_index") {
                        for j in 1..ids.len().saturating_sub(1) {
                            mesh.idx.extend([ids[0], ids[j], ids[j + 1]]);
                        }
                    }
                    continue;
                }
                let x = read(t, &mut at)? as f32;
                let scale = if matches!(t.as_str(), "uchar" | "uint8") { 1.0 / 255.0 } else { 1.0 };
                match pname.as_str() {
                    "x" => v[0] = x,
                    "y" => v[1] = x,
                    "z" => v[2] = x,
                    "nx" => (n[0], has_n) = (x, true),
                    "ny" => n[1] = x,
                    "nz" => n[2] = x,
                    "red" | "r" => c[0] = x * scale,
                    "green" | "g" => c[1] = x * scale,
                    "blue" | "b" => c[2] = x * scale,
                    _ => {}
                }
            }
            if name == "vertex" {
                mesh.pos.push(v);
                if has_n {
                    mesh.nrm.push(n);
                }
                if c[0] >= 0.0 {
                    colours.push(c);
                }
            }
        }
    }
    if mesh.pos.is_empty() {
        return Err("no vertices in this PLY".into());
    }
    if mesh.idx.is_empty() {
        return Err("this PLY has points but no faces (point clouds are not supported)".into());
    }
    if mesh.idx.iter().any(|&i| i as usize >= mesh.pos.len()) {
        return Err("this PLY has a face that names a missing vertex".into());
    }
    let mut mat = Material::default();
    if colours.len() == mesh.pos.len() {
        let k = 1.0 / colours.len() as f32;
        let avg = colours.iter().fold([0.0f32; 3], |a, c| [a[0] + c[0] * k, a[1] + c[1] * k, a[2] + c[2] * k]);
        mat.base = [avg[0], avg[1], avg[2], 1.0];
        mat.name = "vertex colour (average)".into();
    }
    Ok(Model { meshes: vec![mesh], materials: vec![mat], ..Model::default() })
}

pub fn three_mf(data: &[u8]) -> Result<Model, String> {
    let files = crate::engine::lottie::unzip(data)?;
    let (_, xml) = files.iter().find(|(k, _)| k.to_ascii_lowercase().ends_with(".model")).ok_or("no 3D model part in this 3MF")?;
    let root = crate::engine::xmldoc::parse(&String::from_utf8_lossy(xml))?;
    let local = |n: &str| n.rsplit(':').next().unwrap_or(n).to_string();
    let mut model = Model::default();
    let mut colours: Vec<[f32; 4]> = vec![];
    fn walk<'a>(e: &'a crate::engine::xmldoc::El, out: &mut Vec<&'a crate::engine::xmldoc::El>) {
        out.push(e);
        for c in e.children() {
            walk(c, out);
        }
    }
    let mut all = vec![];
    walk(&root, &mut all);
    for e in &all {
        if (local(&e.name) == "base" || local(&e.name) == "color")
            && let Some(c) = e.attr("displaycolor").or_else(|| e.attr("color")).and_then(hex)
        {
            colours.push(c);
        }
    }
    for e in all.iter().filter(|e| local(&e.name) == "mesh") {
        let mut mesh = Mesh::default();
        for part in e.children() {
            match local(&part.name).as_str() {
                "vertices" => {
                    for v in part.children() {
                        let g = |k: &str| v.attr(k).and_then(|x| x.parse::<f32>().ok()).unwrap_or(0.0);
                        mesh.pos.push([g("x"), g("y"), g("z")]);
                    }
                }
                "triangles" => {
                    for t in part.children() {
                        let g = |k: &str| t.attr(k).and_then(|x| x.parse::<u32>().ok());
                        if let (Some(a), Some(b), Some(c)) = (g("v1"), g("v2"), g("v3")) {
                            mesh.idx.extend([a, b, c]);
                        }
                    }
                }
                _ => {}
            }
        }
        if mesh.idx.iter().any(|&i| i as usize >= mesh.pos.len()) {
            return Err("this 3MF has a triangle that names a missing vertex".into());
        }
        if !mesh.idx.is_empty() {
            model.meshes.push(mesh);
        }
    }
    if model.meshes.is_empty() {
        return Err("no meshes in this 3MF".into());
    }
    if let Some(c) = colours.first() {
        model.materials.push(Material { base: *c, name: "3MF colour".into(), ..Material::default() });
    }
    Ok(model)
}

pub fn z_up_to_y_up(mut m: Model) -> Model {
    for mesh in &mut m.meshes {
        for p in mesh.pos.iter_mut().chain(mesh.nrm.iter_mut()) {
            *p = [p[0], p[2], -p[1]];
        }
    }
    m
}

fn hex(s: &str) -> Option<[f32; 4]> {
    let h = s.trim().trim_start_matches('#');
    let p = |i: usize| u8::from_str_radix(h.get(i..i + 2)?, 16).ok().map(|x| x as f32 / 255.0);
    Some([p(0)?, p(2)?, p(4)?, if h.len() >= 8 { p(6)? } else { 1.0 }])
}
