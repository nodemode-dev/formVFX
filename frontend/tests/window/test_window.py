import contextlib
import os
import shutil
import socket
import subprocess
import sys
import tempfile
import time
import urllib.request
from pathlib import Path

import pytest

WINDOW_DIR = Path(__file__).resolve().parent
REPO = WINDOW_DIR.parents[2]

APP_ID = "formvfx"
ENGINE_DIR = REPO / "backend"
ENGINE_CMD = [sys.executable, "-m", "uvicorn", "app.main:app", "--host", "127.0.0.1", "--port", "{port}"]
ENGINE_ENV = {"FORMVFX_DATA_DIR": "{data}", "FORMVFX_PORT": "{port}", "FORMVFX_DIST": "{dist}", "FORMVFX_AGENTS": "allow"}
CLEAR_ENV_PREFIX = "FORMVFX_"
DIST = REPO / "frontend" / "dist"
HEALTH_PATH = "/api/health"
PAGES = ["/", "/splash.html"]
SETTLE_MS = 3000
CLS_LIMIT = 0.0
IGNORED_REQUESTS = []

CPU_SLOWDOWN = 4
NETWORK = {"offline": False, "latency": 150, "downloadThroughput": 1_600_000 / 8, "uploadThroughput": 750_000 / 8}

CLS_PROBE = """
window.__cls = 0;
window.__shifts = [];
new PerformanceObserver((list) => {
  for (const e of list.getEntries()) {
    if (e.hadRecentInput) continue;
    window.__cls += e.value;
    const who = (e.sources || []).map((s) => s.node ? `${s.node.nodeName}.${String(s.node.className || '').trim().split(/\\s+/)[0]}` : '?');
    window.__shifts.push(`${Math.round(e.startTime)}ms ${e.value.toExponential(2)} ${who.join(',')}`);
  }
}).observe({ type: 'layout-shift', buffered: true });
"""


def free_port():
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


@contextlib.contextmanager
def started_engine():
    assert (DIST / "index.html").is_file(), f"build the window first: {DIST} has no index.html (npm run build)"
    port = free_port()
    sandbox = Path(tempfile.mkdtemp(prefix=f"{APP_ID}-window-"))
    (sandbox / "data").mkdir()
    (sandbox / "home").mkdir()
    values = {"port": str(port), "data": str(sandbox / "data"), "dist": str(DIST)}
    env = {k: v for k, v in os.environ.items() if not k.startswith(CLEAR_ENV_PREFIX)}
    env.update({k: v.format(**values) for k, v in ENGINE_ENV.items()})
    env["HOME"] = str(sandbox / "home")
    proc = subprocess.Popen([a.format(**values) for a in ENGINE_CMD], cwd=ENGINE_DIR, env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
    base = f"http://127.0.0.1:{port}"
    deadline = time.monotonic() + 90
    while time.monotonic() < deadline and proc.poll() is None:
        try:
            with urllib.request.urlopen(base + HEALTH_PATH, timeout=2) as r:
                if r.status == 200:
                    break
        except OSError:
            time.sleep(0.25)
    else:
        proc.kill()
        out = proc.communicate(timeout=5)[0].decode("utf-8", "replace")
        raise RuntimeError(f"engine did not answer {HEALTH_PATH}:\n{out[-4000:]}")
    yield base
    proc.terminate()
    try:
        proc.wait(timeout=10)
    except subprocess.TimeoutExpired:
        proc.kill()
    shutil.rmtree(sandbox, ignore_errors=True)


@pytest.fixture(scope="module")
def engine():
    with started_engine() as base:
        yield base


@pytest.fixture
def own_engine():
    with started_engine() as base:
        yield base


def ignored(url):
    return any(part in url for part in IGNORED_REQUESTS)


@pytest.mark.parametrize("path", PAGES)
def test_window_loads_throttled_without_shift_errors_or_refusals(engine, path):
    from playwright.sync_api import sync_playwright

    errors, failed = [], []
    with sync_playwright() as p:
        browser = p.chromium.launch()
        page = browser.new_page(viewport={"width": 1440, "height": 900})
        page.add_init_script(CLS_PROBE)
        cdp = page.context.new_cdp_session(page)
        cdp.send("Emulation.setCPUThrottlingRate", {"rate": CPU_SLOWDOWN})
        cdp.send("Network.enable")
        cdp.send("Network.emulateNetworkConditions", NETWORK)
        page.on("console", lambda m: errors.append(m.text) if m.type == "error" else None)
        page.on("pageerror", lambda e: errors.append(str(e)))
        page.on("requestfailed", lambda r: failed.append(f"{r.url} {r.failure}") if not ignored(r.url) else None)
        page.on("response", lambda r: failed.append(f"{r.url} {r.status}") if r.status >= 400 and not ignored(r.url) else None)
        page.goto(engine + path, wait_until="load", timeout=120_000)
        page.wait_for_load_state("networkidle", timeout=120_000)
        page.wait_for_timeout(SETTLE_MS)
        cls = page.evaluate("window.__cls")
        shifts = page.evaluate("window.__shifts")
        title = page.title()
        browser.close()
    assert title, "the window has a title"
    assert not [f for f in failed if " 403" in f], f"requests refused by the guard: {failed}"
    assert not failed, f"failed requests: {failed}"
    assert not errors, f"console errors: {errors}"
    assert cls <= CLS_LIMIT, f"layout shift {cls}: {shifts}"



def post(base, path, body, extra=None):
    import json

    req = urllib.request.Request(base + path, data=json.dumps(body).encode(), method="POST", headers={"x-formvfx-local": "1", "content-type": "application/json", **(extra or {})})
    with urllib.request.urlopen(req, timeout=30) as r:
        return json.loads(r.read().decode("utf-8") or "null")


def test_new_project_asks_before_unsaved_changes_are_replaced(own_engine):
    engine = own_engine
    from playwright.sync_api import sync_playwright

    key = post(engine, "/api/window/key", {})["key"]
    run = lambda command, params: post(engine, "/api/rpc", {"jsonrpc": "2.0", "id": 1, "method": "command.execute", "params": {"command": command, "params": params}}, {"x-formvfx-window-key": key})["result"]
    with sync_playwright() as p:
        browser = p.chromium.launch()
        page = browser.new_page(viewport={"width": 1440, "height": 900})
        page.add_init_script(f"window.__FORMVFX_WINDOW_KEY = {key!r};")
        page.goto(engine + "/", wait_until="load", timeout=120_000)
        page.wait_for_load_state("networkidle", timeout=120_000)
        run("comp.new", {"name": "Unsaved work"})
        page.wait_for_timeout(1000)
        page.keyboard.press("Meta+Alt+N" if sys.platform == "darwin" else "Control+Alt+N")
        dialog = page.locator(".cv-savechanges")
        dialog.wait_for(state="visible", timeout=10_000)
        dialog.get_by_role("button", name="Cancel").click()
        page.wait_for_timeout(500)
        summary = run("project.summary", {})
        browser.close()
    assert summary["dirty"] is True
    assert "Unsaved work" in [i["name"] for i in summary["items"]]
