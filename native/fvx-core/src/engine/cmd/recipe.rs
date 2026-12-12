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
            let mut bound = vec![];
            n.for_each_prop(&mut |p| {
                if p.expr.as_ref().is_some_and(|x| x.enabled && x.text.starts_with(effects::numgraph::MARK)) {
                    bound.push(json!({"param": p.id, "name": p.name, "type": effects::numgraph::socket_of(&p.value).map(|(t, _)| t.name()).unwrap_or("number")}));
                }
            });
            json!({"uid": n.uid, "name": n.name, "effect": effect, "enabled": n.enabled, "takesSecondInput": recipe::takes_second(effect), "inputs": recipe::max_input(effect) + 1, "bound": bound, "params": params})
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
    let values: Vec<Json> = effects::numgraph::kinds_json().as_array().cloned().unwrap_or_default().into_iter().filter(|v| q.is_empty() || v["op"].as_str().is_some_and(|o| o.to_ascii_lowercase().contains(&q))).collect();
    Ok(json!({"count": rows.len(), "nodes": rows, "values": values, "note": "Any effect is an image node. Recipe Nodes (Transparent, Blend Inputs, Matte From Input, Displace By Input, Transform Image, GLSL Shader) exist for graphs; input 1 of Blend, Matte, Displace and GLSL Shader takes a second image, inputs 2 and 3 a shader's iChannel2 and iChannel3. `values` are number, vector, colour and path nodes: put them in a recipe's `values` and drive image node parameters with `binds`, or put them on any property with proc.bind."}))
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
    if let Some(code) = vals.get("code") {
        let p = find_prop(node, "code").ok_or_else(|| format!("{name} has no parameter `code`"))?;
        p.value = recipe::coerce(&p.value, &p.ui, code).map_err(|m| format!("`code` needs {m}"))?;
        let keep: Vec<&str> = vals.keys().map(String::as_str).collect();
        recipe::name_shader_params(node, &keep);
    }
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
    if input as u64 > effect.as_deref().map(recipe::max_input).unwrap_or(0) {
        return Err("input 0 is the image a node changes; input 1 is the second image, taken only by Blend Inputs, Matte From Input, Displace By Input and GLSL Shader; inputs 2 and 3 are a GLSL Shader's iChannel2 and iChannel3".into());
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

pub fn thumbnail(_: &mut Engine, p: &Json) -> Res {
    let r = resolve(p)?;
    let (w, h) = (pu(p, "width").unwrap_or(192).clamp(16, 1024), pu(p, "height").unwrap_or(108).clamp(16, 1024));
    let mut s = Engine::new();
    let comp = s.execute("comp.new", json!({"name": "Thumbnail", "width": w, "height": h, "duration": 2, "frameRate": 24}))?;
    let cid = comp["comp"].as_u64().ok_or("no composition")?;
    s.execute("layer.newSolid", json!({"comp": cid, "name": "Grey", "color": [0.32, 0.34, 0.4]}))?;
    s.execute("layer.newText", json!({"comp": cid, "text": "Aa", "size": (h as f64 * 0.5).round(), "fill": "#ffffff"}))?;
    let tgt = s.execute("layer.newAdjustment", json!({"comp": cid, "name": "Recipe"}))?;
    let lid = tgt["layer"].as_u64().ok_or("no layer")?;
    apply_to(&mut s, &json!({"layer": lid, "comp": cid}), &r, "Thumbnail")?;
    let job = crate::engine::state::FrameJob::from_params(&s, &json!({"comp": cid, "time": pf(p, "time").unwrap_or(1.0), "display": false, "cache": false}))?;
    let (fw, fh, px) = job.run();
    use image::ImageEncoder;
    let mut out = Vec::new();
    image::codecs::png::PngEncoder::new(&mut out).write_image(&px, fw, fh, image::ExtendedColorType::Rgba8).map_err(|x| x.to_string())?;
    Ok(json!({"name": r["name"], "width": fw, "height": fh, "png": crate::engine::lottie::b64(&out)}))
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
    let mut r = r.clone();
    if let Some(vs) = r.get_mut("values").and_then(Json::as_array_mut) {
        effects::numgraph::resolve_tables(vs, &e.project.data).map_err(|m| format!("nothing was applied: {m}"))?;
    }
    let r = &r;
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
        if let Some(m) = r.get("mesh").filter(|m| m.as_array().is_some_and(|a| !a.is_empty())) {
            super::passes::set_mesh_graph(e, &json!({"comp": cid, "layer": lid, "nodes": m}))?;
            row["mesh"] = json!(m.as_array().map(Vec::len));
        }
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

pub fn replace_source(e: &mut Engine, p: &Json) -> Res {
    let (cid, lid) = e.layer_param(p)?;
    let mut rec = match p.get("recipe") {
        Some(_) => resolve(p)?,
        None => json!({"schema": recipe::SCHEMA, "name": "Procedural", "nodes": [], "links": []}),
    };
    let nodes = rec["nodes"].as_array().cloned().unwrap_or_default();
    let fed: std::collections::HashSet<String> = rec["links"].as_array().map(|ls| ls.iter().filter(|l| l.get("input").and_then(Json::as_u64).unwrap_or(0) == 0).filter_map(|l| l["to"].as_str().map(str::to_string)).collect()).unwrap_or_default();
    let explicit = rec.get("links").is_some_and(|l| l.as_array().is_some_and(|a| !a.is_empty()));
    let head: Vec<String> = if explicit { nodes.iter().filter_map(|n| n["key"].as_str()).filter(|k| !fed.contains(*k)).map(str::to_string).collect() } else { nodes.first().and_then(|n| n["key"].as_str()).map(|k| vec![k.to_string()]).unwrap_or_default() };
    let mut nn = vec![json!({"key": "source_off", "effect": "fx.recipe.clear", "name": "Source Off"})];
    nn.extend(nodes.iter().cloned());
    let mut links: Vec<Json> = if explicit { rec["links"].as_array().cloned().unwrap_or_default() } else { nodes.windows(2).map(|w| json!({"from": w[0]["key"], "to": w[1]["key"]})).collect() };
    for h in &head {
        links.push(json!({"from": "source_off", "to": h}));
    }
    if rec.get("output").is_none() {
        rec["output"] = nodes.last().map(|n| n["key"].clone()).unwrap_or(json!("source_off"));
    }
    rec["nodes"] = json!(nn);
    rec["links"] = json!(links);
    let mut q = p.clone();
    q["layer"] = json!(lid);
    q["comp"] = json!(cid);
    q["first"] = json!(true);
    q["replaceEffects"] = json!(pb(p, "replaceEffects").unwrap_or(false));
    let applied = apply_to(e, &q, &rec, "Replace Source with Procedural")?;
    e.set_label("Replace Source with Procedural");
    Ok(json!({"layer": lid, "applied": applied["applied"], "note": "the layer's own picture is now ignored: its first recipe starts from transparent; remove that recipe to get the source back"}))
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
    if let Some(m) = crate::render::meshgraph::graph_of(l) {
        out["mesh"] = json!(m);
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

pub const OPERATORS: &[&str] = &["wiggle", "sine", "random", "quantise", "smooth", "audio", "table", "remap", "offsetPath"];

fn operator_graph(op: &str, p: &Json) -> Result<(Vec<Json>, String), String> {
    let mut a = p.get("params").and_then(Json::as_object).cloned().unwrap_or_default();
    let mut node = |kind: &str| {
        a.insert("key".into(), json!("op"));
        a.insert("op".into(), json!(kind));
        Json::Object(a.clone())
    };
    Ok(match op {
        "wiggle" | "random" | "smooth" | "audio" | "table" => (vec![node(op)], "op".into()),
        "sine" => {
            let s = node("sine");
            let mut out = vec![json!({"key": "self", "op": "self"}), s];
            out.push(json!({"key": "sum", "op": "math", "fn": "add", "a": "self", "b": "op"}));
            (out, "sum".into())
        }
        "quantise" | "remap" => {
            let mut n = node(op);
            n["in"] = json!("self");
            (vec![json!({"key": "self", "op": "self"}), n], "op".into())
        }
        "offsetPath" => {
            let mut n = node("offsetPath");
            n["in"] = json!("own");
            if let Some(by) = p.get("params").and_then(|x| x.get("by")).filter(|b| b.is_array()) {
                n["by"] = by.clone();
            }
            (vec![json!({"key": "own", "op": "selfPath"}), n], "op".into())
        }
        o => return Err(format!("`{o}` is not an operator ({})", OPERATORS.join(", "))),
    })
}

fn targets(e: &Engine, p: &Json) -> Result<Vec<(u64, u64, u64)>, String> {
    if p.get("prop").is_some() || p.get("path").is_some() {
        return Ok(vec![super::prop::locate(e, p)?]);
    }
    let cid = e.comp_id(p.get("comp"))?;
    let sel: Vec<(u64, u64, u64)> = e.state.selected_props.iter().filter(|(l, u)| e.layer_ref(cid, *l).ok().and_then(|x| x.props.find(*u)).is_some()).map(|(l, u)| (cid, *l, *u)).collect();
    if sel.is_empty() {
        return Err("pass `prop` (a path like masks/Mask 1/path or a uid), or select properties in the timeline".into());
    }
    Ok(sel)
}

pub fn bind(e: &mut Engine, p: &Json) -> Res {
    let all = targets(e, p)?;
    if all.len() > 1 {
        let mut rows = vec![];
        for (cid, lid, uid) in all {
            let mut q = p.clone();
            q["comp"] = json!(cid);
            q["layer"] = json!(lid);
            q["prop"] = json!(uid);
            rows.push(bind(e, &q)?);
        }
        return Ok(json!({"bound": rows}));
    }
    let (cid, lid, uid) = all[0];
    let (mut values, out) = match ps(p, "operator") {
        Some(op) => operator_graph(op, p)?,
        None => (
            p.get("values").and_then(Json::as_array).cloned().ok_or("pass `values` (value nodes) and `output`, or `operator`")?,
            ps(p, "output").ok_or("pass `output`: the value node that drives the property")?.to_string(),
        ),
    };
    effects::numgraph::resolve_tables(&mut values, &e.project.data).map_err(|m| format!("nothing was changed: {m}"))?;
    let component = pu(p, "component").map(|c| c as usize);
    let l = e.layer_mut(cid, lid)?;
    let pr = l.props.find_mut(uid).ok_or("that is a group, not a property")?;
    let text = effects::numgraph::expression(&values, &out, &pr.value, component).map_err(|m| format!("nothing was changed: {m}"))?;
    pr.expr = Some(crate::model::prop::Expr { text, enabled: true });
    let name = pr.name.clone();
    e.set_label(format!("Add Operator to {name}"));
    let t = e.time_of(cid);
    let comp = e.project.comp(cid).ok_or("no comp")?;
    let l = comp.layer(lid).ok_or("no layer")?;
    let ev = crate::eval::Eval::new(&e.project, cid, comp, t);
    let pr = l.props.find(uid).ok_or("no property")?;
    let error = crate::expr::check(&ev, l, pr);
    Ok(json!({"layer": lid, "prop": uid, "path": l.props.path_of(uid), "output": out, "value": ev.value(l, pr).to_json(), "error": error}))
}

pub fn binding(e: &mut Engine, p: &Json) -> Res {
    let (cid, lid, uid) = super::prop::locate(e, p)?;
    let pr = super::prop::prop_of(e, cid, lid, uid)?;
    let g = pr.expr.as_ref().and_then(|x| effects::numgraph::read_mark(&x.text));
    Ok(json!({"prop": uid, "bound": g.is_some(), "graph": g, "type": effects::numgraph::socket_of(&pr.value).map(|(t, _)| t.name())}))
}

pub fn unbind(e: &mut Engine, p: &Json) -> Res {
    let mut n = 0;
    for (cid, lid, uid) in targets(e, p)? {
        let l = e.layer_mut(cid, lid)?;
        let pr = l.props.find_mut(uid).ok_or("that is a group, not a property")?;
        if pr.expr.as_ref().is_some_and(|x| x.text.starts_with(effects::numgraph::MARK)) {
            pr.expr = None;
            n += 1;
        }
    }
    e.set_label("Remove Operator");
    Ok(json!({"removed": n}))
}

pub fn value_kinds(_: &mut Engine, _: &Json) -> Res {
    Ok(json!({"sockets": ["image", "number", "vector", "colour", "path"], "values": effects::numgraph::kinds_json(), "operators": OPERATORS}))
}
