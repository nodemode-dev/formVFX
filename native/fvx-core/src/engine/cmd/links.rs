use std::collections::HashSet;

use crate::engine::Engine;
use crate::eval::{Eval, aim};
use crate::geom::Mat4;
use crate::model::key::same_time;
use crate::model::{AutoOrient, Comp, Group, ItemKind, Key, Layer, LayerKind, Prop, Value};
use crate::render::camsolve::euler_xyz;

const PARTS: [&str; 3] = ["xPosition", "yPosition", "zPosition"];

type Point = [f64; 3];

fn tidy(v: f64) -> f64 {
    (v * 1e9).round() / 1e9
}

fn sign(v: f64) -> f64 {
    if v < 0.0 { -1.0 } else { 1.0 }
}

fn speeds(k: &mut Key, by: impl Fn(usize) -> f64) {
    for list in [&mut k.in_ease, &mut k.out_ease] {
        for (i, e) in list.iter_mut().enumerate() {
            e.speed *= by(i);
        }
    }
}

struct Frame {
    d: Mat4,
    flat: bool,
    spin: Mat4,
    flip: bool,
    size: f64,
}

impl Frame {
    fn new(d: Mat4, flat: bool) -> Frame {
        let c = |j: usize| [d.0[0][j], d.0[1][j], d.0[2][j]];
        let dot = |a: Point, b: Point| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        let cross = |a: Point, b: Point| [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
        let unit = |a: Point| {
            let l = dot(a, a).sqrt().max(1e-12);
            [a[0] / l, a[1] / l, a[2] / l]
        };
        let det = dot(c(0), cross(c(1), c(2)));
        let flip = det < 0.0;
        let k = if flip { -1.0 } else { 1.0 };
        let x = unit([c(0)[0] * k, c(0)[1] * k, c(0)[2] * k]);
        let along = dot(c(1), x);
        let y = unit([c(1)[0] - x[0] * along, c(1)[1] - x[1] * along, c(1)[2] - x[2] * along]);
        let z = cross(x, y);
        let spin = Mat4([[x[0], y[0], z[0], 0.0], [x[1], y[1], z[1], 0.0], [x[2], y[2], z[2], 0.0], [0.0, 0.0, 0.0, 1.0]]);
        let size = if flat { (d.0[0][0] * d.0[1][1] - d.0[0][1] * d.0[1][0]).abs().sqrt() } else { det.abs().cbrt() };
        Frame { d, flat, spin, flip, size }
    }

    fn point(&self, p: Point) -> Point {
        let q = self.d.apply(if self.flat { [p[0], p[1], 0.0] } else { p });
        [tidy(q[0]), tidy(q[1]), if self.flat { p[2] } else { tidy(q[2]) }]
    }

    fn vector(&self, p: Point) -> Point {
        let q = self.d.apply_dir(if self.flat { [p[0], p[1], 0.0] } else { p });
        if self.flat { [q[0], q[1], p[2]] } else { q }
    }

    fn turns(&self) -> bool {
        self.flip || (0..3).any(|i| (self.spin.0[i][i] - 1.0).abs() > 1e-9)
    }
}

fn move_points(pr: &mut Prop, f: &Frame, base: &dyn Fn(Point) -> Point) {
    pr.value = Value::Vec3(f.point(base(pr.value.vec3())));
    for k in pr.keys.iter_mut() {
        k.value = Value::Vec3(f.point(base(k.value.vec3())));
        k.spatial_in = f.vector(k.spatial_in);
        k.spatial_out = f.vector(k.spatial_out);
        speeds(k, |_| f.size);
    }
}

fn move_parts(tg: &mut Group, f: &Frame, base: &dyn Fn(Point) -> Point) {
    let old: Vec<Option<Prop>> = PARTS.iter().map(|id| tg.get(id).cloned()).collect();
    let at = |t: Option<f64>| {
        let num = |i: usize| old[i].as_ref().map_or(0.0, |p| t.map_or_else(|| p.value.num(), |t| p.keyed_at(t).num()));
        f.point(base([num(0), num(1), num(2)]))
    };
    let n = if f.flat { 2 } else { 3 };
    let m = &f.d.0;
    let mixed = (0..n).any(|i| (0..n).any(|j| i != j && m[i][j].abs() > 1e-9));
    let every: Vec<&Key> = old.iter().take(n).flatten().flat_map(|p| &p.keys).collect();
    let mut times: Vec<f64> = every.iter().map(|k| k.time).collect();
    times.sort_by(f64::total_cmp);
    times.dedup_by(|a, b| same_time(*a, *b));
    for (i, id) in PARTS.iter().enumerate().take(n) {
        let Some(pr) = tg.get_mut(id) else { continue };
        if mixed {
            let own = std::mem::take(&mut pr.keys);
            pr.keys = times.iter().filter_map(|t| own.iter().chain(every.iter().copied()).find(|k| same_time(k.time, *t)).cloned()).collect();
        }
        pr.value = Value::Num(at(None)[i]);
        for k in pr.keys.iter_mut() {
            k.value = Value::Num(at(Some(k.time))[i]);
            speeds(k, |_| m[i][i]);
        }
    }
}

struct Plane {
    m: [[f64; 2]; 2],
    turn: f64,
    way: f64,
    fx: f64,
    fy: f64,
}

impl Plane {
    fn new(d: &Mat4) -> Plane {
        let m = [[d.0[0][0], d.0[0][1]], [d.0[1][0], d.0[1][1]]];
        let ahead = m[1][0].atan2(m[0][0]).to_degrees();
        if m[0][0] * m[1][1] - m[0][1] * m[1][0] >= 0.0 {
            return Plane { m, turn: ahead, way: 1.0, fx: 1.0, fy: 1.0 };
        }
        let behind = (-m[1][0]).atan2(-m[0][0]).to_degrees();
        if behind.abs() < ahead.abs() { Plane { m, turn: behind, way: -1.0, fx: -1.0, fy: 1.0 } } else { Plane { m, turn: ahead, way: -1.0, fx: 1.0, fy: -1.0 } }
    }

