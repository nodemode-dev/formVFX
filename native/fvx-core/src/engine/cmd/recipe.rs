use serde_json::{Value as Json, json};

use crate::effects::{self, recipe};
use crate::engine::{Engine, Res, pb, pf, ps, pu};
use crate::model::prop::{Group, GroupKind, Node, RecipeExposed, RecipeLink};

fn recipe_uid(e: &Engine, cid: u64, lid: u64, p: &Json) -> Result<u64, String> {
    let l = e.layer_ref(cid, lid)?;
    let fx = l.effects().ok_or("this layer has no effects")?;
    let list: Vec<&Group> = fx.groups().filter(|g| matches!(g.kind, GroupKind::Recipe { .. })).collect();
    match p.get("recipe") {
        Some(Json::Number(n)) => list.iter().find(|g| Some(g.uid) == n.as_u64()).map(|g| g.uid).ok_or_else(|| format!("no recipe {n} on {}", l.name)),
        Some(Json::String(s)) => list.iter().find(|g| g.name.eq_ignore_ascii_case(s)).map(|g| g.uid).ok_or_else(|| format!("no recipe \"{s}\" on {}", l.name)),
        _ => match list.as_slice() {
            [one] => Ok(one.uid),
            [] => Err(format!("{} has no recipe (recipe.apply or recipe.build adds one)", l.name)),
            _ => Err(format!("{} has {} recipes; pass `recipe` (uid or name)", l.name, list.len())),
        },
    }
}

fn group_mut(e: &mut Engine, cid: u64, lid: u64, uid: u64) -> Result<&mut Group, String> {
    let l = e.layer_mut(cid, lid)?;
    let fx = l.props.sub_mut("effects").ok_or("this layer cannot take effects")?;
    fx.groups_mut().find(|g| g.uid == uid).ok_or_else(|| "the recipe is gone".to_string())
}

fn node_uid(g: &Group, v: Option<&Json>, what: &str) -> Result<u64, String> {
    let nodes = recipe::nodes_of(g);
    match v {
        Some(Json::Number(n)) => nodes.iter().find(|x| Some(x.uid) == n.as_u64()).map(|x| x.uid).ok_or_else(|| format!("{what}: no node {n} in the recipe")),
        Some(Json::String(s)) => nodes.iter().find(|x| x.name.eq_ignore_ascii_case(s)).map(|x| x.uid).ok_or_else(|| format!("{what}: no node \"{s}\" in the recipe (proc.graph lists them)")),
        _ => Err(format!("pass `{what}` (a node uid or name; proc.graph lists them)")),
    }
}

fn graph_json(g: &Group, e: &Engine, cid: u64, lid: u64) -> Json {
    let GroupKind::Recipe { recipe: name, links, output, exposed, description } = &g.kind else { return Json::Null };
    let l = e.layer_ref(cid, lid).ok();
    let comp = e.project.comp(cid);
    let nodes: Vec<Json> = recipe::nodes_of(g)
        .iter()
        .map(|n| {
            let GroupKind::Effect { effect } = &n.kind else { return Json::Null };
            let params = match (l, comp) {
                (Some(l), Some(c)) => {
                    let ev = crate::eval::Eval::new(&e.project, cid, c, e.time_of(cid));
                    let mut m = serde_json::Map::new();
                    for (k, v) in effects::params_at(&ev, l, n) {
                        let j = recipe::value_json(&v);
                        if !j.is_null() && k != "plugin" {
                            m.insert(k, j);
                        }
                    }
                    Json::Object(m)
                }
                _ => Json::Null,
            };
            json!({"uid": n.uid, "name": n.name, "effect": effect, "enabled": n.enabled, "takesSecondInput": recipe::takes_second(effect), "params": params})
        })
        .collect();
    json!({"uid": g.uid, "name": name, "description": description, "nodes": nodes, "links": links, "output": output, "exposed": exposed})
}

