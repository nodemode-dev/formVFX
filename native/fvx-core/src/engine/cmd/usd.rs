use std::path::Path;

use serde_json::{Value as Json, json};

use crate::engine::{Engine, Res, pb, ps};
use crate::model::prop::{GroupKind, Node, Ui, p as p_};
use crate::model::{ItemKind, Value};
use crate::render::mesh::STAGE_GROUP;
use crate::render::usdstage::{self, Opts};

fn opts_of(p: &Json) -> Opts {
    let variants = p.get("variants").and_then(Json::as_object).map(|m| m.iter().filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string()))).collect()).unwrap_or_default();
    let hidden = p.get("hidden").and_then(Json::as_array).map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect()).unwrap_or_default();
    Opts { variants, hidden }
}

fn stage_path(e: &Engine, cid: u64, lid: u64) -> Result<String, String> {
    let l = e.layer_ref(cid, lid)?;
    match l.source.and_then(|s| e.project.item(s)).map(|i| &i.kind) {
        Some(ItemKind::Footage(f)) if usdstage::EXT.iter().any(|x| f.path.to_ascii_lowercase().ends_with(&format!(".{x}"))) => Ok(f.path.clone()),
        _ => Err(format!("{} is not a USD stage layer", l.name)),
    }
}

fn set_opts(e: &mut Engine, cid: u64, lid: u64, opts: &Opts) -> Result<(), String> {
    let has = e.layer_ref(cid, lid)?.props.sub(STAGE_GROUP).is_some();
    if !has {
        let g = {
            let pj = e.proj();
            let mut ids = pj.ids();
            let children = vec![p_(ids.prop("options", "Stage Options", Value::Str(String::new()), Ui::Text).fixed())];
            ids.group(STAGE_GROUP, "USD Stage", GroupKind::Plain, children)
        };
        e.layer_mut(cid, lid)?.props.children.push(Node::Group(g));
    }
    let text = if opts.variants.is_empty() && opts.hidden.is_empty() { String::new() } else { opts.to_json().to_string() };
    let l = e.layer_mut(cid, lid)?;
    if let Some(pr) = l.props.sub_mut(STAGE_GROUP).and_then(|g| g.get_mut("options")) {
        pr.value = Value::Str(text);
    }
    Ok(())
}

fn current_opts(e: &Engine, cid: u64, lid: u64) -> Result<Opts, String> {
    Ok(Opts::parse(&crate::render::mesh::stage_opts(e.layer_ref(cid, lid)?)))
}

fn describe(path: &str, opts: &Opts) -> Result<Json, String> {
    let cx = usdstage::compose(Path::new(path), opts)?;
    let (found, tree) = usdstage::scan(&cx);
    Ok(json!({
        "prims": tree,
        "variantSets": cx.variant_sets.iter().map(|(n, c, s)| json!({"set": n, "choices": c, "selected": s})).collect::<Vec<_>>(),
        "cameras": found.iter().filter(|f| f.kind == "Camera").map(|f| f.path.clone()).collect::<Vec<_>>(),
        "lights": found.iter().filter(|f| f.kind != "Camera").map(|f| json!({"path": f.path, "type": f.kind})).collect::<Vec<_>>(),
        "notes": cx.notes,
    }))
}

pub fn prims(e: &mut Engine, p: &Json) -> Res {
    let (path, opts) = match ps(p, "path") {
        Some(path) => (path.to_string(), opts_of(p)),
        None => {
            let (cid, lid) = e.layer_param(p)?;
            (stage_path(e, cid, lid)?, current_opts(e, cid, lid)?)
        }
    };
    describe(&path, &opts)
}

