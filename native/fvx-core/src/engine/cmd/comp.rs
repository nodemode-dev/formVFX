use serde_json::{Value as Json, json};

use crate::engine::{Engine, Res, pb, pf, ps, pu};
use crate::model::value::parse_color;
use crate::model::{Comp, Item, ItemKind, Marker};

pub fn make_comp(e: &mut Engine, name: &str, w: u32, h: u32, fps: f64, dur: f64, bg: [f32; 3]) -> u64 {
    let pj = e.proj();
    let id = pj.new_id();
    let name = pj.unique_item_name(name);
    let comp = Comp { width: w.clamp(4, 30000), height: h.clamp(4, 30000), frame_rate: fps.clamp(1.0, 999.0), duration: dur.max(1.0 / fps.max(1.0)), work_area: [0.0, dur], background: bg, ..Comp::default() };
    pj.items.push(Item { id, name, parent: None, label: 15, comment: String::new(), kind: ItemKind::Comp(comp), proxy: None });
    id
}

pub struct Preset {
    pub id: &'static str,
    pub name: &'static str,
    pub width: u32,
    pub height: u32,
    pub pixel_aspect: f64,
    pub frame_rate: f64,
}

const fn pr(id: &'static str, name: &'static str, width: u32, height: u32, pixel_aspect: f64, frame_rate: f64) -> Preset {
    Preset { id, name, width, height, pixel_aspect, frame_rate }
}

pub const PRESETS: [Preset; 18] = [
    pr("hd1080-2997", "HD 1080 29.97", 1920, 1080, 1.0, 29.97),
    pr("hd1080-25", "HD 1080 25", 1920, 1080, 1.0, 25.0),
    pr("hd1080-24", "HD 1080 24", 1920, 1080, 1.0, 24.0),
    pr("hd1080-30", "HD 1080 30", 1920, 1080, 1.0, 30.0),
    pr("hd1080-60", "HD 1080 60", 1920, 1080, 1.0, 60.0),
    pr("hd720-2997", "HD 720 29.97", 1280, 720, 1.0, 29.97),
    pr("hd720-25", "HD 720 25", 1280, 720, 1.0, 25.0),
    pr("uhd-2997", "UHD 3840 x 2160 29.97", 3840, 2160, 1.0, 29.97),
    pr("uhd-24", "UHD 3840 x 2160 24", 3840, 2160, 1.0, 24.0),
    pr("cinema2k-24", "Cinema 2K 24", 2048, 1080, 1.0, 24.0),
    pr("cinema4k-24", "Cinema 4K 24", 4096, 2160, 1.0, 24.0),
    pr("vertical1080-30", "Vertical 1080 x 1920 30", 1080, 1920, 1.0, 30.0),
    pr("square1080-30", "Square 1080 x 1080 30", 1080, 1080, 1.0, 30.0),
    pr("portrait1080-30", "Portrait 1080 x 1350 30", 1080, 1350, 1.0, 30.0),
    pr("ntsc-dv", "NTSC DV 720 x 480 29.97", 720, 480, 0.91, 29.97),
    pr("ntsc-dv-wide", "NTSC DV Widescreen 720 x 480 29.97", 720, 480, 1.21, 29.97),
    pr("pal-d1", "PAL D1/DV 720 x 576 25", 720, 576, 1.09, 25.0),
    pr("pal-d1-wide", "PAL D1/DV Widescreen 720 x 576 25", 720, 576, 1.46, 25.0),
];

pub const PIXEL_ASPECTS: [(f64, &str); 7] = [
    (1.0, "Square Pixels"),
    (0.91, "D1/DV NTSC (0.91)"),
    (1.21, "D1/DV NTSC Widescreen (1.21)"),
    (1.09, "D1/DV PAL (1.09)"),
    (1.46, "D1/DV PAL Widescreen (1.46)"),
    (1.33, "Anamorphic 2:1 HD (1.33)"),
    (2.0, "Anamorphic 2:1 (2)"),
];