pub fn node_kinds(_: &mut Engine, p: &Json) -> Res {
    let q = ps(p, "search").unwrap_or("").to_ascii_lowercase();
    let cat = ps(p, "category").unwrap_or("").to_ascii_lowercase();
    let rows: Vec<Json> = effects::all()
        .iter()
        .filter(|s| effects::listed(s) && !effects::passive(s.id) && s.category != "Obsolete")
        .filter(|s| cat.is_empty() || s.category.to_ascii_lowercase() == cat)
        .filter(|s| q.is_empty() || s.name.to_ascii_lowercase().contains(&q) || s.id.to_ascii_lowercase().contains(&q))
        .map(|s| json!({"id": s.id, "name": s.name, "category": s.category, "takesSecondInput": recipe::takes_second(s.id), "params": s.params.iter().filter(|x| !matches!(x.ui, crate::model::prop::Ui::Hidden) && !matches!(x.init, effects::Init::Group)).map(|x| x.id).collect::<Vec<_>>()}))
        .collect();
    Ok(json!({"count": rows.len(), "nodes": rows, "note": "Any effect is a node. Recipe Nodes (Transparent, Blend Inputs, Matte From Input, Displace By Input, Transform Image, GLSL Shader) exist for graphs; input 1 of Blend, Matte, Displace and GLSL Shader takes a second image."}))
}

pub fn graph(e: &mut Engine, p: &Json) -> Res {
    let (cid, lid) = e.layer_param(p)?;
    let uid = recipe_uid(e, cid, lid, p)?;
    let l = e.layer_ref(cid, lid)?;
    let g = l.effects().and_then(|fx| fx.groups().find(|g| g.uid == uid)).ok_or("the recipe is gone")?;
    Ok(graph_json(g, e, cid, lid))
}

fn size_of(e: &Engine, cid: u64, lid: u64) -> Result<[f64; 2], String> {
    let c = e.project.comp(cid).ok_or("no comp")?;
    let l = c.layer(lid).ok_or("no layer")?;
    let s = e.project.source_size(l, c);
    Ok([s.0, s.1])
}

pub fn add(e: &mut Engine, p: &Json) -> Res {
    let (cid, lid) = e.layer_param(p)?;
    let uid = recipe_uid(e, cid, lid, p)?;
    let key = ps(p, "effect").ok_or("pass `effect` (any effect id or name; proc.nodeKinds lists them)")?;
    let spec = effects::find(key).ok_or_else(|| format!("no effect `{key}`"))?;
    let size = size_of(e, cid, lid)?;
    let mut node = {
        let pj = e.proj();
        let mut ids = pj.ids();
        effects::instance(spec, &mut ids, ps(p, "name").unwrap_or(spec.name), size)
    };
    if let Some(vals) = p.get("params").and_then(Json::as_object) {
        set_params(&mut node, vals)?;
    }
    let nid = node.uid;
    let from = p.get("from").cloned();
    let g = group_mut(e, cid, lid, uid)?;
    let link_from = match &from {
        Some(v) => Some(node_uid(g, Some(v), "from")?),
        None => None,
    };
    g.children.push(Node::Group(node));
    if let GroupKind::Recipe { links, output, .. } = &mut g.kind {
        if let Some(f) = link_from {
            links.push(RecipeLink { from: f, to: nid, input: 0 });
        }
        if pb(p, "output").unwrap_or(true) {
            *output = nid;
        }
    }
    e.set_label("Add Recipe Node");
    Ok(json!({"node": nid}))
}

fn set_params(node: &mut Group, vals: &serde_json::Map<String, Json>) -> Result<(), String> {
    let name = node.name.clone();
    for (k, v) in vals {
        let p = find_prop(node, k).ok_or_else(|| format!("{name} has no parameter `{k}`"))?;
        p.value = recipe::coerce(&p.value, &p.ui, v).map_err(|m| format!("`{k}` needs {m}"))?;
        if k == "code"
            && let crate::model::Value::Str(code) = &p.value
        {
            effects::shader::check(code).map_err(|m| format!("the shader does not compile: {m}"))?;
        }
    }
    Ok(())
}

