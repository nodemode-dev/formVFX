use std::collections::{HashMap, HashSet};

use serde_json::{Value as Json, json};

pub const MARK: &str = "/* formvfx value graph ";
const SELF: &str = "(typeof value == \"number\" ? value : value[__C__])";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ty {
    Num,
    Vec,
    Color,
    Path,
}

impl Ty {
    pub fn name(self) -> &'static str {
        match self {
            Ty::Num => "number",
            Ty::Vec => "vector",
            Ty::Color => "colour",
            Ty::Path => "path",
        }
    }
}

pub struct Kind {
    pub op: &'static str,
    pub out: Ty,
    pub inputs: &'static [(&'static str, Ty)],
    pub help: &'static str,
}

pub const KINDS: &[Kind] = &[
    Kind { op: "const", out: Ty::Num, inputs: &[], help: "{value}: a number" },
    Kind { op: "vector", out: Ty::Vec, inputs: &[("x", Ty::Num), ("y", Ty::Num)], help: "{x, y}: a 2D vector from two numbers" },
    Kind { op: "colour", out: Ty::Color, inputs: &[], help: "{value: \"#rrggbb\" or [r, g, b, a]}" },
    Kind { op: "time", out: Ty::Num, inputs: &[], help: "{scale?, offset?}: layer time in seconds, times scale, plus offset" },
    Kind { op: "math", out: Ty::Num, inputs: &[("a", Ty::Num), ("b", Ty::Num)], help: "{fn: add|sub|mul|div|mod|min|max|pow, a, b}" },
    Kind { op: "sine", out: Ty::Num, inputs: &[("in", Ty::Num)], help: "{in?, frequency?, amplitude?, phase?, offset?}: a sine wave of in (default time)" },
    Kind { op: "remap", out: Ty::Num, inputs: &[("in", Ty::Num)], help: "{in, from: [a, b], to: [c, d], ease?}: linear (or eased) remap, clamped" },
    Kind { op: "clamp", out: Ty::Num, inputs: &[("in", Ty::Num)], help: "{in, min, max}" },
    Kind { op: "quantise", out: Ty::Num, inputs: &[("in", Ty::Num)], help: "{in, step}: rounds to steps" },
    Kind { op: "smooth", out: Ty::Num, inputs: &[], help: "{width?, samples?}: the property's own animation smoothed over width seconds" },
    Kind { op: "wiggle", out: Ty::Num, inputs: &[("base", Ty::Num)], help: "{frequency, amplitude, base?, octaves?, seed?}: smooth random motion around base (default the property's own value)" },
    Kind { op: "random", out: Ty::Num, inputs: &[], help: "{min, max, seed?, hold?}: a random number, new each frame unless hold" },
    Kind { op: "self", out: Ty::Num, inputs: &[], help: "{}: the property's own value without this graph (vector and colour properties use it as that type)" },
    Kind { op: "audio", out: Ty::Num, inputs: &[], help: "{channel?: both|left|right, band?: n}: audio amplitude from the composition's Audio Amplitude layer (made by keys.audioToKeyframes, with bands for frequency bands)" },
    Kind { op: "table", out: Ty::Num, inputs: &[], help: "{item: data item (data.list), column, start? (comp s of row 1, default 0), rate? (rows per second, default 1), smooth?: bool}: a table column over time" },
    Kind { op: "tableColour", out: Ty::Color, inputs: &[], help: "{item, column of #rrggbb colours, start?, rate?, smooth?}: a colour column over time (blended between rows when smooth)" },
    Kind { op: "tablePath", out: Ty::Path, inputs: &[], help: "{item, x: column, y: column, scale? [sx, sy], offset? [x, y], closed?}: a path through every row (a line chart)" },
    Kind { op: "timecode", out: Ty::Num, inputs: &[], help: "{unit?: seconds|frames}: the composition time, in seconds or frames" },
    Kind { op: "mixColour", out: Ty::Color, inputs: &[("a", Ty::Color), ("b", Ty::Color), ("t", Ty::Num)], help: "{a, b, t}: a to b as t goes 0 to 1" },
    Kind { op: "path", out: Ty::Path, inputs: &[], help: "{points: [[x, y]...], closed?}: a path through points" },
    Kind { op: "selfPath", out: Ty::Path, inputs: &[], help: "{}: the property's own path" },
    Kind { op: "offsetPath", out: Ty::Path, inputs: &[("in", Ty::Path), ("by", Ty::Vec)], help: "{in, by}: the path moved by a vector" },
    Kind { op: "pathPoint", out: Ty::Vec, inputs: &[("in", Ty::Path)], help: "{in, index}: one point of a path" },
];

