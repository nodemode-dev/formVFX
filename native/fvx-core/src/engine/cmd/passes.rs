use std::path::Path;

use serde_json::{Value as Json, json};

use crate::engine::{Engine, Res, pb, pf, ps};
use crate::model::prop::{GroupKind, Node, Ui, p as p_};
use crate::model::{ItemKind, Value};
use crate::render::comp::{RenderOpts, Renderer};
use crate::render::{exr, meshgraph, passes};

fn frame_path(pattern: &str, frame: i64) -> String {
    if let Some(start) = pattern.find('#') {
        let n = pattern[start..].chars().take_while(|c| *c == '#').count();
        return format!("{}{:0width$}{}", &pattern[..start], frame, &pattern[start + n..], width = n);
    }
    pattern.to_string()
}

pub fn render_aov(e: &mut Engine, p: &Json) -> Res {
    let cid = e.comp_id(p.get("comp"))?;
    let out = ps(p, "output").or_else(|| ps(p, "path")).ok_or("pass `output`: an .exr path (use #### for a frame number when rendering several frames)")?.to_string();
    let which = passes::wanted(p.get("aovs"))?;
    let comp = e.project.comp(cid).ok_or("no composition")?;
    let fps = comp.frame_rate.max(1.0);
    let frames: Vec<f64> = match p.get("frames").and_then(Json::as_array) {
        Some(r) if r.len() == 2 => {
            let (a, b) = (r[0].as_f64().unwrap_or(0.0), r[1].as_f64().unwrap_or(0.0));
            if b < a {
                return Err("frames is [first, last] in composition frames".into());
            }
            ((a.round() as i64)..=(b.round() as i64)).map(|f| f as f64 / fps).collect()
        }
        _ => vec![pf(p, "time").unwrap_or_else(|| e.time_of(cid))],
    };
    if frames.len() > 1 && !out.contains('#') {
        return Err("several frames need #### in `output` for the frame number".into());
    }
    let scale = pf(p, "scale").unwrap_or(1.0).clamp(0.05, 4.0);
    let beauty = pb(p, "beauty").unwrap_or(true);
    let r = Renderer::new(&e.project, &e.media, RenderOpts { scale, guides: false, motion_blur: false, ..RenderOpts::default() });
    let lin = r.pipe.scene_linear();
    let mut written = vec![];
    let mut objects = json!([]);
    for t in frames {
        let mut px = r.passes(cid, t).ok_or("the composition could not be rendered")?;
        let mut img = beauty.then(|| r.comp_frame(cid, t));
        if which.iter().any(|w| w == "motion") && px.needs_flow() {
            let a = std::sync::Arc::new(img.clone().unwrap_or_else(|| r.comp_frame(cid, t)));
            let b = std::sync::Arc::new(r.comp_frame(cid, t + 1.0 / fps));
            if a.w == b.w && a.h == b.h {
                let flow = crate::render::vision::flow_cached(&a, &b);
                px.fill_motion(|x, y| flow.at(x, y));
            }
        }
        if let (Some(pr), Some(i)) = (lin.as_ref(), img.as_mut()) {
            pr.apply_img(i);
        }
        let (planes, attrs) = passes::planes(&px, img.as_ref(), &which);
        let path = frame_path(&out, (t * fps).round() as i64);
        if let Some(dir) = Path::new(&path).parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        exr::write_planes(&path, px.w, px.h, &planes, &attrs)?;
        objects = json!(px.names.iter().enumerate().map(|(i, n)| json!({"id": i + 1, "layer": px.ids[i], "name": n})).collect::<Vec<_>>());
        written.push(json!({"path": path, "width": px.w, "height": px.h, "planes": planes.iter().map(|x| x.0.clone()).collect::<Vec<_>>()}));
    }
    Ok(json!({"files": written, "passes": which, "objects": objects}))
}

