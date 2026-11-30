"""The Python packages frozen into the engine, per platform, read from installed distributions or from wheel files."""

import hashlib
import importlib.metadata as md
import os
import pathlib
import re
import zipfile
from typing import Dict, List, Optional, Set, Tuple

TARGETS = {
    "darwin": {"sys_platform": "darwin", "platform_system": "Darwin", "os_name": "posix", "platform_machine": "arm64"},
    "linux": {"sys_platform": "linux", "platform_system": "Linux", "os_name": "posix", "platform_machine": "x86_64"},
    "win32": {"sys_platform": "win32", "platform_system": "Windows", "os_name": "nt", "platform_machine": "AMD64"},
}
PYTHON = {"python_version": "3.12", "python_full_version": "3.12.0", "implementation_name": "cpython",
          "platform_python_implementation": "CPython"}
# What each platform's engine is frozen from (backend/oc_install, backend/oc_install.bat). maturin builds fvx_core and
# is not frozen into the engine.
REQUIREMENTS = {"darwin": "backend/requirements_macos.txt", "linux": "backend/requirements.txt", "win32": "backend/requirements.txt"}
BUILD_ONLY = {"maturin"}
LICENCE_NAME = re.compile(r"^(licen[cs]e|copying|notice|authors|copyright)", re.IGNORECASE)
LICENCE_DIR = re.compile(r"(^|/)licen[cs]es?/", re.IGNORECASE)
CODE_SUFFIXES = (".py", ".pyc", ".pyi", ".so", ".dylib", ".pyd", ".dll")
ROOT_LINE = re.compile(r"\s*([A-Za-z0-9._-]+)\s*(\[([^\]]*)\])?\s*(==\s*([^\s;#]+))?\s*(;(.*))?$")


def norm(name: str) -> str:
    return re.sub(r"[-_.]+", "-", name).lower()


class WheelDistribution(md.Distribution):
    """A distribution read straight from a .whl file, so the notices can cover a platform this machine is not."""

    def __init__(self, path: str) -> None:
        self._zip = zipfile.ZipFile(path)
        self._info = next(n.split("/", 1)[0] for n in self._zip.namelist() if n.split("/", 1)[0].endswith(".dist-info"))

    def read_text(self, filename: str) -> Optional[str]:
        try:
            return self._zip.read(f"{self._info}/{filename}").decode("utf-8", "replace")
        except KeyError:
            return None

    def locate_file(self, path):
        return zipfile.Path(self._zip, str(path))


def _marker_ok(marker: str, target: str, extras: Set[str]) -> bool:
    if not marker.strip():
        return True
    from packaging.markers import Marker

    parsed = Marker(marker.strip())
    env = {**PYTHON, **TARGETS[target]}
    return any(parsed.evaluate({**env, "extra": extra}) for extra in (extras or {""}))


def roots(repo: str, target: str) -> Dict[str, Tuple[Optional[str], Set[str]]]:
    """name -> (pinned version or None, requested extras) for one platform's requirements file."""
    found: Dict[str, Tuple[Optional[str], Set[str]]] = {}
    with open(os.path.join(repo, REQUIREMENTS[target]), encoding="utf-8") as handle:
        for line in handle:
            match = ROOT_LINE.match(line.split("#", 1)[0].rstrip())
            if not match or not match.group(1) or norm(match.group(1)) in BUILD_ONLY:
                continue
            if not _marker_ok(match.group(7) or "", target, set()):
                continue
            extras = {e.strip() for e in (match.group(3) or "").split(",") if e.strip()}
            found[norm(match.group(1))] = (match.group(5), extras)
    return found


def wheel_pool(folder: Optional[str]) -> Dict[str, md.Distribution]:
    pool: Dict[str, md.Distribution] = {}
    if folder and os.path.isdir(folder):
        for name in sorted(os.listdir(folder)):
            if name.endswith(".whl"):
                dist = WheelDistribution(os.path.join(folder, name))
                pool[norm(dist.metadata["Name"])] = dist
    return pool


def closure(repo: str, target: str, pool: Optional[Dict[str, md.Distribution]] = None,
            missing: Optional[Set[str]] = None) -> Dict[str, md.Distribution]:
    """Everything one platform's engine freezes: its roots and what they require there, extras followed."""
    found: Dict[str, md.Distribution] = {}
    queue = [(name, extras) for name, (_pin, extras) in roots(repo, target).items()]
    done: Set[Tuple[str, str]] = set()
    while queue:
        name, extras = queue.pop()
        key = (name, ",".join(sorted(extras)))
        if key in done:
            continue
        done.add(key)
        dist = _distribution(name, pool)
        if dist is None:
            if missing is not None:
                missing.add(name)
            continue
        found[name] = dist
        for requirement in dist.requires or []:
            spec, _, marker = requirement.partition(";")
            if not _marker_ok(marker, target, extras):
                continue
            match = re.match(r"\s*([A-Za-z0-9._-]+)\s*(\[([^\]]*)\])?", spec)
            if match:
                wanted = {e.strip() for e in (match.group(3) or "").split(",") if e.strip()}
                queue.append((norm(match.group(1)), wanted))
    return found


def _distribution(name: str, pool: Optional[Dict[str, md.Distribution]]) -> Optional[md.Distribution]:
    if pool is not None:
        return pool.get(name)
    try:
        return md.distribution(name)
    except md.PackageNotFoundError:
        return None


def licence_files(dist: md.Distribution) -> List[Tuple[str, str]]:
    picked, seen = [], set()
    for path in sorted(dist.files or [], key=str):
        text = str(path).replace("\\", "/")
        base = text.rsplit("/", 1)[-1]
        if text.endswith(CODE_SUFFIXES) or not (LICENCE_NAME.match(base) or LICENCE_DIR.search(text)):
            continue
        try:
            body = dist.locate_file(path).read_text(encoding="utf-8", errors="replace")
        except (OSError, KeyError):
            continue
        digest = hashlib.sha256(body.encode()).hexdigest()
        if digest not in seen:
            seen.add(digest)
            picked.append((text, body))
    return picked


def licence(dist: md.Distribution) -> str:
    meta = dist.metadata
    for value in (meta.get("License-Expression"), meta.get("License")):
        if value and len(value) < 120 and "\n" not in value.strip():
            return value.strip()
    classifiers = [c.rsplit("::", 1)[-1].strip() for c in meta.get_all("Classifier") or [] if c.startswith("License ::")]
    return ", ".join(classifiers) or "see the licence text"


def source(dist: md.Distribution) -> str:
    meta = dist.metadata
    urls = [u.split(",", 1)[-1].strip() for u in meta.get_all("Project-URL") or []]
    return meta.get("Home-page") or (urls[0] if urls else f"https://pypi.org/project/{meta['Name']}/")
