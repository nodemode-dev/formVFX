use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

use rayon::prelude::*;
use serde_json::{Value as Json, json};

use super::{EffectSpec, FxCtx, check, num, pct, popup, v2};
use crate::eval::Eval;
use crate::model::prop::{Group, GroupKind, Ids, Node, Prop, RecipeExposed, RecipeLink, Ui};
use crate::model::{Layer, Value};
use crate::render::image::Img;

pub const SCHEMA: u64 = 1;
const CAT: &str = "Recipe Nodes";

thread_local! {
    static SECOND: RefCell<[Option<Img>; 3]> = const { RefCell::new([None, None, None]) };
}

pub fn takes_second(effect: &str) -> bool {
    matches!(effect, "fx.recipe.blend" | "fx.recipe.matte" | "fx.recipe.displace" | "fx.recipe.shader")
}

pub fn max_input(effect: &str) -> u64 {
    match effect {
        "fx.recipe.shader" => 3,
        e if takes_second(e) => 1,
        _ => 0,
    }
}

pub fn second() -> Option<Img> {
    SECOND.with(|s| s.borrow()[0].clone())
}

pub fn inputs() -> [Option<Img>; 3] {
    SECOND.with(|s| s.borrow().clone())
}

const BLENDS: &[&str] = &["Normal", "Add", "Multiply", "Screen", "Overlay", "Difference", "Subtract", "Lighten", "Darken", "Behind"];

pub fn specs() -> Vec<EffectSpec> {
    vec![
        EffectSpec { id: "fx.recipe.clear", name: "Transparent", category: CAT, params: vec![], render: clear, pad: super::no_pad },
        EffectSpec {
            id: "fx.blur.vectorBlur",
            name: "Vector Blur",
            category: "Blur & Sharpen",
            params: vec![popup("output", "Output", 0, &["Blurred", "Motion Vectors (pixels)", "Motion Vectors (colour)"]), pct("shutter", "Shutter (%)", 50.0), num("samples", "Samples", 8.0, 2.0, 64.0, 2.0, 32.0)],
            render: vector_blur,
            pad: super::no_pad,
        },
        EffectSpec {
            id: "fx.recipe.solid",
            name: "Solid Colour",
            category: CAT,
            params: vec![super::color("color", "Colour", [0.0, 0.0, 0.0]), pct("opacity", "Opacity", 100.0)],
            render: solid,
            pad: super::no_pad,
        },
        EffectSpec {
            id: "fx.recipe.layer",
            name: "Layer Input",
            category: CAT,
            params: vec![super::layer_param("layer", "Layer"), popup("source", "Use", 0, &["Effects and Masks", "Source"]), popup("fit", "If Sizes Differ", 0, &["Center", "Stretch to Fit"])],
            render: layer_input,
            pad: super::no_pad,
        },
        EffectSpec {
            id: "fx.recipe.blend",
            name: "Blend Inputs",
            category: CAT,
            params: vec![popup("mode", "Mode", 0, BLENDS), pct("opacity", "Opacity", 100.0), check("swap", "Swap Inputs", false)],
            render: blend,
            pad: super::no_pad,
        },
        EffectSpec {
            id: "fx.recipe.matte",
            name: "Matte From Input",
            category: CAT,
            params: vec![popup("channel", "Use", 0, &["Alpha", "Luminance"]), check("invert", "Invert", false)],
            render: matte,
            pad: super::no_pad,
        },
        EffectSpec {
            id: "fx.recipe.displace",
            name: "Displace By Input",
            category: CAT,
            params: vec![num("amountX", "Horizontal Amount", 20.0, -4000.0, 4000.0, -200.0, 200.0), num("amountY", "Vertical Amount", 20.0, -4000.0, 4000.0, -200.0, 200.0), check("wrap", "Wrap Pixels Around", false)],
            render: displace,
            pad: super::no_pad,
        },
        EffectSpec {
            id: "fx.recipe.transform",
            name: "Transform Image",
            category: CAT,
            params: vec![v2("offset", "Offset", [0.0, 0.0]), num("scale", "Scale", 100.0, 0.0, 10000.0, 0.0, 400.0), num("rotation", "Rotation", 0.0, -36000.0, 36000.0, -180.0, 180.0), check("tile", "Tile", false)],
            render: transform,
            pad: super::no_pad,
        },
    ]
}

fn clear(_: &FxCtx, img: &mut Img) {
    img.px.iter_mut().for_each(|v| *v = 0.0);
}

struct Motion<'a>(&'a (dyn Fn(f32, f32) -> [f32; 2] + Sync));

impl Motion<'_> {
    fn at(&self, x: f32, y: f32) -> [f32; 2] {
        (self.0)(x, y)
    }
}

