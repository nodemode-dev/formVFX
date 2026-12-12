use serde_json::{Value as Json, json};

use crate::engine::{Engine, Res, ps};
use crate::model::{AnchorEdge, AnchorScale, AspectVariant, FrameAnchor, VariantOverride};

const PRESETS: &[(&str, u32, u32)] = &[("16:9", 1920, 1080), ("9:16", 1080, 1920), ("1:1", 1080, 1080), ("4:5", 1080, 1350), ("4:3", 1440, 1080)];

fn edge(s: &str, horizontal: bool) -> Result<Option<AnchorEdge>, String> {
    Ok(Some(match (s, horizontal) {
        ("none" | "off", _) => return Ok(None),
        ("left", true) | ("top", false) | ("start", _) => AnchorEdge::Start,
        ("center" | "centre" | "middle", _) => AnchorEdge::Center,
        ("right", true) | ("bottom", false) | ("end", _) => AnchorEdge::End,
        ("relative", _) => AnchorEdge::Relative,
        _ => return Err(format!("`{s}` is not one of {}", if horizontal { "left, center, right, relative, none" } else { "top, center, bottom, relative, none" })),
    }))
}

fn edge_name(e: AnchorEdge, horizontal: bool) -> &'static str {
    match (e, horizontal) {
        (AnchorEdge::Start, true) => "left",
        (AnchorEdge::Start, false) => "top",
        (AnchorEdge::End, true) => "right",
        (AnchorEdge::End, false) => "bottom",
        (AnchorEdge::Center, _) => "center",
        (AnchorEdge::Relative, _) => "relative",
    }
}

pub fn anchor_json(a: &FrameAnchor) -> Json {
    let scale = match a.scale_with {
        AnchorScale::None => "none",
        AnchorScale::Width => "width",
        AnchorScale::Height => "height",
        AnchorScale::Fit => "fit",
        AnchorScale::Fill => "fill",
    };
    json!({"horizontal": edge_name(a.horizontal, true), "vertical": edge_name(a.vertical, false), "margin": a.margin, "scaleWith": scale, "designSize": a.design})
}

pub fn anchor_to_frame(e: &mut Engine, p: &Json) -> Res {
    let (cid, lids) = e.layers_param(p)?;
    let c = e.project.comp(cid).ok_or("no composition")?;
    let design = [c.width as f64, c.height as f64];
    let h = edge(ps(p, "horizontal").unwrap_or("relative"), true)?;
    let v = edge(ps(p, "vertical").unwrap_or("relative"), false)?;
    let margin = match p.get("margin") {
        Some(Json::Array(a)) => [a.first().and_then(Json::as_f64).unwrap_or(0.0), a.get(1).and_then(Json::as_f64).unwrap_or(0.0)],
        Some(m) => [m.as_f64().unwrap_or(0.0); 2],
        None => [0.0; 2],
    };
    let scale_with = match ps(p, "scaleWith").unwrap_or("none") {
        "none" => AnchorScale::None,
        "width" => AnchorScale::Width,
        "height" => AnchorScale::Height,
        "fit" => AnchorScale::Fit,
        "fill" => AnchorScale::Fill,
        s => return Err(format!("scaleWith `{s}` is not one of none, width, height, fit, fill")),
    };
    let anchor = match (h, v) {
        (None, _) | (_, None) => None,
        (Some(horizontal), Some(vertical)) => Some(FrameAnchor { horizontal, vertical, margin, scale_with, design }),
    };
    let mut out = vec![];
    for lid in lids {
        let l = e.layer_mut(cid, lid)?;
        if l.parent.is_some() && anchor.is_some() {
            return Err(format!("{} has a parent; anchors apply to layers without one (the parent carries the child)", l.name));
        }
        l.frame_anchor = anchor.clone();
        out.push(json!({"layer": lid, "anchor": anchor.as_ref().map(anchor_json)}));
    }
    e.set_label(if anchor.is_some() { "Anchor to Frame" } else { "Remove Frame Anchor" });
    Ok(json!({"layers": out}))
}

fn variants_json(c: &crate::model::Comp) -> Json {
    json!(c.variants.iter().map(|v| json!({"name": v.name, "width": v.width, "height": v.height, "overrides": v.overrides})).collect::<Vec<_>>())
}

fn parse_variant(j: &Json) -> Result<AspectVariant, String> {
    let preset = ps(j, "preset").or_else(|| ps(j, "name")).and_then(|n| PRESETS.iter().find(|p| p.0 == n));
    let name = ps(j, "name").map(str::to_string).or_else(|| preset.map(|p| p.0.to_string())).ok_or("a variant needs a `name` (or a `preset`: 16:9, 9:16, 1:1, 4:5, 4:3)")?;
    let width = j.get("width").and_then(Json::as_u64).map(|w| w as u32).or(preset.map(|p| p.1)).ok_or_else(|| format!("variant `{name}` needs `width` and `height`"))?;
    let height = j.get("height").and_then(Json::as_u64).map(|h| h as u32).or(preset.map(|p| p.2)).ok_or_else(|| format!("variant `{name}` needs `width` and `height`"))?;
    if !(16..=16384).contains(&width) || !(16..=16384).contains(&height) {
        return Err(format!("variant `{name}`: width and height go from 16 to 16384"));
    }
    let overrides = match j.get("overrides") {
        Some(o) => serde_json::from_value::<Vec<VariantOverride>>(o.clone()).map_err(|e| format!("variant `{name}` overrides: {e} (each is {{layer, visible?, position?: [x, y], scale? (percent), textSize?}})"))?,
        None => vec![],
    };
    Ok(AspectVariant { name, width, height, overrides })
}