pub fn kind(op: &str) -> Option<&'static Kind> {
    KINDS.iter().find(|k| k.op == op)
}

pub fn kinds_json() -> Json {
    json!(KINDS.iter().map(|k| json!({"op": k.op, "out": k.out.name(), "inputs": k.inputs.iter().map(|(n, t)| json!({"name": n, "type": t.name()})).collect::<Vec<_>>(), "help": k.help})).collect::<Vec<_>>())
}

fn num(v: f64) -> String {
    if v.is_finite() { format!("{v}") } else { "0".into() }
}

fn quote(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_else(|_| "\"\"".into())
}

fn colour_lit(v: &Json) -> Result<String, String> {
    let c = crate::model::value::parse_color(v).ok_or("a colour is \"#rrggbb\" or [r, g, b, a]")?;
    Ok(format!("[{}, {}, {}, {}]", num(c[0]), num(c[1]), num(c[2]), num(c[3])))
}

pub struct Compiled {
    pub code: String,
    pub out: Ty,
}

pub fn ty_of(nodes: &HashMap<String, Json>, key: &str) -> Option<Ty> {
    nodes.get(key).and_then(|n| n.get("op")).and_then(Json::as_str).and_then(kind).map(|k| k.out)
}

pub fn validate(values: &[Json]) -> Vec<String> {
    let mut probs = vec![];
    let mut keys = HashSet::new();
    let map: HashMap<String, Json> = values.iter().filter_map(|n| Some((n.get("key")?.as_str()?.to_string(), n.clone()))).collect();
    for (i, n) in values.iter().enumerate() {
        let key = n.get("key").and_then(Json::as_str).unwrap_or("");
        if key.is_empty() {
            probs.push(format!("value node {}: needs a `key`", i + 1));
            continue;
        }
        if !keys.insert(key.to_string()) {
            probs.push(format!("value node `{key}`: the key is used twice"));
        }
        let op = n.get("op").and_then(Json::as_str).unwrap_or("");
        let Some(k) = kind(op) else {
            probs.push(format!("value node `{key}`: `{op}` is not a value node (proc.nodeKinds lists them under values)"));
            continue;
        };
        for (name, want) in k.inputs {
            if let Some(Json::String(from)) = n.get(*name) {
                match ty_of(&map, from) {
                    None => probs.push(format!("value node `{key}`: input `{name}` names `{from}`, which is not a value node")),
                    Some(t) if t != *want => probs.push(format!("value node `{key}`: input `{name}` wants a {} but `{from}` gives a {}", want.name(), t.name())),
                    _ => {}
                }
            }
        }
    }
    for n in values {
        let key = n.get("key").and_then(Json::as_str).unwrap_or("");
        if !key.is_empty()
            && let Err(e) = compile(&map, key, &mut Vec::new())
            && e.contains("loop")
        {
            probs.push(e);
        }
    }
    probs
}

