use super::Engine;
use crate::model::{ItemKind, Layer, Project, Switches};

const WHOLE_PROJECT: [&str; 13] =
    ["comp", "essential", "extensions", "file", "footage", "mediaBrowser", "project", "render", "renderQueue", "script", "scriptui", "view", "window"];

pub fn guards(command: &str) -> bool {
    !WHOLE_PROJECT.contains(&command.split('.').next().unwrap_or(""))
}

fn locked(project: &Project) -> impl Iterator<Item = (u64, &Layer)> {
    project.items.iter().filter_map(|i| if let ItemKind::Comp(c) = &i.kind { Some((i.id, c)) } else { None }).flat_map(|(id, c)| c.layers.iter().filter(|l| l.switches.locked).map(move |l| (id, l)))
}

pub fn any(project: &Project) -> bool {
    locked(project).next().is_some()
}

fn refused(l: &Layer) -> String {
    format!("{} is locked, so nothing was changed (unlock it with its padlock in the Timeline, or layer.setSwitch with switch lock)", l.name)
}

fn edited(was: &Layer, now: &Layer) -> bool {
    let Layer {
        id: _,
        name: _,
        label: _,
        comment: _,
        kind,
        source,
        in_point,
        out_point,
        start_time,
        stretch,
        parent,
        switches,
        blend,
        preserve_transparency,
        track_matte,
        props,
        markers,
        auto_orient,
        environment,
        env_background,
        frame_anchor,
    } = was;
    let n = &now.switches;
    let shown = Switches { video: n.video, audio: n.audio, solo: n.solo, locked: n.locked, shy: n.shy, markers_locked: n.markers_locked, ..switches.clone() };
    let matte = |l: &Option<crate::model::Matte>| l.map(|m| (m.layer, m.kind));
    shown != *n
        || (kind, source, parent) != (&now.kind, &now.source, &now.parent)
        || (in_point, out_point, start_time, stretch) != (&now.in_point, &now.out_point, &now.start_time, &now.stretch)
        || (blend, preserve_transparency, auto_orient) != (&now.blend, &now.preserve_transparency, &now.auto_orient)
        || (environment, env_background, frame_anchor) != (&now.environment, &now.env_background, &now.frame_anchor)
        || matte(track_matte) != matte(&now.track_matte)
        || *markers != now.markers
        || *props != now.props
}

pub fn check(before: &Project, after: &Project) -> Result<(), String> {
    for (cid, was) in locked(before) {
        let Some(c) = after.comp(cid) else { continue };
        let Some(now) = c.layer(was.id) else { return Err(refused(was)) };
        let lost = |id: Option<u64>| id.is_some_and(|x| c.layer(x).is_none());
        if !lost(was.parent) && !lost(was.track_matte.map(|m| m.layer)) && edited(was, now) {
            return Err(refused(was));
        }
    }
    Ok(())
}

impl Engine {
    pub fn unlocked(&self, layer: u64) -> Result<(), String> {
        match locked(&self.project).find(|(_, l)| l.id == layer) {
            Some((_, l)) => Err(refused(l)),
            None => Ok(()),
        }
    }
}