fn vector_blur(c: &FxCtx, img: &mut Img) {
    let a = std::sync::Arc::new(img.clone());
    let pass = super::auxfx::motion_planes(c, img.w, img.h);
    let flow = match &pass {
        Some(_) => None,
        None => {
            let fd = 1.0 / c.fps.max(1.0);
            let Some(next) = c.frame(fd).filter(|f| f.w == img.w && f.h == img.h) else { return };
            Some(crate::render::vision::flow_cached(&a, &std::sync::Arc::new(next)))
        }
    };
    let (iw, ih) = (img.w, img.h);
    let motion = |x: f32, y: f32| -> [f32; 2] {
        match (&pass, &flow) {
            (Some((mx, my)), _) => {
                let i = (y as usize).min(ih.saturating_sub(1)) * iw + (x as usize).min(iw.saturating_sub(1));
                [mx[i], my[i]]
            }
            (None, Some(f)) => f.at(x, y),
            _ => [0.0, 0.0],
        }
    };
    let flow = Motion(&motion);
    match c.e("output") {
        1 | 2 => {
            let colour = c.e("output") == 2;
            let w = img.w;
            img.px.par_chunks_mut(w * 4).enumerate().for_each(|(y, row)| {
                for x in 0..w {
                    let f = flow.at(x as f32 + 0.5, y as f32 + 0.5);
                    let px = if colour { [(0.5 + f[0] / 64.0).clamp(0.0, 1.0), (0.5 + f[1] / 64.0).clamp(0.0, 1.0), 0.5, 1.0] } else { [f[0], f[1], 0.0, 1.0] };
                    row[x * 4..x * 4 + 4].copy_from_slice(&px);
                }
            });
        }
        _ => {
            let shutter = (c.f("shutter") / 100.0).clamp(0.0, 2.0) as f32;
            let n = (c.f("samples").round() as usize).clamp(2, 64);
            let (w, k) = (img.w, 1.0 / n as f32);
            let src = &*a;
            img.px.par_chunks_mut(w * 4).enumerate().for_each(|(y, row)| {
                for x in 0..w {
                    let (cx, cy) = (x as f32 + 0.5, y as f32 + 0.5);
                    let f = flow.at(cx, cy);
                    let mut s = [0.0f32; 4];
                    for i in 0..n {
                        let t = shutter * (i as f32 / (n - 1) as f32 - 0.5);
                        let q = src.sample((cx + t * f[0]) as f64, (cy + t * f[1]) as f64, true);
                        for ch in 0..4 {
                            s[ch] += q[ch];
                        }
                    }
                    row[x * 4..x * 4 + 4].copy_from_slice(&s.map(|v| v * k));
                }
            });
        }
    }
}

fn solid(c: &FxCtx, img: &mut Img) {
    let k = (c.f("opacity") / 100.0).clamp(0.0, 1.0) as f32;
    let col = c.c("color");
    let px = [col[0] * k, col[1] * k, col[2] * k, k];
    img.px.par_chunks_mut(4).for_each(|p| p.copy_from_slice(&px));
}

fn layer_input(c: &FxCtx, img: &mut Img) {
    match c.other_fit("layer", c.e("source") == 0, img.w, img.h, c.e("fit")) {
        Some(o) => *img = o,
        None => img.px.iter_mut().for_each(|v| *v = 0.0),
    }
}

fn fit(src: &Img, w: usize, h: usize) -> Img {
    if src.w == w && src.h == h {
        return src.clone();
    }
    let mut out = Img::new(w, h);
    let (sx, sy) = (src.w as f64 / w.max(1) as f64, src.h as f64 / h.max(1) as f64);
    out.px.par_chunks_mut(w * 4).enumerate().for_each(|(y, row)| {
        for x in 0..w {
            let p = src.sample((x as f64 + 0.5) * sx - 0.5, (y as f64 + 0.5) * sy - 0.5, true);
            row[x * 4..x * 4 + 4].copy_from_slice(&p);
        }
    });
    out
}

fn blend(c: &FxCtx, img: &mut Img) {
    let Some(top) = second() else { return };
    let mut top = fit(&top, img.w, img.h);
    if c.b("swap") {
        std::mem::swap(&mut top, img);
    }
    let mode = c.e("mode");
    let k = (c.f("opacity") / 100.0).clamp(0.0, 1.0) as f32;
    img.px.par_chunks_mut(4).zip(top.px.par_chunks(4)).for_each(|(b, t)| {
        let (ba, ta) = (b[3], t[3] * k);
        let un = |p: &[f32], a: f32, i: usize| if a > 1e-6 { p[i] / a } else { 0.0 };
        if mode == 9 {
            let a = ba + ta * (1.0 - ba);
            for i in 0..3 {
                b[i] += t[i] * k * (1.0 - ba);
            }
            b[3] = a;
            return;
        }
        let mut o = [0.0f32; 4];
        for i in 0..3 {
            let (cb, ct) = (un(b, ba, i), un(t, t[3], i));
            let m = match mode {
                1 => cb + ct,
                2 => cb * ct,
                3 => cb + ct - cb * ct,
                4 => {
                    if cb <= 0.5 {
                        2.0 * cb * ct
                    } else {
                        1.0 - 2.0 * (1.0 - cb) * (1.0 - ct)
                    }
                }
                5 => (cb - ct).abs(),
                6 => (cb - ct).max(0.0),
                7 => cb.max(ct),
                8 => cb.min(ct),
                _ => ct,
            };
            let mixed = if mode == 0 { ct } else { (1.0 - ba) * ct + ba * m };
            o[i] = mixed * ta + b[i] * (1.0 - ta);
        }
        o[3] = ta + ba * (1.0 - ta);
        b.copy_from_slice(&o);
    });
}