fn find_prop<'a>(g: &'a mut Group, id: &str) -> Option<&'a mut crate::model::prop::Prop> {
    for c in g.children.iter_mut() {
        match c {
            Node::Prop(p) if p.id == id || p.name.eq_ignore_ascii_case(id) => return Some(p),
            Node::Group(s) => {
                if let Some(p) = find_prop(s, id) {
                    return Some(p);
                }
            }
            _ => {}
        }
    }
    None
}

pub fn remove(e: &mut Engine, p: &Json) -> Res {
    let (cid, lid) = e.layer_param(p)?;
    let uid = recipe_uid(e, cid, lid, p)?;
    let g = group_mut(e, cid, lid, uid)?;
    let nid = node_uid(g, p.get("node"), "node")?;
    g.children.retain(|c| !matches!(c, Node::Group(x) if x.uid == nid));
    if let GroupKind::Recipe { links, output, exposed, .. } = &mut g.kind {
        let into: Option<u64> = links.iter().find(|l| l.to == nid && l.input == 0).map(|l| l.from);
        for l in links.iter_mut() {
            if l.from == nid
                && let Some(f) = into
            {
                l.from = f;
            }
        }
        links.retain(|l| l.from != nid && l.to != nid);
        exposed.retain(|x| x.node != nid);
        if *output == nid {
            *output = into.unwrap_or(0);
        }
    }
    e.set_label("Remove Recipe Node");
    Ok(json!({"removed": nid}))
}

fn reaches(links: &[RecipeLink], from: u64, to: u64) -> bool {
    let mut stack = vec![from];
    let mut seen = std::collections::HashSet::new();
    while let Some(n) = stack.pop() {
        if n == to {
            return true;
        }
        if seen.insert(n) {
            stack.extend(links.iter().filter(|l| l.from == n).map(|l| l.to));
        }
    }
    false
}

pub fn connect(e: &mut Engine, p: &Json) -> Res {
    let (cid, lid) = e.layer_param(p)?;
    let uid = recipe_uid(e, cid, lid, p)?;
    let g = group_mut(e, cid, lid, uid)?;
    let f = node_uid(g, p.get("from"), "from")?;
    let t = node_uid(g, p.get("to"), "to")?;
    let input = pu(p, "input").unwrap_or(0) as u8;
    let effect = recipe::nodes_of(g).iter().find(|n| n.uid == t).and_then(|n| match &n.kind {
        GroupKind::Effect { effect } => Some(effect.clone()),
        _ => None,
    });
    if input > 1 || (input == 1 && !effect.as_deref().is_some_and(recipe::takes_second)) {
        return Err("input 0 is the image a node changes; input 1 is the second image, taken only by Blend Inputs, Matte From Input, Displace By Input and GLSL Shader".into());
    }
    let GroupKind::Recipe { links, .. } = &mut g.kind else { return Err("not a recipe".into()) };
    if f == t || reaches(links, t, f) {
        return Err("that link would make a loop".into());
    }
    links.retain(|l| !(l.to == t && l.input == input));
    links.push(RecipeLink { from: f, to: t, input });
    e.set_label("Connect Recipe Nodes");
    Ok(json!({"from": f, "to": t, "input": input}))
}

pub fn disconnect(e: &mut Engine, p: &Json) -> Res {
    let (cid, lid) = e.layer_param(p)?;
    let uid = recipe_uid(e, cid, lid, p)?;
    let g = group_mut(e, cid, lid, uid)?;
    let t = node_uid(g, p.get("to"), "to")?;
    let input = pu(p, "input").unwrap_or(0) as u8;
    let GroupKind::Recipe { links, .. } = &mut g.kind else { return Err("not a recipe".into()) };
    let n = links.len();
    links.retain(|l| !(l.to == t && l.input == input));
    let removed = n - links.len();
    e.set_label("Disconnect Recipe Nodes");
    Ok(json!({"removed": removed}))
}