fn preset_of(p: &Json) -> Result<Option<&'static Preset>, String> {
    let Some(want) = ps(p, "preset").filter(|s| !s.is_empty() && *s != "custom") else { return Ok(None) };
    PRESETS
        .iter()
        .find(|x| x.id == want || x.name.eq_ignore_ascii_case(want))
        .map(Some)
        .ok_or_else(|| format!("no composition preset `{want}` (comp.presets lists them)"))
}

pub fn presets(_: &mut Engine, _: &Json) -> Res {
    Ok(json!({
        "presets": PRESETS.iter().map(|x| json!({"id": x.id, "name": x.name, "width": x.width, "height": x.height, "pixelAspect": x.pixel_aspect, "frameRate": x.frame_rate})).collect::<Vec<_>>(),
        "pixelAspects": PIXEL_ASPECTS.iter().map(|(v, n)| json!({"value": v, "name": n})).collect::<Vec<_>>(),
    }))
}

fn renderer_of(p: &Json) -> Result<Option<&'static str>, String> {
    ps(p, "renderer").map(super::three::parse_renderer).transpose()
}

fn apply_extras(c: &mut Comp, p: &Json, renderer: Option<&str>) {
    if let Some(pa) = pf(p, "pixelAspect") {
        c.pixel_aspect = pa.clamp(0.01, 100.0);
    }
    if let Some(st) = pf(p, "startTime") {
        c.display_start = st;
    }
    if let Some(sa) = pf(p, "shutterAngle") {
        c.shutter_angle = sa.clamp(0.0, 720.0);
    }
    if let Some(sp) = pf(p, "shutterPhase") {
        c.shutter_phase = sp.clamp(-360.0, 360.0);
    }
    if let Some(n) = pu(p, "motionBlurSamples") {
        c.motion_blur_samples = n.clamp(2, 64) as u32;
    }
    if let Some(n) = pu(p, "adaptiveSampleLimit") {
        c.adaptive_sample_limit = n.clamp(16, 256) as u32;
    }
    if let Some(b) = pb(p, "preserveFrameRate") {
        c.preserve_frame_rate = b;
    }
    if let Some(b) = pb(p, "preserveResolution") {
        c.preserve_resolution = b;
    }
    if let Some(r) = renderer {
        c.renderer = r.to_string();
    }
}

pub fn new(e: &mut Engine, p: &Json) -> Res {
    let preset = preset_of(p)?;
    let renderer = renderer_of(p)?;
    let n = e.project.items.iter().filter(|i| matches!(i.kind, ItemKind::Comp(_))).count() + 1;
    let name = ps(p, "name").map(str::to_string).unwrap_or_else(|| format!("Comp {n}"));
    let w = pu(p, "width").map(|v| v as u32).or(preset.map(|x| x.width)).unwrap_or(1920);
    let h = pu(p, "height").map(|v| v as u32).or(preset.map(|x| x.height)).unwrap_or(1080);
    let fps = pf(p, "frameRate").or(preset.map(|x| x.frame_rate)).unwrap_or(30.0);
    let dur = pf(p, "duration").unwrap_or(10.0);
    let bg = p.get("background").and_then(parse_color).map(|c| [c[0] as f32, c[1] as f32, c[2] as f32]).unwrap_or([0.0; 3]);
    let id = make_comp(e, &name, w, h, fps, dur, bg);
    if let Some(c) = e.proj().comp_mut(id) {
        if let Some(x) = preset {
            c.pixel_aspect = x.pixel_aspect;
        }
        apply_extras(c, p, renderer);
    }
    if pb(p, "open").unwrap_or(true) {
        e.state.active_comp = Some(id);
        if !e.state.open_comps.contains(&id) {
            e.state.open_comps.push(id);
        }
        e.state.selected_layers.clear();
        e.state.selected_keys.clear();
    }
    Ok(json!({"comp": id, "name": e.project.item(id).map(|i| i.name.clone())}))
}