fn matte(c: &FxCtx, img: &mut Img) {
    let Some(m) = second() else { return };
    let m = fit(&m, img.w, img.h);
    let (luma, inv) = (c.e("channel") == 1, c.b("invert"));
    img.px.par_chunks_mut(4).zip(m.px.par_chunks(4)).for_each(|(p, q)| {
        let mut a = if luma {
            if q[3] > 1e-6 {
                (0.2126 * q[0] + 0.7152 * q[1] + 0.0722 * q[2]) / q[3] * q[3]
            } else {
                0.0
            }
        } else {
            q[3]
        };
        if inv {
            a = 1.0 - a;
        }
        let a = a.clamp(0.0, 1.0);
        p.iter_mut().for_each(|v| *v *= a);
    });
}

fn displace(c: &FxCtx, img: &mut Img) {
    let Some(m) = second() else { return };
    let m = fit(&m, img.w, img.h);
    let src = img.clone();
    let (ax, ay) = (c.f("amountX") * c.r, c.f("amountY") * c.r);
    let wrap = c.b("wrap");
    let w = img.w;
    let (fw, fh) = (img.w as f64, img.h as f64);
    img.px.par_chunks_mut(w * 4).enumerate().for_each(|(y, row)| {
        for x in 0..w {
            let q = &m.px[(y * w + x) * 4..(y * w + x) * 4 + 4];
            let (r, g) = if q[3] > 1e-6 { (q[0] / q[3], q[1] / q[3]) } else { (0.5, 0.5) };
            let mut sx = x as f64 + (r as f64 - 0.5) * 2.0 * ax;
            let mut sy = y as f64 + (g as f64 - 0.5) * 2.0 * ay;
            if wrap {
                sx = sx.rem_euclid(fw);
                sy = sy.rem_euclid(fh);
            }
            let p = src.sample(sx, sy, false);
            row[x * 4..x * 4 + 4].copy_from_slice(&p);
        }
    });
}

fn transform(c: &FxCtx, img: &mut Img) {
    let src = img.clone();
    let off = c.v2("offset");
    let s = (c.f("scale") / 100.0).max(1e-4);
    let (sn, cs) = (-c.f("rotation").to_radians()).sin_cos();
    let tile = c.b("tile");
    let w = img.w;
    let (fw, fh) = (img.w as f64, img.h as f64);
    let (cx, cy) = (fw / 2.0, fh / 2.0);
    img.px.par_chunks_mut(w * 4).enumerate().for_each(|(y, row)| {
        for x in 0..w {
            let dx = x as f64 + 0.5 - cx - off[0] * c.r;
            let dy = y as f64 + 0.5 - cy - off[1] * c.r;
            let mut sx = (dx * cs - dy * sn) / s + cx - 0.5;
            let mut sy = (dx * sn + dy * cs) / s + cy - 0.5;
            if tile {
                sx = sx.rem_euclid(fw);
                sy = sy.rem_euclid(fh);
            }
            let p = src.sample(sx, sy, false);
            row[x * 4..x * 4 + 4].copy_from_slice(&p);
        }
    });
}

fn nodes(g: &Group) -> Vec<&Group> {
    g.groups().filter(|n| matches!(n.kind, GroupKind::Effect { .. })).collect()
}