pub fn set(e: &mut Engine, p: &Json) -> Res {
    let (cid, lid) = e.layer_param(p)?;
    let uid = recipe_uid(e, cid, lid, p)?;
    let g = group_mut(e, cid, lid, uid)?;
    if let Some(vals) = p.get("exposed").and_then(Json::as_object) {
        recipe::set_exposed(g, vals)?;
    }
    if p.get("node").is_some() {
        let nid = node_uid(g, p.get("node"), "node")?;
        let node = g.groups_mut().find(|x| x.uid == nid).ok_or("no node")?;
        if let Some(on) = pb(p, "enabled") {
            node.enabled = on;
        }
        if let Some(vals) = p.get("params").and_then(Json::as_object) {
            set_params(node, vals)?;
        }
    }
    if let Some(o) = p.get("output").filter(|v| !v.is_null()) {
        let nid = node_uid(g, Some(o), "output")?;
        if let GroupKind::Recipe { output, .. } = &mut g.kind {
            *output = nid;
        }
    }
    if let Some(d) = ps(p, "description")
        && let GroupKind::Recipe { description, .. } = &mut g.kind
    {
        *description = d.to_string();
    }
    e.set_label("Set Recipe");
    Ok(json!({"recipe": uid}))
}

pub fn expose(e: &mut Engine, p: &Json) -> Res {
    let (cid, lid) = e.layer_param(p)?;
    let uid = recipe_uid(e, cid, lid, p)?;
    let g = group_mut(e, cid, lid, uid)?;
    let nid = node_uid(g, p.get("node"), "node")?;
    let param = ps(p, "param").ok_or("pass `param` (a parameter id of the node)")?.to_string();
    let node_name = {
        let node = g.groups_mut().find(|x| x.uid == nid).ok_or("no node")?;
        if find_prop(node, &param).is_none() {
            return Err(format!("{} has no parameter `{param}`", node.name));
        }
        node.name.clone()
    };
    let name = ps(p, "name").map(str::to_string).unwrap_or_else(|| format!("{node_name} {param}"));
    let GroupKind::Recipe { exposed, .. } = &mut g.kind else { return Err("not a recipe".into()) };
    exposed.retain(|x| !(x.node == nid && x.param == param));
    if !pb(p, "remove").unwrap_or(false) {
        exposed.push(RecipeExposed { node: nid, param, name: name.clone() });
    }
    let count = exposed.len();
    e.set_label("Expose Recipe Parameter");
    Ok(json!({"exposed": count}))
}

pub fn preview(e: &mut Engine, p: &Json) -> Res {
    let (cid, lid) = e.layer_param(p)?;
    let uid = recipe_uid(e, cid, lid, p)?;
    let node = {
        let l = e.layer_ref(cid, lid)?;
        let g = l.effects().and_then(|fx| fx.groups().find(|g| g.uid == uid)).ok_or("the recipe is gone")?;
        match p.get("node") {
            Some(v) => Some(node_uid(g, Some(v), "node")?),
            None => None,
        }
    };
    let orig = e.project.clone();
    {
        if let Some(c) = e.proj().comp_mut(cid) {
            for l in c.layers.iter_mut() {
                l.switches.solo = l.id == lid;
            }
        }
        if let Some(n) = node
            && let Ok(g) = group_mut(e, cid, lid, uid)
            && let GroupKind::Recipe { output, .. } = &mut g.kind
        {
            *output = n;
        }
    }
    let max = pu(p, "maxSide").unwrap_or(320).clamp(32, 2048);
    let mut fp = json!({"comp": cid, "maxSide": max, "display": false});
    if let Some(t) = pf(p, "time") {
        fp["time"] = json!(t);
    }
    let job = crate::engine::state::FrameJob::from_params(e, &fp);
    e.project = orig;
    let (w, h, px) = job?.run();
    use image::ImageEncoder;
    let mut out = Vec::new();
    image::codecs::png::PngEncoder::new(&mut out).write_image(&px, w, h, image::ExtendedColorType::Rgba8).map_err(|x| x.to_string())?;
    let shader = effects::shader::error();
    Ok(json!({"width": w, "height": h, "png": crate::engine::lottie::b64(&out), "shaderError": shader}))
}