fn input(map: &HashMap<String, Json>, n: &Json, name: &str, want: Ty, stack: &mut Vec<String>, default: Option<&str>) -> Result<String, String> {
    match n.get(name) {
        Some(Json::String(from)) => {
            let c = compile(map, from, stack)?;
            if c.out != want {
                return Err(format!("`{from}` gives a {} where a {} is wanted", c.out.name(), want.name()));
            }
            Ok(format!("({})", c.code))
        }
        Some(Json::Number(x)) if want == Ty::Num => Ok(num(x.as_f64().unwrap_or(0.0))),
        Some(Json::Array(a)) if want == Ty::Vec => Ok(format!("[{}]", a.iter().map(|x| num(x.as_f64().unwrap_or(0.0))).collect::<Vec<_>>().join(", "))),
        Some(v) if want == Ty::Color => colour_lit(v),
        None => default.map(str::to_string).ok_or_else(|| format!("`{name}` is missing")),
        Some(v) => Err(format!("`{name}` should be a {} or a value node key, not {v}", want.name())),
    }
}

pub fn compile(map: &HashMap<String, Json>, key: &str, stack: &mut Vec<String>) -> Result<Compiled, String> {
    if stack.iter().any(|k| k == key) {
        return Err(format!("value nodes make a loop: {} -> {key}", stack.join(" -> ")));
    }
    let n = map.get(key).ok_or_else(|| format!("no value node `{key}`"))?;
    let op = n.get("op").and_then(Json::as_str).unwrap_or("");
    let k = kind(op).ok_or_else(|| format!("`{op}` is not a value node"))?;
    stack.push(key.to_string());
    let f = |name: &str, d: f64| n.get(name).and_then(Json::as_f64).unwrap_or(d);
    let r = (|| -> Result<String, String> {
        let mut inp = |name: &str, want: Ty, d: Option<&str>| input(map, n, name, want, stack, d);
        Ok(match op {
            "const" => num(f("value", 0.0)),
            "vector" => format!("[{}, {}]", inp("x", Ty::Num, Some("0"))?, inp("y", Ty::Num, Some("0"))?),
            "colour" => colour_lit(n.get("value").unwrap_or(&json!([1, 1, 1, 1])))?,
            "time" => format!("(time * {} + {})", num(f("scale", 1.0)), num(f("offset", 0.0))),
            "math" => {
                let (a, b) = (inp("a", Ty::Num, Some("0"))?, inp("b", Ty::Num, Some("0"))?);
                match n.get("fn").and_then(Json::as_str).unwrap_or("add") {
                    "add" => format!("({a} + {b})"),
                    "sub" => format!("({a} - {b})"),
                    "mul" => format!("({a} * {b})"),
                    "div" => format!("({b} == 0 ? 0 : {a} / {b})"),
                    "mod" => format!("({b} == 0 ? 0 : {a} % {b})"),
                    "min" => format!("Math.min({a}, {b})"),
                    "max" => format!("Math.max({a}, {b})"),
                    "pow" => format!("Math.pow({a}, {b})"),
                    o => return Err(format!("math `{o}` is not one of add, sub, mul, div, mod, min, max, pow")),
                }
            }
            "sine" => format!("({} + {} * Math.sin(2 * Math.PI * {} * {} + {}))", num(f("offset", 0.0)), num(f("amplitude", 1.0)), num(f("frequency", 1.0)), inp("in", Ty::Num, Some("time"))?, num(f("phase", 0.0).to_radians())),
            "remap" => {
                let i = inp("in", Ty::Num, None)?;
                let fr = n.get("from").and_then(Json::as_array).cloned().unwrap_or_default();
                let to = n.get("to").and_then(Json::as_array).cloned().unwrap_or_default();
                let g = |a: &[Json], j: usize, d: f64| a.get(j).and_then(Json::as_f64).unwrap_or(d);
                let fnn = if n.get("ease").and_then(Json::as_bool).unwrap_or(false) { "ease" } else { "linear" };
                format!("{fnn}({i}, {}, {}, {}, {})", num(g(&fr, 0, 0.0)), num(g(&fr, 1, 1.0)), num(g(&to, 0, 0.0)), num(g(&to, 1, 1.0)))
            }
            "clamp" => format!("clamp({}, {}, {})", inp("in", Ty::Num, None)?, num(f("min", 0.0)), num(f("max", 1.0))),
            "quantise" => {
                let s = f("step", 1.0).abs().max(1e-9);
                format!("(Math.round({} / {s}) * {s})", inp("in", Ty::Num, None)?, s = num(s))
            }
            "smooth" => format!("smooth({}, {})", num(f("width", 0.2)), num(f("samples", 5.0).round())),
            "wiggle" => {
                let seed = n.get("seed").and_then(Json::as_f64).map(|s| format!("seedRandom({}, true); ", num(s))).unwrap_or_default();
                let base = match n.get("base") {
                    Some(_) => inp("base", Ty::Num, None)?,
                    None => SELF.into(),
                };
                format!("(function(){{ {seed}var d = wiggle({}, {}, {}) - value; d = (typeof d == \"number\" ? d : d[__C__]); return {base} + d; }})()", num(f("frequency", 2.0)), num(f("amplitude", 10.0)), num(f("octaves", 1.0)))
            }
            "random" => {
                let seed = num(f("seed", 0.0));
                let hold = n.get("hold").and_then(Json::as_bool).unwrap_or(false);
                format!("(function(){{ seedRandom({seed}, {hold}); return random({}, {}); }})()", num(f("min", 0.0)), num(f("max", 1.0)))
            }
            "self" => SELF.into(),
            "audio" => {
                let name = match n.get("band").and_then(Json::as_u64) {
                    Some(b) => format!("Band {b}"),
                    None => match n.get("channel").and_then(Json::as_str).unwrap_or("both") {
                        "left" => "Left Channel".into(),
                        "right" => "Right Channel".into(),
                        _ => "Both Channels".into(),
                    },
                };
                format!("thisComp.layer(\"Audio Amplitude\").effect({})(\"Slider\")", quote(&name))
            }
            "table" | "tableColour" => {
                let rows = n.get("rows").and_then(Json::as_array).ok_or("the data item was not read (pass `item` and `column`; data.list shows them)")?;
                let lit = serde_json::to_string(rows).unwrap_or_else(|_| "[]".into());
                let smooth = n.get("smooth").and_then(Json::as_bool).unwrap_or(false);
                let pick = if smooth { "var a = d[Math.max(0, Math.min(d.length - 1, Math.floor(i)))]; var b = d[Math.max(0, Math.min(d.length - 1, Math.floor(i) + 1))]; return linear(i - Math.floor(i), 0, 1, a, b);" } else { "return d[Math.max(0, Math.min(d.length - 1, Math.floor(i)))];" };
                format!("(function(){{ var d = {lit}; var i = (time - {}) * {}; {pick} }})()", num(f("start", 0.0)), num(f("rate", 1.0)))
            }
            "tablePath" => {
                let pts = n.get("points").and_then(Json::as_array).ok_or("the data item was not read (pass `item`, `x` and `y`)")?;
                if pts.len() < 2 {
                    return Err("the columns give fewer than two points".into());
                }
                format!("createPath({}, [], [], {})", serde_json::to_string(pts).unwrap_or_default(), n.get("closed").and_then(Json::as_bool).unwrap_or(false))
            }
            "timecode" => match n.get("unit").and_then(Json::as_str).unwrap_or("seconds") {
                "frames" => "timeToFrames(time)".into(),
                _ => "time".into(),
            },
            "mixColour" => {
                let (a, b, t) = (inp("a", Ty::Color, None)?, inp("b", Ty::Color, None)?, inp("t", Ty::Num, Some("0.5"))?);
                format!("linear(clamp({t}, 0, 1), 0, 1, {a}, {b})")
            }
            "path" => {
                let pts = n.get("points").and_then(Json::as_array).cloned().unwrap_or_default();
                if pts.len() < 2 {
                    return Err("path needs two or more points".into());
                }
                let lit: Vec<String> = pts.iter().map(|p| match p {
                    Json::Array(a) => Ok(format!("[{}, {}]", num(a.first().and_then(Json::as_f64).unwrap_or(0.0)), num(a.get(1).and_then(Json::as_f64).unwrap_or(0.0)))),
                    Json::String(k) => compile(map, k, &mut Vec::new()).and_then(|c| if c.out == Ty::Vec { Ok(c.code) } else { Err(format!("path point `{k}` is not a vector")) }),
                    _ => Err("a path point is [x, y] or a vector node key".to_string()),
                }).collect::<Result<_, _>>()?;
                format!("createPath([{}], [], [], {})", lit.join(", "), n.get("closed").and_then(Json::as_bool).unwrap_or(false))
            }
            "selfPath" => "createPath(points(), inTangents(), outTangents(), isClosed())".into(),
            "offsetPath" => {
                let (p, by) = (inp("in", Ty::Path, Some("createPath(points(), inTangents(), outTangents(), isClosed())"))?, inp("by", Ty::Vec, Some("[0, 0]"))?);
                format!("(function(){{ var p = {p}; var d = {by}; var q = p.points(); var o = []; for (var i = 0; i < q.length; i++) o.push(q[i] + d); return createPath(o, p.inTangents(), p.outTangents(), p.isClosed()); }})()")
            }
            "pathPoint" => {
                let p = inp("in", Ty::Path, Some("createPath(points(), inTangents(), outTangents(), isClosed())"))?;
                format!("(function(){{ var q = {p}.points(); var i = Math.max(0, Math.min(q.length - 1, {})); return q[i]; }})()", f("index", 0.0).round() as i64)
            }
            o => return Err(format!("`{o}` is not a value node")),
        })
    })();
    stack.pop();
    Ok(Compiled { code: r.map_err(|e| format!("value node `{key}`: {e}"))?, out: k.out })
}

