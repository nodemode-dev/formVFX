import importlib.util
import sys

from conftest import LOCAL_HEADER, REPO

NOTICES = REPO / "THIRD-PARTY-NOTICES.txt"


def _notices():
    sys.path.insert(0, str(REPO / "setup"))
    try:
        spec = importlib.util.spec_from_file_location("formvfx_setup_notices", REPO / "setup" / "notices.py")
        module = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(module)
        return module
    finally:
        sys.path.remove(str(REPO / "setup"))


def test_the_engine_serves_the_third_party_notices(client):
    res = client.get("/api/notices", headers=LOCAL_HEADER)
    assert res.status_code == 200 and res.headers["content-type"].startswith("text/plain")
    for line in ("runtime: python ", "runtime: pyinstaller ", "python: fastapi ", "npm: @xterm/xterm ", "crate: pyo3 ",
                 "crate: tauri ", "binary: ffmpeg "):
        assert line in res.text


def test_missing_notices_are_reported_not_invented(client, tmp_path, monkeypatch):
    from app.core import config

    monkeypatch.setattr(config, "notices_path", lambda: tmp_path / "none.txt")
    assert client.get("/api/notices", headers=LOCAL_HEADER).status_code == 404


def test_the_frozen_engine_reads_the_notices_from_its_bundle(tmp_path, monkeypatch):
    from app.core import config

    monkeypatch.setattr(config, "FROZEN", True)
    monkeypatch.setattr(sys, "_MEIPASS", str(tmp_path), raising=False)
    assert config.notices_path() == tmp_path / "THIRD-PARTY-NOTICES.txt"


def test_the_notices_cover_everything_that_ships_here():
    assert _notices().check() == []


def test_the_check_names_what_ships_without_a_notice_and_what_no_longer_ships(tmp_path):
    notices = _notices()
    sections = notices.previous()
    by_kind = {kind: next(s for s in sections if s.kind == kind) for kind in ("npm", "crate", "binary")}
    stale = notices.Section("crate", "gone-crate", "0.0.1", "MIT", "https://crates.io/crates/gone-crate", [])
    kept = [s for s in sections if s not in by_kind.values()] + [stale]
    copy = tmp_path / "THIRD-PARTY-NOTICES.txt"
    copy.write_text(notices.render(kept), encoding="utf-8")
    problems = notices.check(copy)
    for kind, section in by_kind.items():
        assert f"{kind} {section.name} {section.version} ships but has no notice" in problems
    assert "crate gone-crate 0.0.1 has a notice but no longer ships" in problems
    missing = notices.check(tmp_path / "none.txt")
    assert len(missing) == 1 and missing[0].endswith("none.txt is missing")


def test_the_file_reads_back_to_the_same_text():
    notices = _notices()
    text = NOTICES.read_text(encoding="utf-8")
    assert notices.render(notices.parse(text)) == text


def test_the_python_list_follows_each_platform_and_the_requested_extras():
    notices = _notices()
    by_name = {}
    for section in notices.previous():
        if section.kind == "python":
            by_name.setdefault(section.name, set()).update(section.platforms.split(", "))
    assert by_name["pywinpty"] == {"Windows"}
    assert by_name["secretstorage"] == {"Linux"}
    assert {"macOS", "Linux", "Windows"} <= by_name["websockets"]
    assert "maturin" not in by_name and "pytest" not in by_name


def test_crates_without_a_licence_file_carry_the_vendored_text_and_its_source():
    notices = _notices()
    vendored = REPO / "setup" / "licence_texts" / "crate"
    folders = sorted(path for path in vendored.iterdir() if path.is_dir())
    by_key = {f"{s.name}-{s.version}": s for s in notices.previous() if s.kind == "crate"}
    assert folders
    for folder in folders:
        assert (folder / "SOURCE.txt").is_file()
        section = by_key[folder.name]
        names = sorted(p.name for p in folder.iterdir() if p.name != "SOURCE.txt")
        assert [name for name, _body in section.files] == names
        assert section.note.endswith(f"Source record: setup/licence_texts/crate/{folder.name}/SOURCE.txt.")
    assert all(s.note != notices.CRATE_NOTES["no-files"] for s in by_key.values())