pub fn list(e: &mut Engine, p: &Json) -> Res {
    let q = ps(p, "search").unwrap_or("").to_ascii_lowercase();
    let tag = ps(p, "tag").unwrap_or("").to_ascii_lowercase();
    let keep = |r: &Json| {
        let text = format!("{} {} {}", r["name"].as_str().unwrap_or(""), r["description"].as_str().unwrap_or(""), r["tags"]).to_ascii_lowercase();
        (q.is_empty() || text.contains(&q)) && (tag.is_empty() || r["tags"].as_array().is_some_and(|t| t.iter().any(|x| x.as_str().is_some_and(|s| s.eq_ignore_ascii_case(&tag)))))
    };
    let row = |r: &Json, source: &str| json!({"name": r["name"], "description": r["description"], "tags": r["tags"], "source": source, "params": r["exposed"].as_array().map(|a| a.iter().map(|x| x["name"].clone()).collect::<Vec<_>>()).unwrap_or_default()});
    let mut rows: Vec<Json> = recipe::user().iter().filter(|(_, r)| keep(r)).map(|(path, r)| {
        let mut o = row(r, "library");
        o["path"] = json!(path.to_string_lossy());
        o
    }).collect();
    rows.extend(recipe::builtin().iter().filter(|r| keep(r)).map(|r| row(r, "built-in")));
    let mut here = vec![];
    for item in &e.project.items {
        let crate::model::ItemKind::Comp(c) = &item.kind else { continue };
        for l in &c.layers {
            for g in l.effects().map(|fx| fx.groups().filter(|g| matches!(g.kind, GroupKind::Recipe { .. })).collect::<Vec<_>>()).unwrap_or_default() {
                here.push(json!({"comp": item.id, "layer": l.id, "layerName": l.name, "recipe": g.uid, "name": g.name}));
            }
        }
    }
    Ok(json!({"recipes": rows, "inProject": here, "folder": recipe::folder().to_string_lossy()}))
}

fn resolve(p: &Json) -> Result<Json, String> {
    match p.get("recipe") {
        Some(Json::Object(_)) => Ok(p["recipe"].clone()),
        Some(Json::String(s)) => recipe::find_recipe(s).ok_or_else(|| format!("no recipe \"{s}\" (recipe.list shows them)")),
        _ => Err("pass `recipe`: a name from recipe.list, a .fvxrecipe path, or a whole recipe object".into()),
    }
}

pub fn describe(_: &mut Engine, p: &Json) -> Res {
    Ok(recipe::describe(&resolve(p)?))
}

