import os
import platform

from fastapi import APIRouter, HTTPException
from fastapi.responses import PlainTextResponse

from .. import __version__, native
from ..core import config, window_flags, window_key
from ..engine.host import host

router = APIRouter(tags=["system"])


@router.get("/api/health")
def health() -> dict:
    return {"status": "ok", "name": "formvfx", "version": __version__, "core": host.available, "error": host.error}


@router.get("/api/version")
def version() -> dict:
    ok, core = native.available()
    return {"version": __version__, "core": core if ok else None}


NOTICES_CAP = 16 * 1024 * 1024


@router.get("/api/notices", response_class=PlainTextResponse)
def notices() -> str:
    try:
        with open(config.notices_path(), encoding="utf-8") as handle:
            text = handle.read(NOTICES_CAP + 1)
    except OSError:
        raise HTTPException(404, "The third-party notices are not in this build")
    if len(text) > NOTICES_CAP:
        raise HTTPException(500, "The third-party notices file is larger than expected")
    return text


@router.post("/api/window/key")
def claim_window_key() -> dict:
    if window_key.stdout_mode():
        raise HTTPException(404, "Not Found")
    key = window_key.claim()
    if key is None:
        raise HTTPException(409, "Another window already holds this engine's window key; use that window, or restart formvfx")
    return {"key": key}


@router.post("/api/window/check")
def check_window_key() -> dict:
    return {"ok": True}


@router.get("/api/window/flags")
def flags() -> dict:
    return window_flags.read()


@router.post("/api/window/flags")
def keep_flags(values: dict) -> dict:
    return window_flags.write(values)


@router.get("/api/system")
def system() -> dict:
    return {
        "version": __version__,
        "platform": platform.system().lower(),
        "machine": platform.machine(),
        "python": platform.python_version(),
        "desktop": config.DESKTOP,
        "frozen": config.FROZEN,
        "dataDir": str(config.data_dir()),
        "home": os.path.expanduser("~"),
        "core": host.available,
        "error": host.error,
        "revision": host.revision,
        "busy": host.busy,
        "windows": len(host.bus.windows()),
        "agentsPolicy": config.agents_policy(),
        "secondWindowClaim": window_key.STATE["secondClaim"],
    }