pub fn socket_of(v: &crate::model::Value) -> Option<(Ty, usize)> {
    use crate::model::Value as V;
    Some(match v {
        V::Num(_) | V::Enum(_) | V::Bool(_) => (Ty::Num, 1),
        V::Vec2(_) => (Ty::Vec, 2),
        V::Vec3(_) => (Ty::Vec, 3),
        V::Color(_) => (Ty::Color, 4),
        V::Path(_) => (Ty::Path, 1),
        _ => return None,
    })
}

pub fn fits(out: Ty, target: &crate::model::Value, component: Option<usize>) -> Result<(), String> {
    let (want, n) = socket_of(target).ok_or_else(|| format!("a {} property has no value socket", target.kind_name()))?;
    if let Some(c) = component
        && (c >= n || n < 2)
    {
        return Err(format!("component {c} is not on a {} property", target.kind_name()));
    }
    match (out, want) {
        (a, b) if a == b && component.is_none() => Ok(()),
        (Ty::Num, Ty::Vec | Ty::Color) => Ok(()),
        _ => Err(format!("the graph gives a {} but the property takes a {}{}", out.name(), if component.is_some() { "number component of a " } else { "" }, want.name())),
    }
}

pub fn expression(values: &[Json], out: &str, target: &crate::model::Value, component: Option<usize>) -> Result<String, String> {
    let probs = validate(values);
    if !probs.is_empty() {
        return Err(probs.join("; "));
    }
    let map: HashMap<String, Json> = values.iter().filter_map(|n| Some((n.get("key")?.as_str()?.to_string(), n.clone()))).collect();
    let c = compile(&map, out, &mut Vec::new())?;
    fits(c.out, target, component)?;
    let (want, n) = socket_of(target).unwrap_or((Ty::Num, 1));
    let body = match (c.out, want, component) {
        (Ty::Num, _, Some(i)) => format!("var v = {}; var r = value; r[{i}] = v; r", c.code),
        (Ty::Num, Ty::Vec, None) => format!("var v = {}; [{}]", c.code, vec!["v"; n].join(", ")),
        (Ty::Num, Ty::Color, None) => format!("var v = {}; [v, v, v, value[3]]", c.code),
        _ => c.code.clone(),
    }
    .replace("__C__", &component.unwrap_or(0).to_string());
    let mut graph = json!({"values": values, "output": out});
    if let Some(i) = component {
        graph["component"] = json!(i);
    }
    Ok(format!("{MARK}{} */\n{body}", serde_json::to_string(&graph).unwrap_or_default()))
}