pub fn render(ev: &Eval, l: &Layer, g: &Group, base: &FxCtx, img: &mut Img) {
    let GroupKind::Recipe { links, output, .. } = &g.kind else { return };
    let list = nodes(g);
    if list.is_empty() {
        return;
    }
    let out = if list.iter().any(|n| n.uid == *output) { *output } else { list.last().map(|n| n.uid).unwrap_or(0) };
    let input = img.clone();
    let mut done: HashMap<u64, Img> = HashMap::new();
    let mut busy: HashSet<u64> = HashSet::new();
    if let Some(r) = eval_node(ev, l, &list, links, out, base, &input, &mut done, &mut busy) {
        if r.w == img.w && r.h == img.h {
            *img = r;
        } else {
            *img = fit(&r, img.w, img.h);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn eval_node(ev: &Eval, l: &Layer, list: &[&Group], links: &[RecipeLink], uid: u64, base: &FxCtx, input: &Img, done: &mut HashMap<u64, Img>, busy: &mut HashSet<u64>) -> Option<Img> {
    if let Some(i) = done.get(&uid) {
        return Some(i.clone());
    }
    if !busy.insert(uid) {
        return None;
    }
    let node = list.iter().find(|n| n.uid == uid)?;
    let from = |k: u8| links.iter().find(|x| x.to == uid && x.input == k).map(|x| x.from);
    let mut img = match from(0) {
        Some(f) => eval_node(ev, l, list, links, f, base, input, done, busy).unwrap_or_else(|| input.clone()),
        None => input.clone(),
    };
    let mut more: [Option<Img>; 3] = [None, None, None];
    for (k, slot) in more.iter_mut().enumerate() {
        *slot = from(k as u8 + 1).and_then(|f| eval_node(ev, l, list, links, f, base, input, done, busy));
    }
    if node.enabled
        && let GroupKind::Effect { effect } = &node.kind
        && let Some(spec) = super::find(effect)
    {
        let p = super::params_at(ev, l, node);
        let c = FxCtx { p: &p, ..*base };
        let prev = SECOND.with(|s| s.replace(more));
        (spec.render)(&c, &mut img);
        SECOND.with(|s| *s.borrow_mut() = prev);
    }
    busy.remove(&uid);
    done.insert(uid, img.clone());
    Some(img)
}

pub fn builtin() -> Vec<Json> {
    serde_json::from_str::<Json>(include_str!("recipes.json")).ok().and_then(|v| v.as_array().cloned()).unwrap_or_default()
}

pub fn folder() -> std::path::PathBuf {
    crate::render::diskcache::data_dir().join("recipes")
}

pub fn user() -> Vec<(std::path::PathBuf, Json)> {
    let Ok(rd) = std::fs::read_dir(folder()) else { return vec![] };
    let mut v: Vec<(std::path::PathBuf, Json)> = rd
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "fvxrecipe"))
        .filter_map(|p| std::fs::read_to_string(&p).ok().and_then(|t| serde_json::from_str::<Json>(&t).ok()).map(|j| (p, j)))
        .collect();
    v.sort_by(|a, b| a.0.cmp(&b.0));
    v
}

pub fn find_recipe(name: &str) -> Option<Json> {
    let p = std::path::Path::new(name);
    if p.extension().is_some_and(|x| x == "fvxrecipe") && p.is_file() {
        return std::fs::read_to_string(p).ok().and_then(|t| serde_json::from_str(&t).ok());
    }
    let flat = |s: &str| s.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_ascii_lowercase();
    let k = flat(name);
    user().into_iter().map(|x| x.1).chain(builtin()).find(|r| r.get("name").and_then(|n| n.as_str()).is_some_and(|n| flat(n) == k))
}

pub fn describe(r: &Json) -> Json {
    let exposed: Vec<Json> = r["exposed"].as_array().cloned().unwrap_or_default();
    let nodes = r["nodes"].as_array().cloned().unwrap_or_default();
    let param = |e: &Json| -> Json {
        let node = nodes.iter().find(|n| n["key"] == e["node"]);
        let spec = node.and_then(|n| n["effect"].as_str()).and_then(super::find);
        let pk = e["param"].as_str().unwrap_or("");
        let Some(ps) = spec.and_then(|s| s.params.iter().find(|x| x.id == pk || x.name.eq_ignore_ascii_case(pk))) else { return json!({"name": e["name"]}) };
        let set = node.and_then(|n| n["params"].get(ps.id)).cloned();
        let (kind, def) = match &ps.init {
            super::Init::V(v) => (v.kind_name(), value_json(v)),
            super::Init::RelPoint(fx, fy) => ("point", json!({"fractionOfLayer": [fx, fy]})),
            _ => ("other", Json::Null),
        };
        let mut o = json!({"name": e.get("name").cloned().unwrap_or(json!(ps.name)), "type": kind, "default": set.unwrap_or(def)});
        match &ps.ui {
            Ui::Slider { slider_min, slider_max, .. } => {
                o["min"] = json!(slider_min);
                o["max"] = json!(slider_max);
            }
            Ui::Popup { options } => o["options"] = json!(options),
            _ => {}
        }
        o
    };
    json!({
        "name": r["name"],
        "description": r["description"],
        "tags": r["tags"],
        "nodes": nodes.len(),
        "params": exposed.iter().map(param).collect::<Vec<_>>(),
    })
}

fn props_of(g: &Group, out: &mut Vec<Prop>) {
    for c in &g.children {
        match c {
            Node::Prop(p) => out.push(p.clone()),
            Node::Group(s) => props_of(s, out),
        }
    }
}

pub fn name_shader_params(g: &mut Group, keep: &[&str]) {
    if !matches!(&g.kind, GroupKind::Effect { effect } if effect == "fx.recipe.shader") {
        return;
    }
    let Some(Value::Str(code)) = find_prop_mut(g, "code").map(|p| p.value.clone()) else { return };
    let params = super::shader::params_of(&code);
    for i in 0..4 {
        let id = format!("p{}", i + 1);
        let Some(p) = g.children.iter_mut().find_map(|c| match c {
            Node::Prop(p) if p.id == id => Some(p),
            _ => None,
        }) else {
            continue;
        };
        let (lo, hi) = params.get(i).map(|sp| (sp.min.min(sp.max), sp.max.max(sp.min))).unwrap_or((0.0, 1.0));
        if let Ui::Slider { min, max, slider_min, slider_max, .. } = &mut p.ui {
            (*min, *max, *slider_min, *slider_max) = (lo, hi, lo, hi);
        }
        match params.get(i) {
            Some(sp) => {
                p.name = sp.name.clone();
                if !keep.iter().any(|k| *k == id || k.eq_ignore_ascii_case(&sp.name)) {
                    p.value = Value::Num(sp.default);
                    p.default = Value::Num(sp.default);
                }
            }
            None => p.name = format!("Parameter {}", i + 1),
        }
    }
}

fn find_prop_mut<'a>(g: &'a mut Group, id: &str) -> Option<&'a mut Prop> {
    for c in g.children.iter_mut() {
        match c {
            Node::Prop(p) if p.id == id || p.name.eq_ignore_ascii_case(id) => return Some(p),
            Node::Group(s) => {
                if let Some(p) = find_prop_mut(s, id) {
                    return Some(p);
                }
            }
            _ => {}
        }
    }
    None
}

