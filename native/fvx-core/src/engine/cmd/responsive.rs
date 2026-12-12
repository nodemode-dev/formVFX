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

fn parse_anchor(p: &Json, design: [f64; 2]) -> Result<Option<FrameAnchor>, String> {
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
    Ok(match (h, v) {
        (Some(horizontal), Some(vertical)) => Some(FrameAnchor { horizontal, vertical, margin, scale_with, design }),
        _ => None,
    })
}

pub fn responsive(e: &mut Engine, p: &Json) -> Res {
    let cid = e.comp_id(p.get("comp"))?;
    let c = e.project.comp(cid).ok_or("no composition")?;
    let design = [c.width as f64, c.height as f64];
    let mut rules = c.responsive.clone();
    let mut changed = false;
    if let Some(Json::Array(rs)) = p.get("rules") {
        let mut out = vec![];
        for (i, r) in rs.iter().enumerate() {
            let name = ps(r, "name").map(str::to_string).unwrap_or_else(|| format!("Rule {}", i + 1));
            let anchor = parse_anchor(r, design)?.ok_or_else(|| format!("rule `{name}` needs horizontal and vertical (none is not allowed in a rule)"))?;
            let layers = match r.get("layers") {
                Some(Json::Array(a)) => a.iter().map(|x| e.layer_in(e.project.comp(cid).ok_or("no composition")?, x)).collect::<Result<Vec<_>, _>>()?,
                _ => vec![],
            };
            let rule = crate::model::ResponsiveRule {
                name: name.clone(),
                layers,
                name_starts_with: ps(r, "nameStartsWith").unwrap_or("").to_string(),
                label: r.get("label").and_then(Json::as_u64).map(|x| x as u32),
                anchor,
                enabled: r.get("enabled").and_then(Json::as_bool).unwrap_or(true),
            };
            if rule.layers.is_empty() && rule.name_starts_with.is_empty() && rule.label.is_none() {
                return Err(format!("rule `{name}` matches nothing: give layers, nameStartsWith or label"));
            }
            out.push(rule);
        }
        rules = out;
        changed = true;
    }
    if let Some(en) = p.get("enabled").and_then(Json::as_bool) {
        for r in rules.iter_mut() {
            r.enabled = en;
        }
        changed = true;
    }
    if changed {
        e.proj().comp_mut(cid).ok_or("no composition")?.responsive = rules;
        e.set_label("Responsive Rules");
    }
    let c = e.project.comp(cid).ok_or("no composition")?;
    let rows: Vec<Json> = c
        .responsive
        .iter()
        .map(|r| json!({"name": r.name, "enabled": r.enabled, "layers": r.layers, "nameStartsWith": r.name_starts_with, "label": r.label, "anchor": anchor_json(&r.anchor), "matches": c.layers.iter().filter(|l| r.matches(l)).map(|l| l.id).collect::<Vec<_>>()}))
        .collect();
    Ok(json!({"comp": cid, "rules": rows}))
}