pub fn open(e: &mut Engine, p: &Json) -> Res {
    let id = e.comp_id(p.get("comp"))?;
    e.state.active_comp = Some(id);
    if !e.state.open_comps.contains(&id) {
        e.state.open_comps.push(id);
    }
    e.state.selected_layers.retain(|l| e.project.comp(id).is_some_and(|c| c.layer(*l).is_some()));
    e.state.selected_keys.retain(|k| e.project.comp(id).is_some_and(|c| c.layer(k.layer).is_some()));
    e.emit(json!({"type": "openComp", "comp": id}));
    Ok(json!({"comp": id}))
}

pub fn close(e: &mut Engine, p: &Json) -> Res {
    let id = e.comp_id(p.get("comp"))?;
    e.state.open_comps.retain(|c| *c != id);
    if e.state.active_comp == Some(id) {
        e.state.active_comp = e.state.open_comps.last().copied();
    }
    Ok(json!({"closed": id}))
}

pub fn set_poster_time(e: &mut Engine, p: &Json) -> Res {
    let id = e.comp_id(p.get("comp"))?;
    let t = pf(p, "time").unwrap_or_else(|| e.time_of(id));
    let c = e.proj().comp_mut(id).ok_or("no composition")?;
    c.poster_time = t.clamp(0.0, c.duration);
    let t = c.poster_time;
    Ok(json!({"comp": id, "posterTime": t}))
}

pub fn reveal_in_project(e: &mut Engine, p: &Json) -> Res {
    let id = e.comp_id(p.get("comp"))?;
    let open = e.project.folders_of(id);
    e.state.project_selection = vec![id];
    e.frontend("window.panel", json!({"panel": "project"}));
    e.emit(json!({"type": "uiAction", "action": "revealItem", "item": id, "folders": open}));
    Ok(json!({"comp": id, "folders": open}))
}

pub fn settings(e: &mut Engine, p: &Json) -> Res {
    let id = e.comp_id(p.get("comp"))?;
    let preset = preset_of(p)?;
    let renderer = renderer_of(p)?;
    if let Some(n) = ps(p, "name") {
        e.proj().item_mut(id).ok_or("no comp")?.name = n.to_string();
    }
    let default_anchor = e.project.settings.anchor;
    let c = e.proj().comp_mut(id).ok_or("no comp")?;
    let (ow, oh) = (c.width, c.height);
    if let Some(x) = preset {
        c.width = x.width;
        c.height = x.height;
        c.pixel_aspect = x.pixel_aspect;
        c.frame_rate = x.frame_rate;
    }
    if let Some(w) = pu(p, "width") {
        c.width = (w as u32).clamp(4, 30000);
    }
    if let Some(h) = pu(p, "height") {
        c.height = (h as u32).clamp(4, 30000);
    }
    if let Some(fr) = pf(p, "frameRate") {
        c.frame_rate = fr.clamp(1.0, 999.0);
    }
    if let Some(d) = pf(p, "duration") {
        let d = d.max(c.frame_duration());
        if (c.work_area[1] - c.duration).abs() < 1e-6 || c.work_area[1] > d {
            c.work_area[1] = d;
        }
        c.work_area[0] = c.work_area[0].min(c.work_area[1]);
        c.duration = d;
    }
    if let Some(b) = p.get("background").and_then(parse_color) {
        c.background = [b[0] as f32, b[1] as f32, b[2] as f32];
    }
    apply_extras(c, p, renderer);
    let (nw, nh) = (c.width, c.height);
    if (nw, nh) != (ow, oh) {
        let anchor = pu(p, "anchor").unwrap_or(default_anchor as u64).min(8);
        let (ax, ay) = ((anchor % 3) as f64 / 2.0, (anchor / 3) as f64 / 2.0);
        let dx = (nw as f64 - ow as f64) * ax;
        let dy = (nh as f64 - oh as f64) * ay;
        let rules = c.responsive.clone();
        for l in c.layers.iter_mut() {
            if l.parent.is_some() || l.frame_anchor.is_some() || rules.iter().any(|r| r.matches(l)) {
                continue;
            }
            let Some(tr) = l.props.sub_mut("transform") else { continue };
            for (id, d) in [("position", [dx, dy]), ("poi", [dx, dy]), ("xPosition", [dx, 0.0]), ("yPosition", [dy, 0.0])] {
                let Some(pr) = tr.get_mut(id) else { continue };
                let shift = |v: &mut crate::model::Value| {
                    *v = if let crate::model::Value::Num(x) = v {
                        crate::model::Value::Num(*x + d[0])
                    } else {
                        let q = v.vec3();
                        crate::model::Value::Vec3([q[0] + d[0], q[1] + d[1], q[2]])
                    };
                };
                shift(&mut pr.value);
                for k in pr.keys.iter_mut() {
                    shift(&mut k.value);
                }
            }
        }
    }
    e.set_label("Composition Settings");
    Ok(json!({"comp": id}))
}