pub fn coerce(current: &Value, ui: &Ui, v: &Json) -> Result<Value, String> {
    let nums = |n: usize| -> Option<Vec<f64>> {
        let a = v.as_array()?;
        (a.len() >= n).then(|| a.iter().filter_map(|x| x.as_f64()).collect::<Vec<f64>>()).filter(|x: &Vec<f64>| x.len() >= n)
    };
    Ok(match current {
        Value::Num(_) => Value::Num(v.as_f64().ok_or("a number")?),
        Value::Bool(_) => Value::Bool(v.as_bool().or_else(|| v.as_f64().map(|x| x != 0.0)).ok_or("true or false")?),
        Value::Enum(_) => match (v.as_u64(), v.as_str()) {
            (Some(i), _) => Value::Enum(i as u32),
            (_, Some(s)) => Value::Enum(ui.options().iter().position(|o| o.eq_ignore_ascii_case(s)).ok_or_else(|| format!("one of {}", ui.options().join(", ")))? as u32),
            _ => return Err("an option name or index".into()),
        },
        Value::Vec2(_) => {
            let a = nums(2).ok_or("[x, y]")?;
            Value::Vec2([a[0], a[1]])
        }
        Value::Vec3(_) => {
            let a = nums(3).ok_or("[x, y, z]")?;
            Value::Vec3([a[0], a[1], a[2]])
        }
        Value::Color(_) => {
            if let Some(s) = v.as_str() {
                let h = s.trim_start_matches('#');
                let p = |i: usize| u8::from_str_radix(h.get(i..i + 2).unwrap_or("ff"), 16).map(|x| x as f64 / 255.0).map_err(|_| "a colour like #ff8800".to_string());
                Value::Color([p(0)?, p(2)?, p(4)?, 1.0])
            } else {
                let a = nums(3).ok_or("[r, g, b] from 0 to 1, or #rrggbb")?;
                Value::Color([a[0], a[1], a[2], a.get(3).copied().unwrap_or(1.0)])
            }
        }
        Value::Str(_) => Value::Str(v.as_str().ok_or("text")?.to_string()),
        Value::Layer(_) if v.is_null() => Value::Layer(None),
        Value::Layer(_) => Value::Layer(Some(v.as_u64().ok_or("a layer id (get_comp lists them) or null")?)),
        other => return Err(format!("a {} value, which recipes cannot set", other.kind_name())),
    })
}

pub fn value_json(v: &Value) -> Json {
    match v {
        Value::Num(x) => json!(x),
        Value::Bool(b) => json!(b),
        Value::Enum(i) => json!(i),
        Value::Vec2(a) => json!(a),
        Value::Vec3(a) => json!(a),
        Value::Color(c) => json!(c),
        Value::Str(s) => json!(s),
        Value::Layer(l) => json!(l),
        _ => Json::Null,
    }
}

pub struct Built {
    pub group: Group,
    pub keys: HashMap<String, u64>,
}