pub fn anchor_to_frame(e: &mut Engine, p: &Json) -> Res {
    let (cid, lids) = e.layers_param(p)?;
    let c = e.project.comp(cid).ok_or("no composition")?;
    let design = [c.width as f64, c.height as f64];
    let anchor = parse_anchor(p, design)?;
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

pub fn layout(e: &mut Engine, p: &Json) -> Res {
    use super::layer::{layer_box, shift_layer};
    let (cid, mut ids) = e.layers_param(p)?;
    let c = e.project.comp(cid).ok_or("no composition")?;
    let (cw, ch) = (c.width as f64, c.height as f64);
    let margin = match p.get("margin") {
        Some(Json::Array(a)) => [a.first().and_then(Json::as_f64).unwrap_or(0.0), a.get(1).and_then(Json::as_f64).unwrap_or(0.0)],
        Some(m) => [m.as_f64().unwrap_or(0.0); 2],
        None => [0.0; 2],
    };
    let key = match p.get("key") {
        Some(k) if !k.is_null() => Some(e.layer_in(e.project.comp(cid).ok_or("no composition")?, k)?),
        _ => None,
    };
    let to = ps(p, "to").unwrap_or(if key.is_some() { "key" } else if ids.len() > 1 { "selection" } else { "composition" });
    if let Some(k) = key {
        ids.retain(|i| *i != k);
    }
    let boxes = |e: &Engine, ids: &[u64]| ids.iter().filter_map(|id| layer_box(e, cid, *id).map(|b| (*id, b))).collect::<Vec<_>>();
    let union = |bs: &[(u64, [f64; 4])]| bs.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |a, (_, b)| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]);
    let target = match to {
        "composition" | "comp" => [margin[0], margin[1], cw - margin[0], ch - margin[1]],
        "selection" => union(&boxes(e, &ids)),
        "key" => {
            let k = key.ok_or("to: key needs `key` (a layer)")?;
            layer_box(e, cid, k).ok_or("the key layer has nothing to measure")?
        }
        t => return Err(format!("to `{t}` is not one of composition, selection, key")),
    };
    let aligns: Vec<String> = match p.get("align") {
        Some(Json::Array(a)) => a.iter().filter_map(Json::as_str).map(str::to_string).collect(),
        Some(Json::String(s)) => s.split(',').map(|s| s.trim().to_string()).collect(),
        _ => vec![],
    };
    for edge in &aligns {
        for (id, b) in boxes(e, &ids) {
            let (dx, dy) = match edge.as_str() {
                "left" => (target[0] - b[0], 0.0),
                "right" => (target[2] - b[2], 0.0),
                "hcenter" | "center" => ((target[0] + target[2] - b[0] - b[2]) / 2.0, 0.0),
                "top" => (0.0, target[1] - b[1]),
                "bottom" => (0.0, target[3] - b[3]),
                "vcenter" | "middle" => (0.0, (target[1] + target[3] - b[1] - b[3]) / 2.0),
                _ => return Err(format!("align `{edge}` is not one of left, hcenter, right, top, vcenter, bottom")),
            };
            shift_layer(e, cid, id, dx, dy)?;
        }
    }
    let mut placed = 0;
    if let Some(dir) = ps(p, "distribute") {
        let vertical = match dir {
            "horizontal" | "h" => false,
            "vertical" | "v" => true,
            d => return Err(format!("distribute `{d}` is not horizontal or vertical")),
        };
        let mut bs = boxes(e, &ids);
        if bs.len() < 2 {
            return Err("distribute needs two or more layers with something to measure".into());
        }
        let (a, z) = if vertical { (1, 3) } else { (0, 2) };
        bs.sort_by(|x, y| x.1[a].total_cmp(&y.1[a]));
        let total: f64 = bs.iter().map(|(_, b)| b[z] - b[a]).sum();
        let span = if to == "selection" && p.get("spacing").is_some() { f64::NAN } else { target[z] - target[a] };
        let gap = match p.get("spacing").and_then(Json::as_f64) {
            Some(g) => g,
            None => (span - total) / (bs.len() - 1) as f64,
        };
        let mut at = if to == "selection" { bs[0].1[a] } else if p.get("spacing").is_some() { (target[a] + target[z] - total - gap * (bs.len() - 1) as f64) / 2.0 } else { target[a] };
        for (id, b) in &bs {
            let d = at - b[a];
            if vertical { shift_layer(e, cid, *id, 0.0, d)? } else { shift_layer(e, cid, *id, d, 0.0)? }
            at += b[z] - b[a] + gap;
            placed += 1;
        }
    }
    if aligns.is_empty() && placed == 0 {
        return Err("pass `align` (left, hcenter, right, top, vcenter, bottom, or a list) and/or `distribute` (horizontal or vertical)".into());
    }
    e.set_label("Layout");
    let after: Vec<Json> = boxes(e, &ids).iter().map(|(id, b)| json!({"layer": id, "box": b})).collect();
    Ok(json!({"to": to, "target": target, "layers": after}))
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