pub fn list(e: &mut Engine, _: &Json) -> Res {
    let comps: Vec<Json> = e
        .project
        .items
        .iter()
        .filter_map(|i| e.project.comp(i.id).map(|c| json!({"id": i.id, "name": i.name, "width": c.width, "height": c.height, "frameRate": c.frame_rate, "duration": c.duration, "workArea": c.work_area, "layers": c.layers.len(), "active": e.state.active_comp == Some(i.id)})))
        .collect();
    Ok(json!({"comps": comps}))
}

pub fn info(e: &mut Engine, p: &Json) -> Res {
    let (id, c) = e.comp_of(p)?;
    let name = e.project.item(id).map(|i| i.name.clone()).unwrap_or_default();
    let layers: Vec<Json> = c
        .layers
        .iter()
        .enumerate()
        .map(|(i, l)| {
            let fx: Vec<String> = l.effects().map(|g| g.groups().map(|x| x.name.clone()).collect()).unwrap_or_default();
            json!({
                "id": l.id, "index": i + 1, "name": l.name, "type": l.type_name(),
                "in": l.in_point, "out": l.out_point, "start": l.start_time, "stretch": l.stretch,
                "parent": l.parent, "enabled": l.switches.video, "solo": l.switches.solo, "locked": l.switches.locked,
                "threeD": l.is_3d(), "adjustment": l.switches.adjustment, "blendMode": l.blend.label(),
                "trackMatte": l.track_matte.map(|m| json!({"layer": m.layer, "kind": m.kind.label()})),
                "source": l.source, "effects": fx, "masks": l.masks().map(|m| m.children.len()).unwrap_or(0),
                "animated": l.props.any_animated(),
            })
        })
        .collect();
    Ok(json!({
        "id": id, "name": name, "width": c.width, "height": c.height, "pixelAspect": c.pixel_aspect,
        "frameRate": c.frame_rate, "duration": c.duration, "workArea": c.work_area,
        "background": c.background, "displayStart": c.display_start, "time": e.time_of(id),
        "motionBlur": c.motion_blur, "layers": layers,
        "markers": c.markers.iter().map(|m| json!({"time": m.time, "comment": m.comment, "duration": m.duration})).collect::<Vec<_>>(),
        "variants": c.variants.iter().map(|v| json!({"name": v.name, "width": v.width, "height": v.height})).collect::<Vec<_>>(),
    }))
}

pub fn work_area(e: &mut Engine, p: &Json) -> Res {
    let id = e.comp_id(p.get("comp"))?;
    let now = e.time_of(id);
    let c = e.proj().comp_mut(id).ok_or("no comp")?;
    let fd = c.frame_duration();
    let mut wa = c.work_area;
    match ps(p, "set") {
        Some("begin") => wa[0] = now,
        Some("end") => wa[1] = now + fd,
        _ => {}
    }
    if let Some(s) = pf(p, "start") {
        wa[0] = s;
    }
    if let Some(x) = pf(p, "end") {
        wa[1] = x;
    }
    wa[0] = wa[0].clamp(0.0, c.duration);
    wa[1] = wa[1].clamp(wa[0] + fd, c.duration.max(wa[0] + fd));
    c.work_area = wa;
    Ok(json!({"workArea": wa}))
}

