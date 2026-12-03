use serde_json::{Value as Json, json};

use super::{corner_pin_keys, planar, surface_track};
use crate::engine::Engine;
use crate::engine::jobs::{Ctx, Prog};
use crate::model::prop::{Group, GroupKind};
use crate::render::analysis::{Source, frame_times};
use crate::render::vision::{self, Model};

const W: u32 = 320;
const H: u32 = 240;
const FPS: f64 = 10.0;
const FRAMES: usize = 10;
const REFERENCE: f64 = 0.5;
const REGION: [[f64; 2]; 4] = [[90.0, 70.0], [230.0, 70.0], [90.0, 170.0], [230.0, 170.0]];
const MAX_CORNER_ERROR: f64 = 0.35;

struct Scene {
    e: Engine,
    comp: u64,
    plate: u64,
    insert: u64,
    dir: std::path::PathBuf,
}

impl Drop for Scene {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn hash(x: i64, y: i64, seed: u64) -> f64 {
    let mut h = (x as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (y as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F) ^ seed;
    h ^= h >> 29;
    h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h ^= h >> 32;
    (h % 1000) as f64 / 999.0
}

fn noise(x: f64, y: f64, cell: f64, seed: u64) -> f64 {
    let (gx, gy) = (x / cell, y / cell);
    let (ix, iy) = (gx.floor() as i64, gy.floor() as i64);
    let s = |t: f64| t * t * (3.0 - 2.0 * t);
    let (fx, fy) = (s(gx - ix as f64), s(gy - iy as f64));
    let a = hash(ix, iy, seed) * (1.0 - fx) + hash(ix + 1, iy, seed) * fx;
    let b = hash(ix, iy + 1, seed) * (1.0 - fx) + hash(ix + 1, iy + 1, seed) * fx;
    a * (1.0 - fy) + b * fy
}

fn texture(path: &std::path::Path) {
    let img = image::RgbImage::from_fn(W, H, |x, y| {
        let (x, y) = (x as f64, y as f64);
        let v = 0.6 * noise(x, y, 9.0, 1) + 0.4 * noise(x, y, 4.0, 2);
        let g = (v * 255.0).round().clamp(0.0, 255.0) as u8;
        image::Rgb([g, g, g])
    });
    img.save(path).expect("write the texture");
}

fn pinned_corners(n: usize) -> [[f64; 2]; 4] {
    let f = n as f64;
    [[12.0 + 2.0 * f, 10.0 + 1.0 * f], [306.0 + 1.5 * f, 14.0 - 0.6 * f], [16.0 - 0.8 * f, 228.0 + 0.7 * f], [300.0 + 2.4 * f, 224.0 + 1.1 * f]]
}

fn truth(n: usize) -> vision::H3 {
    let rect = [[0.0, 0.0], [W as f64, 0.0], [0.0, H as f64], [W as f64, H as f64]];
    vision::fit(Model::Homography, &rect, &pinned_corners(n)).expect("a homography")
}

fn expected(n: usize) -> [[f64; 2]; 4] {
    let r = (REFERENCE * FPS).round() as usize;
    let to_image = vision::h_inv(&truth(r)).expect("invertible");
    let step = vision::h_mul(&truth(n), &to_image);
    REGION.map(|q| vision::h_apply(&step, q))
}

fn reference_region() -> [[f64; 2]; 4] {
    expected((REFERENCE * FPS).round() as usize)
}

fn id(v: &Json, k: &str) -> u64 {
    v.get(k).and_then(Json::as_u64).unwrap_or_else(|| panic!("no {k} in {v}"))
}

fn scene(name: &str) -> Scene {
    let dir = std::env::temp_dir().join(format!("fvx-planar-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("temp folder");
    let png = dir.join("plane.png");
    texture(&png);
    let mut e = Engine::new();
    let size = json!({"width": W, "height": H, "frameRate": FPS, "duration": FRAMES as f64 / FPS});
    let inner = id(&e.execute("comp.new", json!({"name": "Plane", "width": W, "height": H, "frameRate": FPS, "duration": size["duration"]})).unwrap(), "comp");
    let item = e.execute("file.import", json!({"paths": [png.to_string_lossy()]})).unwrap()["items"][0].as_u64().expect("imported");
    let image = id(&e.execute("layer.addItem", json!({"item": item, "comp": inner})).unwrap(), "layer");
    let rows: Vec<(f64, [[f64; 2]; 4])> = (0..FRAMES).map(|n| (n as f64 / FPS, pinned_corners(n))).collect();
    corner_pin_keys(&mut e, inner, image, &rows).expect("corner pin the plane");
    let comp = id(&e.execute("comp.new", json!({"name": "Shot", "width": W, "height": H, "frameRate": FPS, "duration": size["duration"]})).unwrap(), "comp");
    let insert = id(&e.execute("layer.newSolid", json!({"name": "Insert", "color": "#ff0000", "comp": comp})).unwrap(), "layer");
    let plate = id(&e.execute("layer.addItem", json!({"item": inner, "comp": comp})).unwrap(), "layer");
    e.execute("mask.new", json!({"layer": plate, "comp": comp, "vertices": reference_region(), "closed": true})).expect("mask");
    Scene { e, comp, plate, insert, dir }
}

fn run(s: &mut Scene, extra: Json) -> Result<Json, String> {
    let mut p = json!({"layer": s.plate, "comp": s.comp, "reference": REFERENCE});
    for (k, v) in extra.as_object().expect("an object") {
        p[k] = v.clone();
    }
    planar(&mut s.e, &p)
}

fn trackers(s: &Scene) -> Vec<Group> {
    let l = s.e.layer_ref(s.comp, s.plate).unwrap();
    l.props.sub("motionTrackers").map(|g| g.groups().cloned().collect()).unwrap_or_default()
}

fn tracked_times(t: &Group) -> Vec<f64> {
    t.groups().next().and_then(|pg| pg.get("featureCenter")).map(|pr| pr.keys.iter().map(|k| k.time).collect()).unwrap_or_default()
}

fn corner_at(t: &Group, i: usize, time: f64) -> [f64; 2] {
    t.groups().nth(i).and_then(|pg| pg.get("featureCenter")).map(|pr| pr.at(time).vec2()).expect("a track point")
}

fn frame(time: f64) -> usize {
    (time * FPS).round() as usize
}

fn assert_follows_the_plane(t: &Group) {
    let times = tracked_times(t);
    assert!(!times.is_empty(), "the tracker has keys");
    let mut worst: f64 = 0.0;
    for time in &times {
        let want = expected(frame(*time));
        for (i, w) in want.iter().enumerate() {
            let got = corner_at(t, i, *time);
            worst = worst.max((got[0] - w[0]).hypot(got[1] - w[1]));
        }
    }
    assert!(worst < MAX_CORNER_ERROR, "worst corner error {worst:.3} px");
}

fn pin_keys(s: &Scene) -> Vec<(f64, [f64; 2])> {
    let l = s.e.layer_ref(s.comp, s.insert).unwrap();
    let pin = l.effects().and_then(|fx| fx.groups().find(|g| matches!(&g.kind, GroupKind::Effect { effect } if effect == "fx.distort.cornerPin"))).expect("a Corner Pin on the insert");
    pin.get("ul").map(|pr| pr.keys.iter().map(|k| (k.time, k.value.vec2())).collect()).unwrap_or_default()
}

#[test]
fn surface_track_recovers_a_known_homography_sequence() {
    let s = scene("surface");
    let times = frame_times(&s.e.project, s.comp, s.plate, REFERENCE, FRAMES as f64 / FPS);
    let ctx = Ctx { project: s.e.project.clone(), media: s.e.media.clone(), prog: std::sync::Arc::new(parking_lot::Mutex::new(Prog { done: 0, total: 0, task: String::new(), started: std::time::Instant::now() })), stop: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)) };
    let src = Source::new(&s.e.project, &s.e.media, s.comp, s.plate, 1920.0).expect("a source");
    let poly: Vec<[f32; 2]> = reference_region().iter().map(|q| src.to_buf(*q)).collect();
    let hs = surface_track(&ctx, &src, &times, &[poly[0], poly[1], poly[3], poly[2]], Model::Homography).expect("tracked");
    assert_eq!(hs.len(), times.len());
    let start = reference_region();
    for (h, time) in hs.iter().zip(&times) {
        let h = h.expect("every frame tracks");
        let want = expected(frame(*time));
        for (q, w) in start.iter().zip(want) {
            let got = vision::h_apply(&h, *q);
            assert!((got[0] - w[0]).hypot(got[1] - w[1]) < MAX_CORNER_ERROR, "frame {} corner {q:?}: {got:?} vs {w:?}", frame(*time));
        }
    }
}

#[test]
fn both_tracks_every_frame_from_the_reference_and_follows_the_plane() {
    let mut s = scene("both");
    let r = run(&mut s, json!({"track": "both"})).expect("tracked");
    assert_eq!(r["frames"], json!(FRAMES));
    let ts = trackers(&s);
    assert_eq!(ts.len(), 1);
    assert_eq!(tracked_times(&ts[0]).len(), FRAMES);
    assert_follows_the_plane(&ts[0]);
}

#[test]
fn forward_tracks_from_the_reference_to_the_end_only() {
    let mut s = scene("forward");
    let r = run(&mut s, json!({"track": "forward"})).expect("tracked");
    let ts = trackers(&s);
    let times = tracked_times(&ts[0]);
    assert_eq!(times.iter().map(|t| frame(*t)).collect::<Vec<_>>(), (frame(REFERENCE)..FRAMES).collect::<Vec<_>>());
    assert_eq!(r["frames"], json!(times.len()));
    assert_follows_the_plane(&ts[0]);
}

#[test]
fn backward_tracks_from_the_start_to_the_reference_only() {
    let mut s = scene("backward");
    let r = run(&mut s, json!({"track": "backward"})).expect("tracked");
    let ts = trackers(&s);
    let times = tracked_times(&ts[0]);
    assert_eq!(times.iter().map(|t| frame(*t)).collect::<Vec<_>>(), (0..=frame(REFERENCE)).collect::<Vec<_>>());
    assert_eq!(r["frames"], json!(times.len()));
    assert_follows_the_plane(&ts[0]);
}

#[test]
fn a_track_value_that_is_not_a_direction_is_refused() {
    let mut s = scene("badtrack");
    let err = run(&mut s, json!({"track": "sideways"})).expect_err("refused");
    assert!(err.contains("forward, backward or both"), "{err}");
    assert!(trackers(&s).is_empty());
}

#[test]
fn already_tracked_pins_the_target_from_the_existing_tracker_without_tracking_again() {
    let mut s = scene("reuse");
    let first = run(&mut s, json!({"track": "both"})).expect("tracked");
    let before = trackers(&s);
    let insert = s.insert;
    let r = run(&mut s, json!({"target": insert})).expect("pinned from the tracker");
    let after = trackers(&s);
    assert_eq!(after.len(), 1, "no second tracker");
    assert_eq!(r["tracker"], first["tracker"]);
    assert_eq!(r["applied"], json!(FRAMES));
    assert_eq!(tracked_times(&after[0]), tracked_times(&before[0]));
    let keys = pin_keys(&s);
    assert_eq!(keys.len(), FRAMES);
    for (time, ul) in keys {
        let c = corner_at(&after[0], 0, time);
        assert!((ul[0] - c[0]).abs() < 1e-6 && (ul[1] - c[1]).abs() < 1e-6, "{time}: {ul:?} vs {c:?}");
    }
}

#[test]
fn already_tracked_with_nothing_tracked_is_a_clear_error() {
    let mut s = scene("nothing");
    let insert = s.insert;
    let err = run(&mut s, json!({"target": insert})).expect_err("nothing to reuse");
    assert!(err.contains("no Perspective tracker"), "{err}");
    assert!(trackers(&s).is_empty());
}

#[test]
fn frames_that_fail_to_track_are_held_and_reported() {
    let mut s = scene("held");
    let lost = 0.7;
    let inner = s.e.project.comp(s.comp).and_then(|c| c.layer(s.plate)).and_then(|l| l.source).expect("the plate's comp");
    let image = s.e.project.comp(inner).and_then(|c| c.layers.first()).map(|l| l.id).expect("the plane layer");
    for (t, v) in [(lost - 0.1, 100.0), (lost, 0.0), (lost + 0.1, 100.0)] {
        s.e.execute("prop.addKey", json!({"layer": image, "comp": inner, "path": "transform/opacity", "time": t, "value": v})).expect("opacity key");
    }
    let r = run(&mut s, json!({"track": "both"})).expect("tracked");
    let held: Vec<usize> = r["held"].as_array().expect("held frames").iter().filter_map(Json::as_f64).map(frame).collect();
    assert!(held.contains(&frame(lost)), "{held:?}");
    assert!(!held.contains(&frame(REFERENCE)));
    assert_eq!(r["frames"], json!(FRAMES), "held frames still key the tracker");
    let t = &trackers(&s)[0];
    let conf = t.groups().next().and_then(|pg| pg.get("confidence")).expect("confidence");
    assert_eq!(conf.at(lost).num(), 0.0);
    assert_eq!(conf.at(REFERENCE).num(), 100.0);
}
