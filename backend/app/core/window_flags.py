from __future__ import annotations

import json
import os
import threading
from pathlib import Path

from . import config

NAMES = ("dockTour",)
_lock = threading.Lock()


def _path() -> Path:
    return config.data_dir() / "window-flags.json"


def read() -> dict[str, bool]:
    try:
        kept = json.loads(_path().read_text(encoding="utf-8"))
    except (OSError, ValueError):
        kept = {}
    return {name: isinstance(kept, dict) and kept.get(name) is True for name in NAMES}


def write(values: dict) -> dict[str, bool]:
    with _lock:
        now = {**read(), **{name: values[name] is True for name in NAMES if name in values}}
        path = _path()
        part = path.with_name(f"{path.name}.{os.getpid()}.part")
        part.write_text(json.dumps(now), encoding="utf-8")
        os.replace(part, path)
        return now