pub fn aov_list(e: &mut Engine, p: &Json) -> Res {
    let cid = e.comp_id(p.get("comp"))?;
    let comp = e.project.comp(cid).ok_or("no composition")?;
    let t = e.time_of(cid);
    let mut footage = vec![];
    for l in &comp.layers {
        let Some(item) = l.source.and_then(|s| e.project.item(s)) else { continue };
        let ItemKind::Footage(f) = &item.kind else { continue };
        let ev = crate::eval::Eval::new(&e.project, cid, comp, t);
        if let Some(a) = e.media.aux(f, ev.source_time(l)) {
            let crypto: Vec<Json> = crate::effects::auxfx::crypto_layers(&a).iter().map(|c| json!({"name": c.name, "objects": c.manifest.iter().map(|m| m.0.clone()).collect::<Vec<_>>()})).collect();
            footage.push(json!({"layer": l.id, "name": l.name, "planes": a.names(), "cryptomatte": crypto}));
        }
    }
    Ok(json!({
        "render": [
            {"pass": "depth", "planes": ["Z"], "about": "camera-space depth of the frontmost 3D surface; 1e10 where nothing is"},
            {"pass": "normal", "planes": ["N.X", "N.Y", "N.Z"], "about": "camera-space normals worked out from the depth"},
            {"pass": "motion", "planes": ["motion.X", "motion.Y"], "about": "pixels moved to the next frame; exact for 2D layers and 3D cards, optical flow for models"},
            {"pass": "objectId", "planes": ["objectId", "coverage"], "about": "the frontmost layer's number and how much of the pixel it covers (formvfx/objectIds names them)"},
            {"pass": "cryptomatte", "planes": ["CryptoObject00.RGBA", "CryptoObject01.RGBA", "CryptoObject02.RGBA"], "about": "six ranked layer IDs and coverages with a manifest of layer names"}
        ],
        "footage": footage
    }))
}

pub fn layer_aov(e: &mut Engine, p: &Json) -> Res {
    let (cid, lid) = e.layer_param(p)?;
    let aov = ps(p, "aov").ok_or("pass `aov`: depth, objectId, uv, normal, coverage, motion or a Cryptomatte object name in `object`")?.to_ascii_lowercase();
    let comp = e.project.comp(cid).ok_or("no composition")?;
    let l = comp.layer(lid).ok_or("no layer")?;
    let Some(ItemKind::Footage(f)) = l.source.and_then(|s| e.project.item(s)).map(|i| &i.kind) else { return Err(format!("{} is not EXR footage", l.name)) };
    let ev = crate::eval::Eval::new(&e.project, cid, comp, e.time_of(cid));
    let a = e.media.aux(f, ev.source_time(l)).ok_or_else(|| format!("{} has no passes (it is not a multi-channel EXR)", l.name))?;
    let (effect, params) = match aov.as_str() {
        "depth" | "z" => ("fx.3d.channelExtract", json!({"channel": 0})),
        "objectid" | "id" => ("fx.3d.channelExtract", json!({"channel": 1})),
        "uv" => ("fx.3d.channelExtract", json!({"channel": 2})),
        "normal" | "normals" => ("fx.3d.channelExtract", json!({"channel": 3})),
        "coverage" => ("fx.3d.channelExtract", json!({"channel": 4})),
        "motion" => ("fx.blur.vectorBlur", json!({"output": 2})),
        "cryptomatte" | "object" => {
            let name = ps(p, "object").ok_or("pass `object`: a name from the Cryptomatte manifest (comp.aovList lists them)")?;
            let layers = crate::effects::auxfx::crypto_layers(&a);
            if !layers.iter().any(|c| c.manifest.iter().any(|m| m.0 == name)) {
                return Err(format!("no object `{name}` in the Cryptomatte manifest ({})", layers.iter().flat_map(|c| c.manifest.iter().map(|m| m.0.clone())).collect::<Vec<_>>().join(", ")));
            }
            ("fx.3d.cryptomatte", json!({"selection": name, "matteOnly": pb(p, "matteOnly").unwrap_or(false)}))
        }
        o => return Err(format!("`{o}` is not a pass (depth, objectId, uv, normal, coverage, motion, cryptomatte)")),
    };
    let r = super::effect::apply(e, &json!({"comp": cid, "layers": [lid], "effect": effect}))?;
    let uid = r["applied"][0]["uid"].as_u64().ok_or("the effect was not applied")?;
    let l = e.layer_mut(cid, lid)?;
    let g = l.props.sub_mut("effects").and_then(|fx| fx.groups_mut().find(|g| g.uid == uid)).ok_or("the effect is gone")?;
    for (k, v) in params.as_object().cloned().unwrap_or_default() {
        g.for_each_prop_mut(&mut |pr| {
            if pr.id == k
                && let Ok(nv) = crate::effects::recipe::coerce(&pr.value, &pr.ui, &v)
            {
                pr.value = nv;
            }
        });
    }
    e.set_label(format!("Show {aov} Pass"));
    Ok(json!({"layer": lid, "effect": r["effect"], "uid": uid, "pass": aov}))
}