pub fn import(e: &mut Engine, p: &Json) -> Res {
    let path = ps(p, "path").ok_or("pass `path`: a .usd, .usda, .usdc or .usdz file")?.to_string();
    if !usdstage::EXT.iter().any(|x| path.to_ascii_lowercase().ends_with(&format!(".{x}"))) {
        return Err("a USD stage is a .usd, .usda, .usdc or .usdz file".into());
    }
    let cid = e.comp_id(p.get("comp"))?;
    let opts = opts_of(p);
    let cx = usdstage::compose(Path::new(&path), &opts)?;
    let (found, tree) = usdstage::scan(&cx);
    let model = usdstage::load(&path, &opts)?.finish();
    let r = super::three::new_model(e, &json!({"comp": cid, "path": path, "name": ps(p, "name").unwrap_or_else(|| Path::new(&path).file_stem().and_then(|s| s.to_str()).unwrap_or("Stage"))}))?;
    let lid = r["layer"].as_u64().ok_or("the stage layer was not made")?;
    super::layer::set_switch(e, &json!({"comp": cid, "layers": [lid], "switch": "threeD", "value": true}))?;
    if !opts.variants.is_empty() || !opts.hidden.is_empty() {
        set_opts(e, cid, lid, &opts)?;
    } else {
        set_opts(e, cid, lid, &Opts::default())?;
    }
    let (cw, ch) = e.project.comp(cid).map(|c| (c.width as f64, c.height as f64)).ok_or("no composition")?;
    let anchor = [cw / 2.0, ch / 2.0, 0.0];
    let m = model.to_layer();
    let place = |q: fsh_core::Vec3| -> [f64; 3] {
        let v = m.apply([q.x as f64, q.y as f64, q.z as f64]);
        [anchor[0] + v[0], anchor[1] + v[1], anchor[2] + v[2]]
    };
    let mut made = vec![];
    if pb(p, "cameras").unwrap_or(true) {
        for f in found.iter().filter(|f| f.kind == "Camera") {
            let eye = f.world.transform_point(fsh_core::Vec3::new(0.0, 0.0, 0.0));
            let ahead = f.world.transform_point(fsh_core::Vec3::new(0.0, 0.0, -1.0));
            let (pe, pa) = (place(eye), place(ahead));
            let d = [pa[0] - pe[0], pa[1] - pe[1], pa[2] - pe[2]];
            let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt().max(1e-9);
            let dist = ((pe[0] - anchor[0]).powi(2) + (pe[1] - anchor[1]).powi(2) + (pe[2] - anchor[2]).powi(2)).sqrt().max(100.0);
            let poi = [pe[0] + d[0] / len * dist, pe[1] + d[1] / len * dist, pe[2] + d[2] / len * dist];
            let focal = usdstage::prim_num(&f.prim, "focalLength", 50.0);
            let aperture = usdstage::prim_num(&f.prim, "horizontalAperture", 20.955).max(0.01);
            let zoom = focal / aperture * cw;
            let name = f.path.rsplit('/').next().unwrap_or("Camera").to_string();
            let c = super::layer::new_camera(e, &json!({"comp": cid, "name": name, "zoom": zoom, "type": "twoNode"}))?;
            let cl = c["layer"].as_u64().ok_or("no camera layer")?;
            super::prop::set(e, &json!({"comp": cid, "layer": cl, "path": "transform/position", "value": pe}))?;
            super::prop::set(e, &json!({"comp": cid, "layer": cl, "path": "transform/pointOfInterest", "value": poi}))?;
            made.push(json!({"layer": cl, "prim": f.path, "kind": "camera"}));
        }
    }
    if pb(p, "lights").unwrap_or(true) {
        for f in found.iter().filter(|f| f.kind != "Camera") {
            let kind = match f.kind.as_str() {
                "DistantLight" => "Parallel",
                "DomeLight" => "Ambient",
                "SphereLight" | "RectLight" | "DiskLight" | "CylinderLight" | "PortalLight" => "Point",
                _ => continue,
            };
            let c = usdstage::prim_colour(&f.prim);
            let intensity = usdstage::prim_num(&f.prim, "inputs:intensity", usdstage::prim_num(&f.prim, "intensity", 1.0)) * 2f64.powf(usdstage::prim_num(&f.prim, "inputs:exposure", 0.0));
            let pct = if kind == "Ambient" { (intensity * 30.0).clamp(1.0, 400.0) } else { (intensity * 100.0).clamp(1.0, 400.0) };
            let name = f.path.rsplit('/').next().unwrap_or("Light").to_string();
            let hex = format!("#{:02x}{:02x}{:02x}", (c[0].clamp(0.0, 1.0) * 255.0) as u8, (c[1].clamp(0.0, 1.0) * 255.0) as u8, (c[2].clamp(0.0, 1.0) * 255.0) as u8);
            let r = super::layer::new_light(e, &json!({"comp": cid, "kind": kind, "name": name, "color": hex, "intensity": pct}))?;
            let ll = r["layer"].as_u64().ok_or("no light layer")?;
            if kind != "Ambient" {
                let at = place(f.world.transform_point(fsh_core::Vec3::new(0.0, 0.0, 0.0)));
                let to = place(f.world.transform_point(fsh_core::Vec3::new(0.0, 0.0, -1.0)));
                let dir = [to[0] - at[0], to[1] - at[1], to[2] - at[2]];
                let len = (dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2]).sqrt().max(1e-9);
                let pos = if kind == "Parallel" { [anchor[0] - dir[0] / len * 1000.0, anchor[1] - dir[1] / len * 1000.0, anchor[2] - dir[2] / len * 1000.0] } else { at };
                super::prop::set(e, &json!({"comp": cid, "layer": ll, "path": "transform/position", "value": pos}))?;
                let _ = super::prop::set(e, &json!({"comp": cid, "layer": ll, "path": "transform/pointOfInterest", "value": [pos[0] + dir[0] / len * 500.0, pos[1] + dir[1] / len * 500.0, pos[2] + dir[2] / len * 500.0]}));
            }
            made.push(json!({"layer": ll, "prim": f.path, "kind": kind}));
        }
    }
    e.set_label("Import USD Stage");
    Ok(json!({"layer": lid, "item": r["item"], "prims": tree.len(), "made": made, "variantSets": cx.variant_sets.iter().map(|(n, c, s)| json!({"set": n, "choices": c, "selected": s})).collect::<Vec<_>>(), "notes": cx.notes}))
}

