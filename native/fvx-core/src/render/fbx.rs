use std::path::Path;
use std::sync::Arc;

use super::image::Img;
use super::model3d::{Material, Mesh, Model};

fn texture(raw: &fsh_io::RawScene, uri: &str, base: &Path) -> Option<Arc<Img>> {
    let img = match uri.strip_prefix(fsh_io::EMBEDDED_PREFIX).and_then(|i| i.parse::<usize>().ok()) {
        Some(i) => image::load_from_memory(&raw.images.get(i)?.bytes).ok()?,
        None => {
            let p = Path::new(uri);
            let found = [base.join(uri), base.join(p.file_name()?), p.to_path_buf()].into_iter().find(|c| c.is_file())?;
            image::open(found).ok()?
        }
    }
    .to_rgba8();
    Some(Arc::new(Img::from_rgba8(img.width() as usize, img.height() as usize, img.as_raw(), false)))
}

pub fn load(path: &str, data: &[u8]) -> Result<Model, String> {
    let p = Path::new(path);
    let name = p.file_stem().and_then(|s| s.to_str()).unwrap_or("model");
    let raw = fsh_io::read_fbx(data, name, &fsh_io::Siblings::of(p), &fsh_io::Watch::new()).map_err(|e| format!("{path}: {e}"))?;
    from_raw(path, raw)
}

pub fn from_raw(path: &str, raw: fsh_io::RawScene) -> Result<Model, String> {
    let base = Path::new(path).parent().map(Path::to_path_buf).unwrap_or_default();
    let materials: Vec<Material> = raw
        .materials
        .iter()
        .map(|m| {
            let tex = m.textures.iter().filter_map(|t| raw.textures.get(*t)).find(|t| matches!(t.role, fsh_scene::TextureRole::BaseColour)).and_then(|t| texture(&raw, &t.uri, &base));
            Material { name: m.name.clone(), base: [m.base_colour[0], m.base_colour[1], m.base_colour[2], m.opacity], texture: tex, metallic: m.metallic, roughness: m.roughness, emissive: m.emissive, double_sided: m.double_sided }
        })
        .collect();
    let mut world = Vec::with_capacity(raw.nodes.len());
    for n in &raw.nodes {
        let w = match n.parent.and_then(|i| world.get(i).copied()) {
            Some(pw) => pw * n.transform,
            None => n.transform,
        };
        world.push(w);
    }
    let fallback = materials.len();
    let mut meshes = vec![];
    for (ni, n) in raw.nodes.iter().enumerate() {
        let w = world[ni];
        let nm = w.inverse().map(|i| i.transpose()).unwrap_or(w);
        for &mi in &n.meshes {
            let Some(src) = raw.meshes.get(mi) else { continue };
            let (src, extra) = match src.instance_of {
                Some((orig, m)) => (raw.meshes.get(orig).unwrap_or(src), Some(m)),
                None => (src, None),
            };
            let (w, nm) = match extra {
                Some(m) => {
                    let wm = w * m;
                    (wm, wm.inverse().map(|i| i.transpose()).unwrap_or(wm))
                }
                None => (w, nm),
            };
            if src.indices.len() < 3 {
                continue;
            }
            let pos: Vec<[f32; 3]> = src.positions.iter().map(|v| w.transform_point(*v)).map(|v| [v.x, v.y, v.z]).collect();
            let nrm: Vec<[f32; 3]> = src
                .normals
                .iter()
                .map(|v| {
                    let r = nm.transform_vector(*v);
                    let l = (r.x * r.x + r.y * r.y + r.z * r.z).sqrt().max(1e-12);
                    [r.x / l, r.y / l, r.z / l]
                })
                .collect();
            let uv: Vec<[f32; 2]> = src.uvs.first().map(|set| set.iter().map(|t| [t.x, 1.0 - t.y]).collect()).unwrap_or_default();
            let material = raw_material(src, &raw).unwrap_or(fallback);
            meshes.push(Mesh { pos, nrm, uv, idx: src.indices.clone(), material });
        }
    }
    if meshes.is_empty() {
        return Err(format!("{path} has no meshes"));
    }
    let mut materials = materials;
    if meshes.iter().any(|m| m.material == fallback) {
        materials.push(Material::default());
    }
    let model = Model { meshes, materials, bounds: [0.0; 6], cameras: vec![], lights: vec![], fit: 1.0 };
    Ok(match raw.up_axis {
        Some(fsh_io::UpAxis::Z) => super::meshio::z_up_to_y_up(model),
        _ => model,
    })
}

fn raw_material(m: &fsh_io::RawMesh, raw: &fsh_io::RawScene) -> Option<usize> {
    m.material.filter(|i| *i < raw.materials.len())
}
