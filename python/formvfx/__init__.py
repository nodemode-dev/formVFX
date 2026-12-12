"""Drive the running formvfx from Python.

Every call is a formvfx command sent to the open window, so each change shows there, is one step in History and
can be undone. Standard library only.

    import formvfx
    comp = formvfx.new_comp("Title", 1920, 1080, duration=5)
    title = comp.add_text("Hello", size=120)
    title.prop("transform/opacity").key(0, 0).key(1, 100)
    formvfx.render_frame(comp, 1.0, "/tmp/title.png")
"""

from __future__ import annotations

import json
import os
import urllib.error
import urllib.request
from typing import Any

__all__ = ["FormvfxError", "run", "state", "comps", "comp", "new_comp", "Comp", "Layer", "Prop", "render_frame", "undo"]


class FormvfxError(RuntimeError):
    pass


def _url() -> str:
    url = os.environ.get("FORMVFX_URL", "").strip().rstrip("/")
    if url:
        return url
    return f"http://127.0.0.1:{os.environ.get('FORMVFX_PORT', '8250')}"


def _rpc(method: str, params: dict) -> Any:
    headers = {"Content-Type": "application/json", "x-formvfx-local": "1", "x-formvfx-source": os.environ.get("FORMVFX_AGENT_NAME") or "python"}
    token = os.environ.get("FORMVFX_AGENT_TOKEN")
    if token:
        headers["x-formvfx-agent-token"] = token
    body = json.dumps({"jsonrpc": "2.0", "id": 1, "method": method, "params": params}).encode()
    req = urllib.request.Request(f"{_url()}/api/rpc", data=body, method="POST", headers=headers)
    try:
        with urllib.request.urlopen(req, timeout=float(os.environ.get("FORMVFX_TIMEOUT", "900"))) as r:
            reply = json.loads(r.read().decode() or "{}")
    except urllib.error.URLError as exc:
        raise FormvfxError(f"formvfx is not answering at {_url()}: {exc}") from None
    if "error" in reply:
        raise FormvfxError(reply["error"].get("message", "error"))
    return reply.get("result")


def run(command: str, **params: Any) -> Any:
    """Run one formvfx command by id (formvfx's command list names them all) with keyword parameters."""
    return _rpc("command.execute", {"command": command, "params": params})


def state() -> dict:
    """The open project, active composition, selection and time."""
    return run("project.summary")


def undo() -> Any:
    return run("edit.undo")


class Prop:
    def __init__(self, layer: "Layer", path: str):
        self.layer, self.path = layer, path

    @property
    def value(self) -> Any:
        return run("prop.get", comp=self.layer.comp.id, layer=self.layer.id, path=self.path).get("value")

    def set(self, value: Any) -> "Prop":
        run("prop.set", comp=self.layer.comp.id, layer=self.layer.id, path=self.path, value=value)
        return self

    def key(self, time: float, value: Any) -> "Prop":
        """Add a keyframe at a time in layer seconds."""
        run("prop.addKey", comp=self.layer.comp.id, layer=self.layer.id, path=self.path, time=time, value=value)
        return self

    def expression(self, text: str) -> "Prop":
        run("prop.setExpression", comp=self.layer.comp.id, layer=self.layer.id, path=self.path, expression=text)
        return self

    def __repr__(self) -> str:
        return f"Prop({self.layer.name!r}, {self.path!r})"


class Layer:
    def __init__(self, comp: "Comp", lid: int, name: str = ""):
        self.comp, self.id, self.name = comp, lid, name

    def prop(self, path: str) -> Prop:
        return Prop(self, path)

    def effect(self, effect: str, **params: Any) -> dict:
        out = run("effect.apply", comp=self.comp.id, layers=[self.id], effect=effect)
        applied = (out.get("applied") or [{}])[0]
        for k, v in params.items():
            run("prop.set", comp=self.comp.id, layer=self.id, path=f"effects/#{applied.get('index')}/{k}", value=v)
        return applied

    def recipe(self, name: str, **params: Any) -> Any:
        return run("recipe.apply", comp=self.comp.id, layer=self.id, recipe=name, params=params)

    def anchor(self, horizontal: str, vertical: str, **opts: Any) -> Any:
        return run("layer.anchorToFrame", comp=self.comp.id, layers=[self.id], horizontal=horizontal, vertical=vertical, **opts)

    def __repr__(self) -> str:
        return f"Layer({self.id}, {self.name!r})"


class Comp:
    def __init__(self, cid: int, name: str = ""):
        self.id, self.name = cid, name

    def info(self) -> dict:
        return run("comp.info", comp=self.id)

    @property
    def layers(self) -> list[Layer]:
        return [Layer(self, int(l["id"]), l.get("name", "")) for l in self.info().get("layers", [])]

    def layer(self, name_or_id: Any) -> Layer:
        for l in self.layers:
            if l.id == name_or_id or l.name == name_or_id:
                return l
        raise FormvfxError(f"no layer {name_or_id!r} in {self.name}")

    def _new(self, command: str, **params: Any) -> Layer:
        out = run(command, comp=self.id, **params)
        lid = int(out.get("layer") or out.get("id"))
        return Layer(self, lid, str(params.get("name") or params.get("text") or ""))

    def add_solid(self, name: str = "Solid", color: Any = "#808080", **params: Any) -> Layer:
        return self._new("layer.newSolid", name=name, color=color, **params)

    def add_text(self, text: str, **params: Any) -> Layer:
        return self._new("layer.newText", text=text, **params)

    def add_shape(self, kind: str = "rect", **params: Any) -> Layer:
        return self._new("layer.newShape", kind=kind, **params)

    def add_procedural(self, recipe: str | None = None, **params: Any) -> Layer:
        extra = {"recipe": recipe} if recipe else {}
        return self._new("layer.newProcedural", **extra, **params)

    def variants(self, *presets: str) -> Any:
        return run("comp.aspectVariants", comp=self.id, presets=list(presets)) if presets else run("comp.aspectVariants", comp=self.id)

    def __repr__(self) -> str:
        return f"Comp({self.id}, {self.name!r})"


def comps() -> list[Comp]:
    items = state().get("items") or []
    return [Comp(int(i["id"]), i.get("name", "")) for i in items if str(i.get("type", "")).lower() in ("comp", "composition", "compitem")]


def comp(name_or_id: Any = None) -> Comp:
    """A composition by name or id; with none, the active one."""
    if name_or_id is None:
        info = run("comp.info")
        return Comp(int(info["id"]), info.get("name", ""))
    for c in comps():
        if c.id == name_or_id or c.name == name_or_id:
            return c
    raise FormvfxError(f"no composition {name_or_id!r}")


def new_comp(name: str, width: int = 1920, height: int = 1080, duration: float = 10.0, frame_rate: float = 30.0, **params: Any) -> Comp:
    out = run("comp.new", name=name, width=width, height=height, duration=duration, frameRate=frame_rate, **params)
    return Comp(int(out["comp"]), name)


def render_frame(c: Comp, time: float, path: str) -> Any:
    """Save one frame of a composition as a PNG at an absolute path."""
    return run("comp.saveFrameAs", comp=c.id, time=time, path=path)