pub fn validate(r: &Json) -> Vec<String> {
    let mut probs = vec![];
    if r.get("schema").and_then(|s| s.as_u64()).is_some_and(|s| s > SCHEMA) {
        probs.push(format!("schema {} is newer than this formvfx reads ({SCHEMA})", r["schema"]));
    }
    let Some(nodes) = r.get("nodes").and_then(|n| n.as_array()) else {
        probs.push("`nodes` must be a list of {key, effect, params?}".into());
        return probs;
    };
    let mesh = r.get("mesh").and_then(Json::as_array).cloned().unwrap_or_default();
    probs.extend(crate::render::meshgraph::validate(&mesh));
    if nodes.is_empty() && !r.get("anchor").is_some_and(Json::is_object) && mesh.is_empty() {
        probs.push("`nodes` is empty (a recipe needs nodes, or an anchor or mesh nodes to apply on their own)".into());
    }
    let mut keys = HashSet::new();
    for (i, n) in nodes.iter().enumerate() {
        let key = n.get("key").and_then(|k| k.as_str()).unwrap_or("");
        if key.is_empty() {
            probs.push(format!("node {i}: give it a `key`"));
        } else if !keys.insert(key.to_string()) {
            probs.push(format!("node {i}: key `{key}` is used twice"));
        }
        let fx = n.get("effect").and_then(|k| k.as_str()).unwrap_or("");
        let Some(spec) = super::find(fx) else {
            probs.push(format!("node `{key}`: no effect `{fx}` (effect.list or proc.nodeKinds show them)"));
            continue;
        };
        if let Some(ps) = n.get("params").and_then(|p| p.as_object()) {
            let named = ps.get("code").and_then(Json::as_str).map(super::shader::params_of).unwrap_or_default();
            for (pk, pv) in ps {
                let alias = named.iter().position(|s| s.name.eq_ignore_ascii_case(pk)).filter(|_| spec.id == "fx.recipe.shader").map(|i| ["p1", "p2", "p3", "p4"][i]);
                let pk = alias.unwrap_or(pk);
                let Some(p) = spec.params.iter().find(|x| x.id == pk || x.name.eq_ignore_ascii_case(pk)) else {
                    probs.push(format!("node `{key}`: {} has no parameter `{pk}` (it has {})", spec.name, spec.params.iter().filter(|x| !matches!(x.ui, Ui::Hidden)).map(|x| x.id).collect::<Vec<_>>().join(", ")));
                    continue;
                };
                if let super::Init::V(cur) = &p.init
                    && let Err(e) = coerce(cur, &p.ui, pv)
                {
                    probs.push(format!("node `{key}`: `{pk}` needs {e}"));
                }
            }
        }
    }
    let effect_of = |k: &str| nodes.iter().find(|n| n["key"] == k).and_then(|n| n["effect"].as_str()).and_then(super::find).map(|s| s.id);
    let mut edges: Vec<(String, String)> = vec![];
    for l in r.get("links").and_then(|l| l.as_array()).cloned().unwrap_or_default() {
        let (f, t) = (l["from"].as_str().unwrap_or(""), l["to"].as_str().unwrap_or(""));
        let input = l.get("input").and_then(|i| i.as_u64()).unwrap_or(0);
        if !keys.contains(f) {
            probs.push(format!("link: no node `{f}` to come from"));
        }
        if !keys.contains(t) {
            probs.push(format!("link: no node `{t}` to go to"));
        }
        if input > 3 {
            probs.push(format!("link into `{t}`: input {input} does not exist (0 is the image a node changes, 1 the second image of a blend, matte, displace or shader node, 2 and 3 a shader's iChannel2 and iChannel3)"));
        } else if input >= 1 && effect_of(t).is_some_and(|id| input > max_input(id)) {
            probs.push(format!("link into `{t}`: image socket {input} is not on that node (input 1 is taken by Blend Inputs, Matte From Input, Displace By Input and GLSL Shader; inputs 2 and 3 only by GLSL Shader)"));
        }
        edges.push((f.to_string(), t.to_string()));
    }
    fn reach(edges: &[(String, String)], from: &str, target: &str, seen: &mut HashSet<String>) -> bool {
        edges.iter().filter(|e| e.0 == from).any(|e| e.1 == target || (seen.insert(e.1.clone()) && reach(edges, &e.1, target, seen)))
    }
    for (f, t) in &edges {
        if f == t || reach(&edges, t, f, &mut HashSet::new()) {
            probs.push(format!("links make a loop through `{f}` and `{t}`"));
            break;
        }
    }
    if let Some(o) = r.get("output").and_then(|o| o.as_str())
        && !keys.contains(o)
    {
        probs.push(format!("output: no node `{o}`"));
    }
    for e in r.get("exposed").and_then(|x| x.as_array()).cloned().unwrap_or_default() {
        let (n, p) = (e["node"].as_str().unwrap_or(""), e["param"].as_str().unwrap_or(""));
        match nodes.iter().find(|x| x["key"] == n).and_then(|x| x["effect"].as_str()).and_then(super::find) {
            None => probs.push(format!("exposed: no node `{n}`")),
            Some(spec) if !spec.params.iter().any(|x| x.id == p || x.name.eq_ignore_ascii_case(p)) => probs.push(format!("exposed: `{n}` has no parameter `{p}`")),
            _ => {}
        }
    }
    let values = r.get("values").and_then(Json::as_array).cloned().unwrap_or_default();
    probs.extend(super::numgraph::validate(&values));
    let vmap: HashMap<String, Json> = values.iter().filter_map(|n| Some((n.get("key")?.as_str()?.to_string(), n.clone()))).collect();
    for b in r.get("binds").and_then(Json::as_array).cloned().unwrap_or_default() {
        let (n, p, v) = (b["node"].as_str().unwrap_or(""), b["param"].as_str().unwrap_or(""), b["value"].as_str().unwrap_or(""));
        let Some(spec) = nodes.iter().find(|x| x["key"] == n).and_then(|x| x["effect"].as_str()).and_then(super::find) else {
            probs.push(format!("bind: no image node `{n}`"));
            continue;
        };
        let Some(par) = spec.params.iter().find(|x| x.id == p || x.name.eq_ignore_ascii_case(p)) else {
            probs.push(format!("bind: `{n}` has no parameter `{p}`"));
            continue;
        };
        let Some(out) = super::numgraph::ty_of(&vmap, v) else {
            probs.push(format!("bind `{n}.{p}`: no value node `{v}`"));
            continue;
        };
        if let super::Init::V(cur) = &par.init
            && let Err(e) = super::numgraph::fits(out, cur, b.get("component").and_then(Json::as_u64).map(|c| c as usize))
        {
            probs.push(format!("bind `{n}.{p}` from `{v}`: {e}"));
        }
    }
    probs
}