pub fn read_mark(expr: &str) -> Option<Json> {
    let rest = expr.strip_prefix(MARK)?;
    let end = rest.find(" */")?;
    serde_json::from_str(&rest[..end]).ok()
}

fn find_table<'a>(tables: &'a [crate::model::DataTable], v: &Json) -> Result<&'a crate::model::DataTable, String> {
    tables
        .iter()
        .find(|t| match v {
            Json::Number(n) => n.as_u64() == Some(t.id),
            Json::String(s) => *s == t.name || s.parse::<u64>().ok() == Some(t.id),
            _ => false,
        })
        .ok_or_else(|| format!("no data item {v} (data.import adds one, data.list shows them)"))
}

fn find_column(t: &crate::model::DataTable, v: Option<&Json>, what: &str) -> Result<usize, String> {
    let v = v.ok_or_else(|| format!("pass `{what}` (a column name or index of {})", t.name))?;
    let i = match v {
        Json::Number(n) => n.as_u64().map(|x| x as usize),
        Json::String(s) => t.columns.iter().position(|c| c.eq_ignore_ascii_case(s)).or_else(|| s.parse::<usize>().ok()),
        _ => None,
    };
    i.filter(|i| *i < t.columns.len()).ok_or_else(|| format!("no column {v} in {} (columns: {})", t.name, t.columns.join(", ")))
}