pub fn set_mesh_graph(e: &mut Engine, p: &Json) -> Res {
    let (cid, ids) = e.layers_param(p)?;
    if ids.is_empty() {
        return Err("select a 3D model or primitive layer, or pass `layer`".into());
    }
    let nodes = p.get("nodes").and_then(Json::as_array).cloned().ok_or("pass `nodes`: [{op, ...}] (mesh.nodeKinds lists them); [] removes the mesh recipe")?;
    let probs = meshgraph::validate(&nodes);
    if !probs.is_empty() {
        return Err(format!("nothing was changed: {}", probs.join("; ")));
    }
    let text = serde_json::to_string(&nodes).unwrap_or_else(|_| "[]".into());
    for lid in &ids {
        let l = e.layer_ref(cid, *lid)?;
        if !(l.is_model() || l.props.sub("geometry").is_some()) {
            return Err(format!("{} is not a 3D model or primitive layer", l.name));
        }
    }
    for lid in &ids {
        let has = e.layer_ref(cid, *lid)?.props.sub(meshgraph::GROUP).is_some();
        if !has {
            let g = {
                let pj = e.proj();
                let mut ids_ = pj.ids();
                let children = vec![p_(ids_.prop(meshgraph::PROP, "Mesh Graph", Value::Str(String::new()), Ui::Text).fixed())];
                ids_.group(meshgraph::GROUP, "Mesh Recipe", GroupKind::Plain, children)
            };
            e.layer_mut(cid, *lid)?.props.children.push(Node::Group(g));
        }
        let l = e.layer_mut(cid, *lid)?;
        if let Some(pr) = l.props.sub_mut(meshgraph::GROUP).and_then(|g| g.get_mut(meshgraph::PROP)) {
            pr.value = Value::Str(text.clone());
        }
    }
    e.set_label(if nodes.is_empty() { "Remove Mesh Recipe" } else { "Mesh Recipe" });
    Ok(json!({"layers": ids, "nodes": nodes.len()}))
}

pub fn mesh_graph(e: &mut Engine, p: &Json) -> Res {
    let (cid, lid) = e.layer_param(p)?;
    let l = e.layer_ref(cid, lid)?;
    Ok(json!({"layer": lid, "nodes": meshgraph::graph_of(l).unwrap_or_default()}))
}

fn renders_comp(project: &crate::model::Project, a: u64, b: u64, depth: u32) -> bool {
    if a == b {
        return true;
    }
    if depth > 32 {
        return false;
    }
    let Some(c) = project.comp(a) else { return false };
    c.layers.iter().any(|l| {
        let via_source = l.source.and_then(|s| project.comp(s).map(|_| s)).is_some_and(|s| renders_comp(project, s, b, depth + 1));
        let via_texture = crate::render::comp::comp_texture(l).is_some_and(|(t, _)| renders_comp(project, t, b, depth + 1));
        via_source || via_texture
    })
}