    fn apply(&self, rot: f64, s: Point) -> (f64, Point) {
        let (sn, cs) = rot.to_radians().sin_cos();
        let col = |x: f64, y: f64| [self.m[0][0] * x + self.m[0][1] * y, self.m[1][0] * x + self.m[1][1] * y];
        let (a, b) = (col(cs * s[0], sn * s[0]), col(-sn * s[1], cs * s[1]));
        let (gx, gy) = (sign(s[0]) * self.fx, sign(s[1]) * self.fy);
        let guess = self.turn + self.way * rot;
        let r = if s[0].abs() > 1e-9 { (a[1] * gx).atan2(a[0] * gx).to_degrees() } else { guess };
        let r = r + 360.0 * ((guess - r) / 360.0).round();
        (tidy(r), [tidy(a[0].hypot(a[1]) * gx), tidy(b[0].hypot(b[1]) * gy), s[2]])
    }
}

fn ratio(new: Point, old: Point) -> impl Fn(usize) -> f64 {
    move |i| {
        let i = i.min(2);
        if old[i].abs() > 1e-9 { new[i] / old[i] } else { 1.0 }
    }
}

fn turn_flat(tg: &mut Group, d: &Mat4, now: f64, oriented: bool, size: &dyn Fn(Point) -> Point) {
    let plane = Plane::new(d);
    let (rot, scale) = (tg.get("rotation").cloned(), tg.get("scale").cloned());
    let r_at = |t: Option<f64>| rot.as_ref().map_or(0.0, |p| t.map_or_else(|| p.value.num(), |t| p.keyed_at(t).num()));
    let s_at = |t: Option<f64>| scale.as_ref().map_or([100.0; 3], |p| size(t.map_or_else(|| p.value.vec3(), |t| p.keyed_at(t).vec3())));
    let less = if oriented { plane.turn } else { 0.0 };
    if let Some(pr) = tg.get_mut("rotation") {
        pr.value = Value::Num(tidy(plane.apply(r_at(None), s_at(Some(now))).0 - less));
        for k in pr.keys.iter_mut() {
            k.value = Value::Num(tidy(plane.apply(k.value.num(), s_at(Some(k.time))).0 - less));
            speeds(k, |_| plane.way);
        }
    }
    if let Some(pr) = tg.get_mut("scale") {
        pr.value = Value::Vec3(plane.apply(r_at(Some(now)), s_at(None)).1);
        for k in pr.keys.iter_mut() {
            let old = k.value.vec3();
            let new = plane.apply(r_at(Some(k.time)), size(old)).1;
            k.value = Value::Vec3(new);
            speeds(k, ratio(new, old));
        }
    }
}

fn rotation(o: Point) -> Mat4 {
    Mat4::rot_x(o[0]) * Mat4::rot_y(o[1]) * Mat4::rot_z(o[2])
}

fn turn_orientation(tg: &mut Group, by: &Mat4, flip: bool) {
    let Some(pr) = tg.get_mut("orientation") else { return };
    let go = |o: Point| {
        let m = (*by * rotation(if flip { [o[0], -o[1], -o[2]] } else { o })).0;
        let e = euler_xyz(&[[m[0][0], m[0][1], m[0][2]], [m[1][0], m[1][1], m[1][2]], [m[2][0], m[2][1], m[2][2]]]);
        [0, 1, 2].map(|i| tidy(e[i] + 360.0 * ((o[i] - e[i]) / 360.0).round()))
    };
    pr.value = Value::Vec3(go(pr.value.vec3()));
    for k in pr.keys.iter_mut() {
        k.value = Value::Vec3(go(k.value.vec3()));
    }
}

fn turn_deep(tg: &mut Group, f: &Frame, now: f64, oriented: bool, size: &dyn Fn(Point) -> Point) {
    let at = |id: &str| tg.get(id).map(|p| p.keyed_at(now));
    let num = |id: &str| at(id).map_or(0.0, |v| v.num());
    let u = rotation(at("orientation").map_or([0.0; 3], |v| v.vec3())) * rotation([num("rotationX"), num("rotationY"), num("rotation")]);
    let grow = [0, 1, 2].map(|i| {
        let c = f.d.apply_dir([u.0[0][i], u.0[1][i], u.0[2][i]]);
        (c[0] * c[0] + c[1] * c[1] + c[2] * c[2]).sqrt() * if f.flip && i == 0 { -1.0 } else { 1.0 }
    });
    if f.turns() && !oriented {
        turn_orientation(tg, &f.spin, f.flip);
    }
    if f.flip {
        for id in ["rotationY", "rotation"] {
            let Some(pr) = tg.get_mut(id) else { continue };
            pr.value = Value::Num(-pr.value.num());
            for k in pr.keys.iter_mut() {
                k.value = Value::Num(-k.value.num());
                speeds(k, |_| -1.0);
            }
        }
    }
    if let Some(pr) = tg.get_mut("scale") {
        let go = |s: Point| {
            let s = size(s);
            [0, 1, 2].map(|i| tidy(s[i] * grow[i]))
        };
        pr.value = Value::Vec3(go(pr.value.vec3()));
        for k in pr.keys.iter_mut() {
            k.value = Value::Vec3(go(k.value.vec3()));
            speeds(k, |i| grow[i.min(2)]);
        }
    }
}

pub fn reparent(ev: &Eval, l: &mut Layer, parent: Option<u64>) {
    let Some(was) = ev.comp.layer(l.id) else { return };
    l.parent = parent;
    if was.parent == parent {
        return;
    }
    let to = parent.and_then(|p| ev.comp.layer(p)).map(|p| ev.world_matrix(p)).unwrap_or_default();
    let Some(d) = to.inverse().map(|inv| inv * ev.parent_matrix(was)) else { return };
    let like_camera = matches!(was.kind, LayerKind::Camera | LayerKind::Light);
    let f = Frame::new(d, !was.is_3d());
    let now = ev.layer_time(was);
    let (w, h) = (ev.comp.width as f64, ev.comp.height as f64);
    let held = if was.parent.is_none() && !like_camera { ev.comp.anchor_for(was) } else { None };
    let place = |p: Point| held.map_or(p, |a| a.resolve(p, [100.0; 3], w, h).0);
    let size = |s: Point| held.map_or(s, |a| a.resolve([0.0; 3], s, w, h).1);
    let oriented = was.auto_orient == AutoOrient::AlongPath && ev.path_direction(was).is_some();
    let Some(tg) = l.props.sub_mut("transform") else { return };
    if like_camera {
        let aimed = was.auto_orient == AutoOrient::TowardsPointOfInterest;
        let (p, q) = (ev.tr_v3(was, "position", [0.0; 3]), ev.tr_v3(was, "poi", [w / 2.0, h / 2.0, 0.0]));
        let by = if aimed { aim(f.point(p), f.point(q)).transpose() * f.spin * aim(p, q) } else { f.spin };
        for id in ["position", "poi"] {
            if let Some(pr) = tg.get_mut(id) {
                move_points(pr, &f, &place);
            }
        }
        if (0..3).any(|i| (by.0[i][i] - 1.0).abs() > 1e-9) {
            turn_orientation(tg, &by, false);
        }
        return;
    }
    if tg.get("xPosition").is_some() {
        move_parts(tg, &f, &place);
    } else if let Some(pr) = tg.get_mut("position") {
        move_points(pr, &f, &place);
    }
    if f.flat { turn_flat(tg, &f.d, now, oriented, &size) } else { turn_deep(tg, &f, now, oriented, &size) }
}

pub fn free_matte(c: &mut Comp, matte: u64) {
    match c.layers.iter_mut().filter_map(|l| l.track_matte.as_mut()).find(|m| m.layer == matte) {
        Some(m) => m.hid = true,
        None => {
            if let Some(l) = c.layer_mut(matte) {
                l.switches.video = true;
            }
        }
    }
}

pub fn take_out(e: &mut Engine, cid: u64, ids: &[u64]) -> Result<usize, String> {
    let was = e.project.clone();
    let comp = was.comp(cid).ok_or("no composition")?;
    let ev = Eval::new(&was, cid, comp, e.time_of(cid));
    let c = e.proj().comp_mut(cid).ok_or("no composition")?;
    c.layers.retain(|l| !ids.contains(&l.id));
    for l in c.layers.iter_mut() {
        if l.parent.is_some_and(|p| ids.contains(&p)) {
            reparent(&ev, l, None);
        }
        if l.track_matte.is_some_and(|m| ids.contains(&m.layer)) {
            l.track_matte = None;
        }
    }
    for m in comp.layers.iter().filter(|l| ids.contains(&l.id)).filter_map(|l| l.track_matte).filter(|m| m.hid) {
        free_matte(c, m.layer);
    }
    Ok(comp.layers.len() - c.layers.len())
}

pub fn drop_sources(e: &mut Engine, gone: &HashSet<u64>) -> Result<(), String> {
    let mut hit: Vec<(u64, Vec<u64>)> = vec![];
    for it in e.project.items.iter().filter(|it| !gone.contains(&it.id)) {
        let ItemKind::Comp(c) = &it.kind else { continue };
        let ids: Vec<u64> = c.layers.iter().filter(|l| l.source.is_some_and(|s| gone.contains(&s))).map(|l| l.id).collect();
        if !ids.is_empty() {
            hit.push((it.id, ids));
        }
    }
    for (cid, ids) in hit {
        take_out(e, cid, &ids)?;
    }
    Ok(())
}