pub fn set_switch(e: &mut Engine, p: &Json) -> Res {
    let id = e.comp_id(p.get("comp"))?;
    let sw = ps(p, "switch").ok_or("pass `switch`: motionBlur|frameBlending|draft3d|hideShy")?.to_string();
    let v = pb(p, "value");
    let c = e.proj().comp_mut(id).ok_or("no comp")?;
    let slot = match sw.as_str() {
        "motionBlur" => &mut c.motion_blur,
        "frameBlending" => &mut c.frame_blending,
        "draft3d" => &mut c.draft_3d,
        "hideShy" | "shy" => &mut c.hide_shy,
        _ => return Err(format!("unknown composition switch `{sw}`")),
    };
    *slot = v.unwrap_or(!*slot);
    Ok(json!({"switch": sw, "value": *slot}))
}

pub fn duplicate(e: &mut Engine, p: &Json) -> Res {
    let id = e.comp_id(p.get("comp"))?;
    let item = e.project.item(id).ok_or("no comp")?.clone();
    let pj = e.proj();
    let nid = pj.new_id();
    let mut it = item;
    it.id = nid;
    it.name = pj.unique_item_name(&it.name);
    let mut map = std::collections::HashMap::new();
    if let ItemKind::Comp(c) = &mut it.kind {
        let paths = super::essential::prop_paths(c);
        for l in c.layers.iter_mut() {
            let lid = pj.new_id();
            map.insert(l.id, lid);
            l.id = lid;
            l.props.renumber(&mut pj.next_uid);
        }
        for l in c.layers.iter_mut() {
            l.parent = l.parent.and_then(|x| map.get(&x).copied());
            if let Some(m) = l.track_matte.as_mut() {
                m.layer = map.get(&m.layer).copied().unwrap_or(m.layer);
            }
        }
        super::essential::remap(c, &map, paths);
    }
    pj.items.push(it);
    Ok(json!({"comp": nid}))
}

pub fn add_marker(e: &mut Engine, p: &Json) -> Res {
    let id = e.comp_id(p.get("comp"))?;
    let t = pf(p, "time").unwrap_or_else(|| e.time_of(id));
    let m = Marker { time: t, duration: pf(p, "duration").unwrap_or(0.0), comment: ps(p, "comment").unwrap_or("").to_string(), ..Marker::default() };
    let c = e.proj().comp_mut(id).ok_or("no comp")?;
    c.markers.push(m);
    c.markers.sort_by(|a, b| a.time.total_cmp(&b.time));
    Ok(json!({"time": t}))
}

pub fn save_frame(e: &mut Engine, p: &Json) -> Res {
    let id = e.comp_id(p.get("comp"))?;
    let t = pf(p, "time").unwrap_or_else(|| e.time_of(id));
    if pb(p, "queue").unwrap_or(false) {
        let fd = e.project.comp(id).map(|c| c.frame_duration()).unwrap_or(1.0 / 30.0);
        let mut q = json!({"comp": id, "slot": "still", "start": t, "end": t + fd});
        if let Some(o) = ps(p, "path").or(ps(p, "output")) {
            q["output"] = json!(o);
        }
        if let Some(s) = pf(p, "scale") {
            q["resolution"] = json!(s.clamp(0.05, 1.0));
        }
        return crate::engine::export::add(e, &q);
    }
    let path = ps(p, "path").ok_or("pass `path` (.png, .jpg, .tif or .exr)")?.to_string();
    let scale = pf(p, "scale").unwrap_or(1.0).clamp(0.05, 4.0);
    if path.to_ascii_lowercase().ends_with(".exr") {
        return super::formats::save_frame_exr(e, &json!({"path": path, "comp": id, "time": t, "scale": scale, "flat": true}));
    }
    let job = crate::engine::state::FrameJob::new(e, id, t, scale, false, false);
    let (w, h, px) = job.run();
    let img = image::RgbaImage::from_raw(w, h, px).ok_or("render failed")?;
    let lower = path.to_ascii_lowercase();
    if lower.ends_with(".jpg") || lower.ends_with(".jpeg") {
        image::DynamicImage::ImageRgba8(img).to_rgb8().save(&path).map_err(|err| err.to_string())?;
    } else {
        img.save(&path).map_err(|err| err.to_string())?;
    }
    Ok(json!({"path": path, "width": w, "height": h}))
}