pub fn aspect_variants(e: &mut Engine, p: &Json) -> Res {
    let cid = e.comp_id(p.get("comp"))?;
    let mut list = e.project.comp(cid).ok_or("no composition")?.variants.clone();
    let mut changed = false;
    if let Some(Json::Array(vs)) = p.get("variants") {
        list = vs.iter().map(parse_variant).collect::<Result<_, _>>()?;
        changed = true;
    }
    if let Some(Json::Array(ps_)) = p.get("presets") {
        for n in ps_.iter().filter_map(Json::as_str) {
            let v = parse_variant(&json!({"preset": n}))?;
            list.retain(|x| x.name != v.name);
            list.push(v);
        }
        changed = true;
    }
    if let Some(a) = p.get("add") {
        let v = parse_variant(a)?;
        list.retain(|x| x.name != v.name);
        list.push(v);
        changed = true;
    }
    if let Some(r) = ps(p, "remove") {
        let n = list.len();
        list.retain(|x| !x.name.eq_ignore_ascii_case(r));
        if n == list.len() {
            return Err(format!("no variant `{r}`"));
        }
        changed = true;
    }
    for v in &list {
        for o in &v.overrides {
            e.layer_ref(cid, o.layer).map_err(|_| format!("variant `{}`: no layer {} in this composition", v.name, o.layer))?;
        }
    }
    let mut names = std::collections::HashSet::new();
    if let Some(d) = list.iter().find(|v| !names.insert(v.name.to_lowercase())) {
        return Err(format!("two variants are called `{}`", d.name));
    }
    if changed {
        e.proj().comp_mut(cid).ok_or("no composition")?.variants = list;
        e.set_label("Aspect Variants");
    }
    let c = e.project.comp(cid).ok_or("no composition")?;
    Ok(json!({"comp": cid, "base": [c.width, c.height], "variants": variants_json(c), "presets": PRESETS.iter().map(|p| json!({"name": p.0, "width": p.1, "height": p.2})).collect::<Vec<_>>()}))
}

pub fn render_variants(e: &mut Engine, p: &Json) -> Res {
    let cid = e.comp_id(p.get("comp"))?;
    let c = e.project.comp(cid).ok_or("no composition")?;
    if c.variants.is_empty() {
        return Err("this composition has no variants (comp.aspectVariants adds them; presets: 16:9, 9:16, 1:1, 4:5, 4:3)".into());
    }
    let wanted: Vec<String> = match p.get("variants") {
        Some(Json::Array(a)) => a.iter().filter_map(Json::as_str).map(str::to_string).collect(),
        _ => c.variants.iter().map(|v| v.name.clone()).collect(),
    };
    let base = e.project.item(cid).map(|i| i.name.clone()).unwrap_or_else(|| "Comp".into());
    let folder = ps(p, "output").map(str::to_string);
    let format = ps(p, "format").unwrap_or("h264").to_string();
    let ext = crate::engine::export::ext_of(&format);
    let seq = crate::engine::rq::is_seq(&format);
    let mut items = vec![];
    for name in wanted {
        c_variant_ok(e, cid, &name)?;
        let safe: String = name.chars().map(|ch| if ch.is_alphanumeric() || ch == '-' || ch == '_' { ch } else { 'x' }).collect();
        let mut q = json!({"comp": cid, "variant": name, "format": format});
        if let Some(f) = &folder {
            let file = if seq { format!("{base} {safe}/{base} {safe}_[#####].{ext}") } else { format!("{base} {safe}.{ext}") };
            q["output"] = json!(std::path::Path::new(f).join(file).to_string_lossy());
        }
        for k in ["template", "outputModule", "start", "end"] {
            if let Some(v) = p.get(k) {
                q[k] = v.clone();
            }
        }
        let r = crate::engine::export::add(e, &q)?;
        items.push(json!({"variant": name, "item": r["item"], "index": r["index"]}));
    }
    e.set_label("Render Variants");
    Ok(json!({"items": items}))
}

pub fn extract_motion_vectors(e: &mut Engine, p: &Json) -> Res {
    let colour = ps(p, "output").unwrap_or("pixels") == "colour";
    let mut q = p.clone();
    q["effect"] = json!("fx.blur.vectorBlur");
    let r = crate::engine::cmd::effect::apply(e, &q)?;
    let (cid, _) = e.layers_param(p)?;
    for a in r["applied"].as_array().cloned().unwrap_or_default() {
        let (Some(lid), Some(uid)) = (a["layer"].as_u64(), a["uid"].as_u64()) else { continue };
        let l = e.layer_mut(cid, lid)?;
        if let Some(pr) = l.props.find_group_mut(uid).and_then(|g| g.get_mut("output")) {
            pr.value = crate::model::Value::Enum(if colour { 2 } else { 1 });
        }
    }
    e.set_label("Extract Motion Vectors");
    Ok(json!({"applied": r["applied"], "note": "the layer now shows its motion vectors from frame to frame (red = x, green = y, in pixels unless output is colour); render it to EXR to keep the float values"}))
}

fn c_variant_ok(e: &Engine, cid: u64, name: &str) -> Result<(), String> {
    e.project.comp(cid).ok_or("no composition")?.variant(name).map(|_| ())
}