pub fn resolve_tables(values: &mut [Json], tables: &[crate::model::DataTable]) -> Result<(), String> {
    for n in values.iter_mut() {
        let op = n.get("op").and_then(Json::as_str).unwrap_or("").to_string();
        if !matches!(op.as_str(), "table" | "tableColour" | "tablePath") {
            continue;
        }
        let key = n.get("key").and_then(Json::as_str).unwrap_or("").to_string();
        let t = match find_table(tables, n.get("item").unwrap_or(&Json::Null)) {
            Ok(t) => t,
            Err(_) if n.get("rows").or(n.get("points")).is_some() => continue,
            Err(e) => return Err(format!("value node `{key}`: {e}")),
        };
        let cell = |r: &Vec<String>, c: usize| r.get(c).map(|s| s.trim().to_string()).unwrap_or_default();
        match op.as_str() {
            "table" => {
                let c = find_column(t, n.get("column"), "column")?;
                let mut last = 0.0;
                let rows: Vec<f64> = t.rows.iter().map(|r| {
                    if let Ok(x) = cell(r, c).parse::<f64>() {
                        last = x;
                    }
                    last
                }).collect();
                n["rows"] = json!(rows);
            }
            "tableColour" => {
                let c = find_column(t, n.get("column"), "column")?;
                let rows: Vec<Json> = t.rows.iter().map(|r| crate::model::value::hex_color(&cell(r, c)).map(|c| json!(c)).unwrap_or(json!([0, 0, 0, 1]))).collect();
                n["rows"] = json!(rows);
            }
            _ => {
                let (cx, cy) = (find_column(t, n.get("x"), "x")?, find_column(t, n.get("y"), "y")?);
                let pair = |k: &str, d: f64| n.get(k).and_then(Json::as_array).map(|a| [a.first().and_then(Json::as_f64).unwrap_or(d), a.get(1).and_then(Json::as_f64).unwrap_or(d)]).unwrap_or([d, d]);
                let (s, o) = (pair("scale", 1.0), pair("offset", 0.0));
                let pts: Vec<[f64; 2]> = t.rows.iter().filter_map(|r| Some([cell(r, cx).parse::<f64>().ok()? * s[0] + o[0], cell(r, cy).parse::<f64>().ok()? * s[1] + o[1]])).collect();
                n["points"] = json!(pts);
            }
        }
    }
    Ok(())
}