fn shader_problems(r: &Json) -> Vec<String> {
    r["nodes"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .iter()
        .filter(|n| n["effect"].as_str().and_then(effects::find).is_some_and(|s| s.id == "fx.recipe.shader"))
        .filter_map(|n| n["params"]["code"].as_str().and_then(|c| effects::shader::check(c).err()).map(|m| format!("node `{}`: the shader does not compile: {m}", n["key"].as_str().unwrap_or(""))))
        .collect()
}

pub fn validate(_: &mut Engine, p: &Json) -> Res {
    let r = resolve(p)?;
    let mut probs = recipe::validate(&r);
    probs.extend(shader_problems(&r));
    Ok(json!({"ok": probs.is_empty(), "problems": probs}))
}

fn apply_to(e: &mut Engine, p: &Json, r: &Json, label: &str) -> Res {
    let mut probs = shader_problems(r);
    if !probs.is_empty() {
        return Err(probs.join("; "));
    }
    let (cid, ids) = e.layers_param(p)?;
    if ids.is_empty() {
        return Err("select a layer, or pass `layer` or `layers`".into());
    }
    let vals = p.get("params").and_then(Json::as_object).cloned();
    let mut out = vec![];
    for lid in ids {
        let size = size_of(e, cid, lid)?;
        let built = {
            let pj = e.proj();
            let mut ids_ = pj.ids();
            recipe::build(r, &mut ids_, size, vals.as_ref())
        };
        let built = match built {
            Ok(b) => b,
            Err(errs) => {
                probs.extend(errs);
                return Err(probs.join("; "));
            }
        };
        let empty = built.group.groups().next().is_none();
        let uid = if empty { Json::Null } else { json!(built.group.uid) };
        let keys = built.keys.clone();
        if !empty {
            let l = e.layer_mut(cid, lid)?;
            let fx = l.props.sub_mut("effects").ok_or("this layer cannot take effects")?;
            if pb(p, "replaceEffects").unwrap_or(false) {
                fx.children.clear();
            }
            if pb(p, "first").unwrap_or(false) {
                fx.children.insert(0, Node::Group(built.group));
            } else {
                fx.children.push(Node::Group(built.group));
            }
        }
        let mut row = json!({"layer": lid, "recipe": uid, "nodes": keys});
        if let Some(a) = r.get("anchor").filter(|a| a.is_object()) {
            let mut q = a.clone();
            q["layers"] = json!([lid]);
            q["comp"] = json!(cid);
            row["anchor"] = super::responsive::anchor_to_frame(e, &q)?["layers"][0]["anchor"].clone();
        }
        out.push(row);
    }
    e.set_label(label);
    e.frontend("effects.refresh", json!({}));
    Ok(json!({"applied": out}))
}

pub fn apply(e: &mut Engine, p: &Json) -> Res {
    let r = resolve(p)?;
    let name = r["name"].as_str().unwrap_or("Recipe").to_string();
    apply_to(e, p, &r, &format!("Apply Recipe {name}"))
}

pub fn build(e: &mut Engine, p: &Json) -> Res {
    let r = p.get("recipe").filter(|v| v.is_object()).cloned().ok_or("pass `recipe`: {name?, nodes: [{key, effect, name?, params?}], links?: [{from, to, input?}], output?, exposed?: [{node, param, name?}]}")?;
    let mut probs = recipe::validate(&r);
    probs.extend(shader_problems(&r));
    if !probs.is_empty() {
        return Err(format!("nothing was applied; fix these and send the recipe again: {}", probs.join("; ")));
    }
    apply_to(e, p, &r, "Build Recipe")
}

pub fn new_layer(e: &mut Engine, p: &Json) -> Res {
    let name = ps(p, "name").unwrap_or("Procedural").to_string();
    let r = crate::engine::cmd::layer::new_solid(e, &json!({"name": name, "color": [0.0, 0.0, 0.0], "comp": p.get("comp")}))?;
    let lid = r["layer"].as_u64().ok_or("no layer")?;
    let cid = e.comp_id(p.get("comp"))?;
    let rec = match p.get("recipe") {
        Some(_) => resolve(p)?,
        None => json!({"schema": recipe::SCHEMA, "name": name, "nodes": [{"key": "clear", "effect": "fx.recipe.clear"}], "links": [], "output": "clear"}),
    };
    let mut q = p.clone();
    q["layer"] = json!(lid);
    q["comp"] = json!(cid);
    let applied = apply_to(e, &q, &rec, "New Procedural Layer")?;
    e.set_label("New Procedural Layer");
    Ok(json!({"layer": lid, "applied": applied["applied"]}))
}

pub fn save(e: &mut Engine, p: &Json) -> Res {
    let (cid, lid) = e.layer_param(p)?;
    let r = capture_from(e, cid, lid, p)?;
    write_library(r, p)
}

fn capture_from(e: &Engine, cid: u64, lid: u64, p: &Json) -> Result<Json, String> {
    let l = e.layer_ref(cid, lid)?;
    let fx = l.effects().ok_or("this layer has no effects")?;
    let has_recipe = fx.groups().any(|g| matches!(g.kind, GroupKind::Recipe { .. }));
    let mut out = if has_recipe || p.get("recipe").is_some() {
        let uid = recipe_uid(e, cid, lid, p)?;
        let g = fx.groups().find(|g| g.uid == uid).ok_or("the recipe is gone")?;
        recipe::capture(g)
    } else {
        recipe::capture(fx)
    };
    if let Some(a) = &l.frame_anchor
        && p.get("withAnchor").and_then(Json::as_bool).unwrap_or(true)
    {
        let mut j = super::responsive::anchor_json(a);
        if let Some(o) = j.as_object_mut() {
            o.remove("designSize");
        }
        out["anchor"] = j;
    }
    Ok(out)
}

fn write_library(mut r: Json, p: &Json) -> Res {
    if let Some(n) = ps(p, "name") {
        r["name"] = json!(n);
    }
    if let Some(d) = ps(p, "description") {
        r["description"] = json!(d);
    }
    if let Some(t) = p.get("tags").filter(|t| t.is_array()) {
        r["tags"] = t.clone();
    }
    let name = r["name"].as_str().unwrap_or("Recipe").to_string();
    let file: String = name.chars().map(|c| if c.is_alphanumeric() || c == ' ' || c == '-' || c == '_' { c } else { '_' }).collect();
    let dir = recipe::folder();
    std::fs::create_dir_all(&dir).map_err(|x| format!("{}: {x}", dir.display()))?;
    let path = match ps(p, "path") {
        Some(f) => std::path::PathBuf::from(f),
        None => dir.join(format!("{}.fvxrecipe", file.trim())),
    };
    if path.exists() && !pb(p, "overwrite").unwrap_or(false) && ps(p, "path").is_none() {
        return Err(format!("{} already exists; pass overwrite: true or another name", path.display()));
    }
    std::fs::write(&path, serde_json::to_string_pretty(&r).unwrap_or_default()).map_err(|x| format!("{}: {x}", path.display()))?;
    Ok(json!({"path": path.to_string_lossy(), "recipe": recipe::describe(&r)}))
}

pub fn export(e: &mut Engine, p: &Json) -> Res {
    ps(p, "path").ok_or("pass `path` (where to write the .fvxrecipe file)")?;
    let r = match p.get("recipe") {
        Some(Json::String(s)) if recipe::find_recipe(s).is_some() && p.get("layer").is_none() => recipe::find_recipe(s).unwrap_or_default(),
        _ => {
            let (cid, lid) = e.layer_param(p)?;
            capture_from(e, cid, lid, p)?
        }
    };
    let mut q = p.clone();
    q["overwrite"] = json!(true);
    write_library(r, &q)
}

pub fn import(_: &mut Engine, p: &Json) -> Res {
    let path = ps(p, "path").ok_or("pass `path` (a .fvxrecipe file)")?;
    let text = std::fs::read_to_string(path).map_err(|x| format!("{path}: {x}"))?;
    let r: Json = serde_json::from_str(&text).map_err(|x| format!("{path}: not a recipe file ({x})"))?;
    let probs = recipe::validate(&r);
    if !probs.is_empty() {
        return Err(format!("{path}: {}", probs.join("; ")));
    }
    let mut q = json!({"overwrite": pb(p, "overwrite").unwrap_or(false)});
    if let Some(n) = ps(p, "name") {
        q["name"] = json!(n);
    }
    write_library(r, &q)
}

pub fn from_selection(e: &mut Engine, p: &Json) -> Res {
    let (cid, lid) = e.layer_param(p)?;
    let pick: Vec<u64> = p.get("effects").and_then(Json::as_array).map(|a| a.iter().filter_map(Json::as_u64).collect()).unwrap_or_default();
    let name = ps(p, "name").unwrap_or("Recipe").to_string();
    let gid = e.proj().ids().next();
    let l = e.layer_mut(cid, lid)?;
    let fx = l.props.sub_mut("effects").ok_or("this layer cannot take effects")?;
    let mut taken = vec![];
    let mut at = None;
    let mut i = 0;
    while i < fx.children.len() {
        let take = matches!(&fx.children[i], Node::Group(g) if matches!(g.kind, GroupKind::Effect { .. }) && (pick.is_empty() || pick.contains(&g.uid)));
        if take {
            at.get_or_insert(i);
            taken.push(fx.children.remove(i));
        } else {
            i += 1;
        }
    }
    if taken.is_empty() {
        return Err("no effects to turn into a recipe (pass `effects` as uids, or apply some first)".into());
    }
    let uids: Vec<u64> = taken.iter().filter_map(|n| if let Node::Group(g) = n { Some(g.uid) } else { None }).collect();
    let links: Vec<RecipeLink> = uids.windows(2).map(|w| RecipeLink { from: w[0], to: w[1], input: 0 }).collect();
    let output = *uids.last().unwrap_or(&0);
    let g = Group::new(gid, "fx.recipe", &name, GroupKind::Recipe { recipe: name.clone(), links, output, exposed: vec![], description: String::new() }).with(taken);
    let snapshot = recipe::capture(&g);
    fx.children.insert(at.unwrap_or(0), Node::Group(g));
    e.set_label("Effects to Recipe");
    let mut out = json!({"recipe": gid, "graph": snapshot});
    if pb(p, "save").unwrap_or(false) {
        out["saved"] = write_library(snapshot_named(&out["graph"], &name), p)?;
    }
    Ok(out)
}

fn snapshot_named(r: &Json, name: &str) -> Json {
    let mut r = r.clone();
    r["name"] = json!(name);
    r
}

pub fn diff(_: &mut Engine, p: &Json) -> Res {
    let get = |k: &str| -> Result<Json, String> {
        match p.get(k) {
            Some(Json::Object(_)) => Ok(p[k].clone()),
            Some(Json::String(s)) => recipe::find_recipe(s).ok_or_else(|| format!("no recipe \"{s}\"")),
            _ => Err(format!("pass `{k}` (a recipe name or object)")),
        }
    };
    let (a, b) = (get("a")?, get("b")?);
    let by_key = |r: &Json| -> std::collections::BTreeMap<String, Json> { r["nodes"].as_array().cloned().unwrap_or_default().into_iter().map(|n| (n["key"].as_str().unwrap_or("").to_string(), n)).collect() };
    let (na, nb) = (by_key(&a), by_key(&b));
    let mut out = vec![];
    for (k, n) in &na {
        match nb.get(k) {
            None => out.push(json!({"node": k, "change": "removed"})),
            Some(m) if m["effect"] != n["effect"] => out.push(json!({"node": k, "change": "effect", "from": n["effect"], "to": m["effect"]})),
            Some(m) if m["params"] != n["params"] => out.push(json!({"node": k, "change": "params", "from": n["params"], "to": m["params"]})),
            _ => {}
        }
    }
    for k in nb.keys().filter(|k| !na.contains_key(*k)) {
        out.push(json!({"node": k, "change": "added"}));
    }
    if a["links"] != b["links"] {
        out.push(json!({"change": "links", "from": a["links"], "to": b["links"]}));
    }
    if a["exposed"] != b["exposed"] {
        out.push(json!({"change": "exposed", "from": a["exposed"], "to": b["exposed"]}));
    }
    Ok(json!({"same": out.is_empty(), "changes": out}))
}