pub fn assign_composition(e: &mut Engine, p: &Json) -> Res {
    let (cid, ids) = e.layers_param(p)?;
    if ids.is_empty() {
        return Err("select a 3D model, primitive or extruded layer, or pass `layer`".into());
    }
    let slot = ps(p, "slot").unwrap_or("baseColor");
    if slot != "baseColor" && slot != "emission" {
        return Err("slot is baseColor (lit by the scene) or emission (shows the composition as it is)".into());
    }
    let tex = match p.get("source") {
        None | Some(Json::Null) => None,
        Some(v) => Some(e.comp_id(Some(v))?),
    };
    if let Some(t) = tex
        && renders_comp(&e.project, t, cid, 0)
    {
        let name = e.project.item(t).map(|i| i.name.clone()).unwrap_or_default();
        return Err(format!("{name} shows this composition, so using it as a texture here would make a loop"));
    }
    for lid in &ids {
        let l = e.layer_ref(cid, *lid)?;
        let ev = crate::eval::Eval::new(&e.project, cid, e.project.comp(cid).ok_or("no composition")?, e.time_of(cid));
        if !crate::render::mesh::as_mesh(&ev, l) {
            return Err(format!("{} is not a 3D model, primitive or extruded layer", l.name));
        }
    }
    let text = tex.map(|t| json!({"comp": t, "slot": slot}).to_string()).unwrap_or_default();
    for lid in &ids {
        let has = e.layer_ref(cid, *lid)?.props.sub(crate::render::comp::COMP_TEXTURE).is_some();
        if !has {
            let g = {
                let pj = e.proj();
                let mut ids_ = pj.ids();
                let children = vec![p_(ids_.prop("assignment", "Composition Texture", Value::Str(String::new()), Ui::Text).fixed())];
                ids_.group(crate::render::comp::COMP_TEXTURE, "Composition Texture", GroupKind::Plain, children)
            };
            e.layer_mut(cid, *lid)?.props.children.push(Node::Group(g));
        }
        let l = e.layer_mut(cid, *lid)?;
        if let Some(pr) = l.props.sub_mut(crate::render::comp::COMP_TEXTURE).and_then(|g| g.get_mut("assignment")) {
            pr.value = Value::Str(text.clone());
        }
    }
    e.set_label(if tex.is_some() { "Assign Composition" } else { "Remove Composition Texture" });
    Ok(json!({"layers": ids, "comp": tex, "slot": slot}))
}

pub fn quality3d(e: &mut Engine, p: &Json) -> Res {
    let cid = e.comp_id(p.get("comp"))?;
    let q = {
        let c = e.proj().comp_mut(cid).ok_or("no composition")?;
        if let Some(t) = ps(p, "tier") {
            if !["draft", "preview", "final"].contains(&t) {
                return Err("tier is draft, preview or final".into());
            }
            c.quality3d.tier = t.to_string();
            if t != "draft" {
                c.renderer = "advanced3d".into();
            }
        }
        if let Some(n) = p.get("samples").and_then(Json::as_u64) {
            c.quality3d.samples = n.min(65_536) as u32;
        }
        if let Some(n) = p.get("bounces").and_then(Json::as_u64) {
            c.quality3d.bounces = n.clamp(1, 32) as u32;
        }
        if let Some(b) = pb(p, "denoise") {
            c.quality3d.denoise = b;
        }
        c.quality3d.clone()
    };
    e.set_label("3D Render Quality");
    let error = crate::render::comp::pt_error().lock().take();
    Ok(json!({"comp": cid, "tier": q.tier, "samples": q.samples, "previewSamples": q.samples_for(false), "finalSamples": q.samples_for(true), "bounces": q.bounces, "denoise": q.denoise, "lastError": error}))
}

pub fn mesh_kinds(_: &mut Engine, _: &Json) -> Res {
    Ok(json!({"nodes": meshgraph::kinds_json(), "note": "Mesh nodes run in order on the layer's own mesh (a model or primitive), in layer space, before the layer's transform."}))
}