pub fn bind_values(r: &Json, group: &mut Group, keys: &HashMap<String, u64>) -> Result<usize, String> {
    let values = r.get("values").and_then(Json::as_array).cloned().unwrap_or_default();
    let mut n = 0;
    for b in r.get("binds").and_then(Json::as_array).cloned().unwrap_or_default() {
        let (node, param, v) = (b["node"].as_str().unwrap_or(""), b["param"].as_str().unwrap_or(""), b["value"].as_str().unwrap_or(""));
        let uid = keys.get(node).copied().ok_or_else(|| format!("bind: no node `{node}`"))?;
        let g = group.groups_mut().find(|g| g.uid == uid).ok_or("bind: the node is gone")?;
        let p = find_prop_mut(g, param).ok_or_else(|| format!("bind: `{node}` has no parameter `{param}`"))?;
        let text = super::numgraph::expression(&values, v, &p.value, b.get("component").and_then(Json::as_u64).map(|c| c as usize)).map_err(|e| format!("bind `{node}.{param}`: {e}"))?;
        p.expr = Some(crate::model::prop::Expr { text, enabled: true });
        n += 1;
    }
    Ok(n)
}

pub fn build(r: &Json, ids: &mut Ids, size: [f64; 2], values: Option<&serde_json::Map<String, Json>>) -> Result<Built, Vec<String>> {
    let probs = validate(r);
    if !probs.is_empty() {
        return Err(probs);
    }
    let mut keys = HashMap::new();
    let gid = ids.next();
    let mut children = vec![];
    for n in r["nodes"].as_array().cloned().unwrap_or_default() {
        let key = n["key"].as_str().unwrap_or("").to_string();
        let spec = super::find(n["effect"].as_str().unwrap_or("")).ok_or_else(|| vec![format!("node `{key}`: effect vanished")])?;
        let name = n.get("name").and_then(|x| x.as_str()).filter(|s| !s.is_empty()).unwrap_or(spec.name).to_string();
        let mut g = super::instance(spec, ids, &name, size);
        if let Some(code) = n.get("params").and_then(|p| p.get("code"))
            && let Some(p) = find_prop_mut(&mut g, "code")
        {
            p.value = coerce(&p.value, &p.ui, code).map_err(|e| vec![format!("node `{key}`: `code` needs {e}")])?;
        }
        name_shader_params(&mut g, &[]);
        if let Some(ps) = n.get("params").and_then(|p| p.as_object()) {
            for (pk, pv) in ps {
                if let Some(p) = find_prop_mut(&mut g, pk) {
                    let v = coerce(&p.value, &p.ui, pv).map_err(|e| vec![format!("node `{key}`: `{pk}` needs {e}")])?;
                    p.value = v;
                }
            }
        }
        keys.insert(key, g.uid);
        children.push(Node::Group(g));
    }
    let uid = |k: &str| keys.get(k).copied().unwrap_or(0);
    let chained: Vec<Json> = r["nodes"].as_array().map(|ns| ns.windows(2).map(|w| json!({"from": w[0]["key"], "to": w[1]["key"]})).collect()).unwrap_or_default();
    let listed = if r.get("links").is_none() { chained } else { r["links"].as_array().cloned().unwrap_or_default() };
    let links: Vec<RecipeLink> = listed.iter().map(|l| RecipeLink { from: uid(l["from"].as_str().unwrap_or("")), to: uid(l["to"].as_str().unwrap_or("")), input: l.get("input").and_then(|i| i.as_u64()).unwrap_or(0) as u8 }).collect();
    let exposed: Vec<RecipeExposed> = r["exposed"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .iter()
        .map(|e| RecipeExposed { node: uid(e["node"].as_str().unwrap_or("")), param: e["param"].as_str().unwrap_or("").to_string(), name: e.get("name").and_then(|n| n.as_str()).unwrap_or(e["param"].as_str().unwrap_or("")).to_string() })
        .collect();
    let output = r.get("output").and_then(|o| o.as_str()).map(uid).unwrap_or(0);
    let name = r.get("name").and_then(|n| n.as_str()).unwrap_or("Recipe").to_string();
    let mut group = Group::new(gid, "fx.recipe", &name, GroupKind::Recipe { recipe: name.clone(), links, output, exposed: exposed.clone(), description: r.get("description").and_then(|d| d.as_str()).unwrap_or("").to_string() }).with(children);
    bind_values(r, &mut group, &keys).map_err(|e| vec![e])?;
    if let Some(vals) = values {
        set_exposed(&mut group, vals).map_err(|e| vec![e])?;
    }
    Ok(Built { group, keys })
}

pub fn set_exposed(group: &mut Group, vals: &serde_json::Map<String, Json>) -> Result<(), String> {
    let GroupKind::Recipe { exposed, .. } = &group.kind else { return Err("not a recipe".into()) };
    let exposed = exposed.clone();
    for (k, v) in vals {
        let e = exposed.iter().find(|e| e.name.eq_ignore_ascii_case(k) || e.param == *k).ok_or_else(|| format!("the recipe has no parameter `{k}` (it has {})", exposed.iter().map(|e| e.name.as_str()).collect::<Vec<_>>().join(", ")))?;
        let node = group.groups_mut().find(|g| g.uid == e.node).ok_or("an exposed parameter's node is gone")?;
        let p = find_prop_mut(node, &e.param).ok_or("an exposed parameter is gone")?;
        p.value = coerce(&p.value, &p.ui, v).map_err(|m| format!("`{k}` needs {m}"))?;
    }
    Ok(())
}

pub fn capture(g: &Group) -> Json {
    let (name, links, output, exposed, description) = match &g.kind {
        GroupKind::Recipe { recipe, links, output, exposed, description } => (if recipe.is_empty() { g.name.clone() } else { recipe.clone() }, links.clone(), *output, exposed.clone(), description.clone()),
        _ => (g.name.clone(), vec![], 0, vec![], String::new()),
    };
    let mut keys: HashMap<u64, String> = HashMap::new();
    let mut used = HashSet::new();
    let mut nodes = vec![];
    let mut prev: Option<u64> = None;
    let mut chain = vec![];
    let mut values: Vec<Json> = vec![];
    let mut binds: Vec<Json> = vec![];
    let list: Vec<&Group> = if matches!(g.kind, GroupKind::Recipe { .. }) { nodes_of(g) } else { g.groups().filter(|x| matches!(x.kind, GroupKind::Effect { .. })).collect() };
    for n in list {
        let GroupKind::Effect { effect } = &n.kind else { continue };
        let base: String = n.name.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '_' }).collect::<String>().trim_matches('_').to_string();
        let mut key = if base.is_empty() { "node".to_string() } else { base };
        let stem = key.clone();
        let mut i = 2;
        while !used.insert(key.clone()) {
            key = format!("{stem}_{i}");
            i += 1;
        }
        keys.insert(n.uid, key.clone());
        let mut ps = Vec::new();
        props_of(n, &mut ps);
        for p in &ps {
            if let Some(gj) = p.expr.as_ref().filter(|x| x.enabled).and_then(|x| super::numgraph::read_mark(&x.text)) {
                let out = merge_values(&mut values, &gj);
                let mut b = json!({"node": key, "param": p.id, "value": out});
                if let Some(c) = gj.get("component") {
                    b["component"] = c.clone();
                }
                binds.push(b);
            }
        }
        let mut params = serde_json::Map::new();
        for p in ps.iter().filter(|p| p.value != p.default && !matches!(p.ui, Ui::Hidden)) {
            let v = value_json(&p.value);
            if !v.is_null() {
                params.insert(p.id.clone(), v);
            }
        }
        nodes.push(json!({"key": key, "effect": effect, "name": n.name, "params": params}));
        if let Some(p) = prev {
            chain.push((p, n.uid));
        }
        prev = Some(n.uid);
    }
    let links: Vec<Json> = if matches!(g.kind, GroupKind::Recipe { .. }) {
        links.iter().filter_map(|l| Some(json!({"from": keys.get(&l.from)?, "to": keys.get(&l.to)?, "input": l.input}))).collect()
    } else {
        chain.iter().filter_map(|(a, b)| Some(json!({"from": keys.get(a)?, "to": keys.get(b)?, "input": 0}))).collect()
    };
    let mut r = json!({"schema": SCHEMA, "name": name, "description": description, "tags": [], "nodes": nodes, "links": links, "exposed": exposed.iter().filter_map(|e| Some(json!({"node": keys.get(&e.node)?, "param": e.param, "name": e.name}))).collect::<Vec<_>>()});
    if let Some(o) = keys.get(&output) {
        r["output"] = json!(o);
    } else if let Some(last) = prev.and_then(|p| keys.get(&p)) {
        r["output"] = json!(last);
    }
    if !binds.is_empty() {
        r["values"] = json!(values);
        r["binds"] = json!(binds);
    }
    r
}