pub fn variant(e: &mut Engine, p: &Json) -> Res {
    let (cid, lid) = e.layer_param(p)?;
    let path = stage_path(e, cid, lid)?;
    let set = ps(p, "set").ok_or("pass `set` (stage.prims lists the variant sets)")?.to_string();
    let mut opts = current_opts(e, cid, lid)?;
    let cx = usdstage::compose(Path::new(&path), &opts)?;
    let Some((_, choices, _)) = cx.variant_sets.iter().find(|v| v.0 == set) else {
        return Err(format!("the stage has no variant set `{set}` ({})", cx.variant_sets.iter().map(|v| v.0.clone()).collect::<Vec<_>>().join(", ")));
    };
    opts.variants.retain(|v| v.0 != set);
    match ps(p, "choice") {
        Some(c) if choices.iter().any(|x| x == c) => opts.variants.push((set.clone(), c.to_string())),
        Some(c) => return Err(format!("`{c}` is not a choice of {set} ({})", choices.join(", "))),
        None => {}
    }
    set_opts(e, cid, lid, &opts)?;
    e.set_label("Set Variant");
    Ok(json!({"layer": lid, "variants": opts.to_json()["variants"]}))
}

pub fn prim(e: &mut Engine, p: &Json) -> Res {
    let (cid, lid) = e.layer_param(p)?;
    stage_path(e, cid, lid)?;
    let prim = ps(p, "prim").or_else(|| ps(p, "primPath")).ok_or("pass `prim`: a prim path from stage.prims")?.to_string();
    let mut opts = current_opts(e, cid, lid)?;
    opts.hidden.retain(|h| *h != prim);
    if !pb(p, "visible").unwrap_or(true) {
        opts.hidden.push(prim.clone());
    }
    set_opts(e, cid, lid, &opts)?;
    e.set_label("Prim Visibility");
    Ok(json!({"layer": lid, "hidden": opts.hidden}))
}
