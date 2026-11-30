"""The Rust crates that ship, read from a Cargo.lock, and their licence files from cargo metadata or the registry cache."""

import glob
import json
import os
import re
import subprocess
import tomllib
from typing import Dict, List, Optional, Tuple

LICENCE_PREFIXES = ("LICENSE", "LICENCE", "COPYING", "NOTICE", "COPYRIGHT", "UNLICENSE", "AUTHORS")
# Licence texts for crates whose published package carries none: setup/licence_texts/crate/<name>-<version>/ holds the
# upstream files (or a text reconstructed from the SPDX licence) and a SOURCE.txt that says where each one came from.
VENDORED = os.path.join(os.path.dirname(os.path.abspath(__file__)), "licence_texts", "crate")
SOURCE_FILE = "SOURCE.txt"
SOURCE_URL = re.compile(r"^  (\S+): (https://\S+)$")
Crate = Tuple[str, str]


def locked_crates(crate_dir: str, root_crate: str) -> List[Crate]:
    """Every registry crate the lock reaches from root_crate, on every platform, build dependencies included."""
    with open(os.path.join(crate_dir, "Cargo.lock"), "rb") as handle:
        packages = tomllib.load(handle)["package"]
    versions: Dict[str, List[str]] = {}
    for package in packages:
        versions.setdefault(package["name"], []).append(package["version"])
    by_key = {(p["name"], p["version"]): p for p in packages}
    root = next(p for p in packages if p["name"] == root_crate)
    seen, queue = set(), [(root["name"], root["version"])]
    while queue:
        key = queue.pop()
        for spec in by_key[key].get("dependencies", []):
            dep = _dependency(spec, versions)
            if dep not in seen:
                seen.add(dep)
                queue.append(dep)
    return sorted(crate for crate in seen if "source" in by_key[crate])


def _dependency(spec: str, versions: Dict[str, List[str]]) -> Crate:
    parts = spec.split(" ")
    if len(parts) >= 2:
        return parts[0], parts[1]
    return parts[0], versions[parts[0]][0]


def cargo_metadata(crate_dir: str, offline: bool) -> Dict[Crate, dict]:
    """cargo metadata for the crate folder, or nothing when cargo cannot answer (FORMVFX_NOTICES_NO_CARGO=1 skips it)."""
    if os.environ.get("FORMVFX_NOTICES_NO_CARGO") == "1":
        return {}
    cargo = os.environ.get("CARGO", "cargo")
    command = [cargo, "metadata", "--format-version", "1", "--locked"] + (["--offline"] if offline else [])
    try:
        done = subprocess.run(command, cwd=crate_dir, capture_output=True, text=True, check=True, timeout=900)
    except (OSError, subprocess.SubprocessError):
        return {}
    return {(p["name"], p["version"]): p for p in json.loads(done.stdout)["packages"]}


def _registry_manifest(crate: Crate) -> Optional[str]:
    home = os.environ.get("CARGO_HOME", os.path.join(os.path.expanduser("~"), ".cargo"))
    found = glob.glob(os.path.join(home, "registry", "src", "*", f"{crate[0]}-{crate[1]}", "Cargo.toml"))
    return found[0] if found else None


def _from_manifest(path: str) -> dict:
    with open(path, "rb") as handle:
        package = tomllib.load(handle).get("package", {})
    return {"license": package.get("license"), "license_file": package.get("license-file"),
            "repository": package.get("repository"), "manifest_path": path}


def describe(crate: Crate, metadata: Dict[Crate, dict]) -> dict:
    meta = metadata.get(crate)
    if meta is None:
        manifest = _registry_manifest(crate)
        meta = _from_manifest(manifest) if manifest else {}
    folder = os.path.dirname(meta["manifest_path"]) if meta.get("manifest_path") else None
    files = _licence_files(folder, meta.get("license_file")) if folder and os.path.isdir(folder) else []
    state = "files" if files else ("no-files" if folder and os.path.isdir(folder) else "missing")
    note = ""
    if state == "no-files":
        files, note = vendored_texts(crate)
        state = "vendored" if files else state
    return {
        "licence": meta.get("license") or ("see licence file" if meta.get("license_file") else "unknown here"),
        "source": meta.get("repository") or f"https://crates.io/crates/{crate[0]}/{crate[1]}",
        "files": files,
        "state": state,
        "note": note,
    }


def vendored_texts(crate: Crate, root: str = VENDORED) -> Tuple[List[Tuple[str, str]], str]:
    """The licence files kept in the repo for a crate that publishes none, and a note naming where they came from."""
    folder = os.path.join(root, f"{crate[0]}-{crate[1]}")
    source_path = os.path.join(folder, SOURCE_FILE)
    if not os.path.isfile(source_path):
        return [], ""
    with open(source_path, encoding="utf-8") as handle:
        source = handle.read()
    files = []
    for name in sorted(os.listdir(folder)):
        if name != SOURCE_FILE and os.path.isfile(os.path.join(folder, name)):
            with open(os.path.join(folder, name), encoding="utf-8", errors="replace") as handle:
                files.append((name, handle.read()))
    return files, _vendored_note(source, f"setup/licence_texts/crate/{crate[0]}-{crate[1]}")


def _vendored_note(source: str, rel: str) -> str:
    lines = source.splitlines()
    urls = ", ".join(match.group(2) for match in map(SOURCE_URL.match, lines) if match)
    record = f"Source record: {rel}/{SOURCE_FILE}."
    if lines and lines[0].startswith("reconstructed from SPDX "):
        spdx = lines[0][len("reconstructed from SPDX "):].split(",")[0]
        holders = next((line.split(": ", 1)[1] for line in lines if line.startswith("Copyright holders")), "")
        named = f" with the holders its metadata names ({holders})" if holders else ""
        return (f"The published crate carries no licence file and none exists upstream; the text below is "
                f"reconstructed from the SPDX {spdx} text ({urls}){named}. {record}")
    later = " (some added upstream after this release)" if "added to the repository later" in source else ""
    what = "texts below are the upstream files" if "," in urls else "text below is the upstream file"
    return f"The published crate carries no licence file; the {what}{later} {urls}. {record}"


def _licence_files(folder: str, named: Optional[str]) -> List[Tuple[str, str]]:
    names = sorted(name for name in os.listdir(folder) if name.upper().startswith(LICENCE_PREFIXES)
                   and os.path.isfile(os.path.join(folder, name)))
    if named and named not in names and os.path.isfile(os.path.join(folder, named)):
        names.append(named)
    files = []
    for name in names:
        with open(os.path.join(folder, name), "r", encoding="utf-8", errors="replace") as handle:
            files.append((name, handle.read()))
    return files