pub fn merge_values(into: &mut Vec<Json>, graph: &Json) -> String {
    let nodes = graph.get("values").and_then(Json::as_array).cloned().unwrap_or_default();
    let out = graph.get("output").and_then(Json::as_str).unwrap_or("").to_string();
    let clash = nodes.iter().any(|n| into.iter().any(|m| m["key"] == n["key"] && m != n));
    if !clash {
        for n in nodes {
            if !into.contains(&n) {
                into.push(n);
            }
        }
        return out;
    }
    let mut i = 2;
    while into.iter().any(|m| m["key"].as_str().is_some_and(|k| k.starts_with(&format!("g{i}_")))) {
        i += 1;
    }
    let pre = format!("g{i}_");
    let keys: HashSet<String> = nodes.iter().filter_map(|n| n["key"].as_str().map(str::to_string)).collect();
    for mut n in nodes {
        if let Some(o) = n.as_object_mut() {
            for (k, v) in o.iter_mut() {
                if let Some(s) = v.as_str().filter(|s| k != "op" && k != "fn" && keys.contains(*s)).map(str::to_string) {
                    *v = json!(format!("{pre}{s}"));
                }
            }
        }
        into.push(n);
    }
    format!("{pre}{out}")
}

pub fn nodes_of(g: &Group) -> Vec<&Group> {
    nodes(g)
}
