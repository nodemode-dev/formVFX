from __future__ import annotations

import asyncio
import base64
import concurrent.futures
import json
import mimetypes
import os
import random
import re
import secrets
import shutil
import socket
import ssl
import struct
import threading
import urllib.error
import urllib.parse
import urllib.request
from pathlib import Path
from typing import Any

from .. import __version__
from ..core import config

DEFAULT_ADDRESS = "http://127.0.0.1:8188"
PREFIX = "/formbridge/v1"
STATUS_TIMEOUT = 3.0
TRANSFER_TIMEOUT = 600.0
POLL_SECONDS = 1.5
RECONNECT_SECONDS = 2.0
NOT_INSTALLED = "The FormBridge pack is not installed on this ComfyUI server: install Comfy-FormBridge-Suite into ComfyUI's custom_nodes folder, then restart ComfyUI."
STILL_EXT = {".png", ".jpg", ".jpeg", ".webp", ".tif", ".tiff", ".exr"}
MOVIE_EXT = {".mp4", ".mov", ".mkv", ".webm"}
STILL_SLOTS = {"image", "mask"}
MEDIA_SLOTS = {"image", "mask", "frames", "movie", "video", "media", "keyframes"}
MATTE_KINDS = {"matte", "mask"}
PICTURE_KINDS = {"image", "frames", "movie"}
FINAL = {"done", "failed", "cancelled"}
JOB_ID = re.compile(r"^job_[0-9a-f]{24}$")
FILE_ID = re.compile(r"^f_[0-9a-f]{32}$")
MAX_WS_FRAME = 4 << 20
MAX_WS_MESSAGE = 8 << 20
MAX_WS_HEAD = 16 << 10
MAX_POLL_FAILURES = 40
READINESS_TIMEOUT = 10.0
KEYFRAME_STEP = 8

pool = concurrent.futures.ThreadPoolExecutor(max_workers=4, thread_name_prefix="formvfx-comfy")


class BridgeError(Exception):
    def __init__(self, message: str, status: int = 502, code: str = "bridge", detail: Any = None):
        super().__init__(message)
        self.status = status
        self.code = code
        self.detail = detail


def _settings_path() -> Path:
    return config.data_dir() / "comfy.json"


def clean_address(value: Any) -> str:
    raw = str(value or "").strip().rstrip("/")
    if not raw:
        return DEFAULT_ADDRESS
    if "://" not in raw:
        raw = "http://" + raw
    parts = urllib.parse.urlsplit(raw)
    if parts.scheme not in ("http", "https") or not parts.hostname:
        raise BridgeError("The ComfyUI address must start with http:// or https:// and name a host, for example http://127.0.0.1:8188.", 400, "bad_address")
    if parts.query or parts.fragment or parts.username or parts.password:
        raise BridgeError("The ComfyUI address must be a plain server address, without a query, a fragment or a user name.", 400, "bad_address")
    try:
        port = parts.port
    except ValueError:
        port = -1
    if port is not None and not 0 < port < 65536:
        raise BridgeError("The ComfyUI address has a port that is not a number from 1 to 65535.", 400, "bad_address")
    return f"{parts.scheme}://{parts.netloc}{parts.path.rstrip('/')}"


def load_settings() -> dict:
    out = {"address": DEFAULT_ADDRESS}
    try:
        data = json.loads(_settings_path().read_text(encoding="utf-8"))
        if isinstance(data, dict) and data.get("address"):
            out["address"] = clean_address(data["address"])
    except (OSError, ValueError, BridgeError):
        pass
    return out


def save_settings(values: dict) -> dict:
    current = load_settings()
    if "address" in values:
        current["address"] = clean_address(values.get("address"))
    path = _settings_path()
    tmp = path.with_suffix(".json.tmp")
    tmp.write_text(json.dumps(current, indent=2), encoding="utf-8")
    os.replace(tmp, path)
    return current


class _SameHost(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, req, fp, code, msg, headers, newurl):
        old = urllib.parse.urlsplit(req.full_url)
        new = urllib.parse.urlsplit(urllib.parse.urljoin(req.full_url, newurl))
        if (old.scheme, old.hostname, old.port) != (new.scheme, new.hostname, new.port):
            raise BridgeError("The ComfyUI server sent a redirect to another address, which formvfx does not follow.", 502, "redirect_refused")
        return super().redirect_request(req, fp, code, msg, headers, newurl)


_opener = urllib.request.build_opener(_SameHost)
_direct = urllib.request.build_opener(urllib.request.ProxyHandler({}), _SameHost)


def _opener_for(url: str):
    from ..core.security import loopback

    return _direct if loopback(urllib.parse.urlsplit(url).hostname or "") else _opener


def _headers(extra: dict | None = None) -> dict:
    h = {"X-FormBridge-Contract": "1", "X-FormBridge-Client": f"formvfx/{__version__}", "Accept": "application/json"}
    if extra:
        h.update(extra)
    return h


def _plain(exc: Exception, address: str) -> BridgeError:
    if isinstance(exc, BridgeError):
        return exc
    if isinstance(exc, (socket.timeout, TimeoutError)):
        return BridgeError(f"The ComfyUI server at {address} did not answer in time.", 504, "timeout")
    reason = getattr(exc, "reason", exc)
    if isinstance(reason, ConnectionRefusedError):
        return BridgeError(f"Nothing answers at {address}: start ComfyUI there, or set its address.", 502, "unreachable")
    return BridgeError(f"Could not reach the ComfyUI server at {address} ({reason}).", 502, "unreachable")


def _error_from(status: int, body: bytes) -> BridgeError:
    try:
        err = json.loads(body.decode("utf-8")).get("error") or {}
    except (ValueError, AttributeError):
        err = {}
    code = str(err.get("code") or "http")
    message = str(err.get("message") or f"The ComfyUI server answered {status}.")
    if code == "comfyui_too_old":
        message = message.rstrip(".") + ". Update ComfyUI to the minimum version the handshake names."
    return BridgeError(message, status if 400 <= status < 600 else 502, code, err.get("detail"))


def request(method: str, path: str, *, address: str | None = None, body: Any = None, data: Any = None, length: int | None = None, content_type: str | None = None, timeout: float = STATUS_TIMEOUT, raw: bool = False) -> Any:
    base = address or load_settings()["address"]
    url = base + PREFIX + path
    extra = {}
    if body is not None:
        data = json.dumps(body).encode("utf-8")
        content_type = "application/json"
    if content_type:
        extra["Content-Type"] = content_type
    if length is not None:
        extra["Content-Length"] = str(length)
    req = urllib.request.Request(url, data=data, method=method, headers=_headers(extra))
    try:
        resp = _opener_for(url).open(req, timeout=timeout)
    except urllib.error.HTTPError as exc:
        payload = exc.read() if exc.fp else b""
        if exc.code == 404 and path == "/handshake":
            raise BridgeError(NOT_INSTALLED, 404, "not_installed") from None
        raise _error_from(exc.code, payload) from None
    except Exception as exc:
        raise _plain(exc, base) from None
    if raw:
        return resp
    with resp:
        payload = resp.read()
    try:
        return json.loads(payload.decode("utf-8")) if payload else {}
    except ValueError:
        raise BridgeError("The ComfyUI server answered with something that is not FormBridge JSON: is the address right?", 502, "bad_answer") from None


def handshake(address: str | None = None) -> dict:
    try:
        h = request("GET", "/handshake", address=address)
    except BridgeError as exc:
        if exc.code == "not_installed" or exc.status == 404:
            return {"installed": False, "message": NOT_INSTALLED}
        raise
    comfy = h.get("comfyui") or {}
    out = {"installed": True, **h, "supported": bool(comfy.get("supported", True))}
    if 1 not in (h.get("contract") or [1]):
        out["supported"] = False
        out["message"] = "This FormBridge pack does not serve contract 1: update the pack in ComfyUI's custom_nodes."
    elif not out["supported"]:
        out["message"] = f"This ComfyUI ({comfy.get('version') or 'unknown version'}) is older than the pack needs: update it to {comfy.get('minimum') or 'the newest release'} or later."
    return out


def _ensure_ready(address: str) -> dict:
    h = handshake(address)
    if not h.get("installed"):
        raise BridgeError(h["message"], 409, "not_installed")
    if not h.get("supported"):
        raise BridgeError(h.get("message") or "This ComfyUI server is too old for the pack.", 409, "comfyui_too_old")
    return h


def workflows(address: str | None = None) -> dict:
    return request("GET", "/workflows", address=address)


def workflow(wid: str, address: str | None = None) -> dict:
    return request("GET", f"/workflows/{urllib.parse.quote(wid, safe='.')}", address=address)


def readiness(wid: str, address: str | None = None, timeout: float = STATUS_TIMEOUT) -> dict:
    return request("GET", f"/workflows/{urllib.parse.quote(wid, safe='.')}/readiness", address=address, timeout=timeout)


def readiness_words(ready: dict) -> str:
    if ready.get("ready"):
        return "Ready to run."
    parts = []
    for p in ready.get("packs") or []:
        if not p.get("present"):
            parts.append(f"the {p.get('name')} node pack is missing")
    nodes = [n.get("class") for n in ready.get("nodes") or [] if not n.get("present")]
    if nodes:
        parts.append("missing nodes: " + ", ".join(str(n) for n in nodes))
    for m in ready.get("models") or []:
        if not m.get("present"):
            where = m.get("place") or m.get("folder")
            parts.append(f"model {m.get('file')} goes in {where}" + (" (accept its terms at the source first)" if m.get("gated") else ""))
    return ("Not ready: " + "; ".join(parts) + ".") if parts else "Not ready."


def _multipart(fields: dict, files: list[Path]) -> tuple[Any, int, str]:
    boundary = "formvfx" + secrets.token_hex(12)
    parts: list[Any] = []
    for k, v in fields.items():
        parts.append(f'--{boundary}\r\nContent-Disposition: form-data; name="{k}"\r\n\r\n{v}\r\n'.encode())
    for f in files:
        ctype = mimetypes.guess_type(f.name)[0] or "application/octet-stream"
        name = f.name.replace('"', "_").replace("\r", "_").replace("\n", "_")
        parts.append(f'--{boundary}\r\nContent-Disposition: form-data; name="files"; filename="{name}"\r\nContent-Type: {ctype}\r\n\r\n'.encode())
        parts.append(f)
        parts.append(b"\r\n")
    parts.append(f"--{boundary}--\r\n".encode())
    length = sum(p.stat().st_size if isinstance(p, Path) else len(p) for p in parts)

    def stream():
        for p in parts:
            if isinstance(p, Path):
                with open(p, "rb") as fh:
                    while chunk := fh.read(1 << 20):
                        yield chunk
            else:
                yield p

    return stream(), length, f"multipart/form-data; boundary={boundary}"


def upload(kind: str, files: list[Path], address: str, fps: float | None = None, first_frame: int | None = None) -> dict:
    fields: dict = {"kind": kind}
    if fps:
        fields["fps"] = str(fps)
    if first_frame is not None:
        fields["first_frame"] = str(first_frame)
    data, length, ctype = _multipart(fields, files)
    return request("POST", "/inputs", address=address, data=data, length=length, content_type=ctype, timeout=TRANSFER_TIMEOUT).get("input") or {}


def download(file_id: str, dest: Path, address: str) -> Path:
    if not isinstance(file_id, str) or not FILE_ID.match(file_id):
        raise BridgeError("The FormBridge pack named a result file with an id formvfx does not accept.", 502, "bad_answer")
    resp = request("GET", f"/files/{urllib.parse.quote(file_id, safe='')}", address=address, timeout=TRANSFER_TIMEOUT, raw=True)
    dest.parent.mkdir(parents=True, exist_ok=True)
    tmp = dest.with_name(dest.name + ".part")
    try:
        with resp, open(tmp, "wb") as out:
            shutil.copyfileobj(resp, out, 1 << 20)
        os.replace(tmp, dest)
    except Exception:
        tmp.unlink(missing_ok=True)
        raise
    return dest


def safe_name(value: Any) -> str:
    name = str(value or "").replace("\\", "/").split("/")[-1].strip().replace("\x00", "")
    if name in ("", ".", ".."):
        raise BridgeError("The FormBridge pack named a result file formvfx cannot save safely.", 502, "bad_answer")
    return name


class Follower:
    def __init__(self, address: str, client_id: str):
        self.address = address
        self.client_id = client_id
        self.progress: dict[str, dict] = {}
        self.preview: dict[str, dict] = {}
        self._stop = threading.Event()
        self._thread = threading.Thread(target=self._loop, name="formvfx-comfy-ws", daemon=True)
        self._thread.start()

    def stop(self) -> None:
        self._stop.set()

    def _loop(self) -> None:
        while not self._stop.is_set():
            try:
                self._session()
            except Exception:
                pass
            self._stop.wait(RECONNECT_SECONDS)

    def _session(self) -> None:
        parts = urllib.parse.urlsplit(self.address)
        port = parts.port or (443 if parts.scheme == "https" else 80)
        sock = socket.create_connection((parts.hostname, port), timeout=10)
        if parts.scheme == "https":
            sock = ssl.create_default_context().wrap_socket(sock, server_hostname=parts.hostname)
        try:
            key = base64.b64encode(os.urandom(16)).decode()
            path = (parts.path or "") + "/ws?clientId=" + urllib.parse.quote(self.client_id)
            host = parts.netloc
            sock.sendall((f"GET {path} HTTP/1.1\r\nHost: {host}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\nX-FormBridge-Contract: 1\r\nX-FormBridge-Client: formvfx/{__version__}\r\n\r\n").encode())
            head = b""
            while b"\r\n\r\n" not in head:
                chunk = sock.recv(4096)
                if not chunk or len(head) + len(chunk) > MAX_WS_HEAD:
                    return
                head += chunk
            status, _, rest = head.partition(b"\r\n\r\n")
            if b" 101 " not in status.split(b"\r\n", 1)[0] + b" ":
                return
            sock.settimeout(1.0)
            reader = _FrameReader(sock, rest)
            while not self._stop.is_set():
                try:
                    msg = reader.next()
                except socket.timeout:
                    continue
                if msg is None:
                    return
                self._handle(msg)
        finally:
            try:
                sock.close()
            except OSError:
                pass

    def _handle(self, text: str) -> None:
        try:
            msg = json.loads(text)
        except ValueError:
            return
        kind, data = msg.get("type"), msg.get("data") or {}
        job = data.get("job")
        if not job:
            return
        if kind == "formbridge.progress":
            self.progress[job] = {"value": data.get("value"), "max": data.get("max"), "node": data.get("node")}
        elif kind == "formbridge.preview" and data.get("image"):
            self.preview[job] = {"step": data.get("step"), "steps": data.get("steps"), "width": data.get("width"), "height": data.get("height"), "image": f"data:{data.get('mime') or 'image/jpeg'};base64,{data['image']}"}


class _FrameReader:
    def __init__(self, sock, pending: bytes):
        self.sock = sock
        self.buf = pending
        self.parts: list[bytes] = []
        self.binary = False

    def _frame(self) -> tuple[int, int, bytes] | None | bool:
        buf = self.buf
        if len(buf) < 2:
            return None
        fin, op, n = buf[0] & 0x80, buf[0] & 0x0F, buf[1] & 0x7F
        at = 2
        if n == 126:
            if len(buf) < 4:
                return None
            n, at = struct.unpack("!H", buf[2:4])[0], 4
        elif n == 127:
            if len(buf) < 10:
                return None
            n, at = struct.unpack("!Q", buf[2:10])[0], 10
        if n > MAX_WS_FRAME:
            return False
        mask = None
        if buf[1] & 0x80:
            if len(buf) < at + 4:
                return None
            mask, at = buf[at:at + 4], at + 4
        if len(buf) < at + n:
            return None
        payload, self.buf = buf[at:at + n], buf[at + n:]
        if mask:
            payload = bytes(b ^ mask[i % 4] for i, b in enumerate(payload))
        return fin, op, payload

    def next(self) -> str | None:
        while True:
            got = self._frame()
            if got is False:
                return None
            if got is None:
                chunk = self.sock.recv(65536)
                if not chunk:
                    return None
                self.buf += chunk
                continue
            fin, op, payload = got
            if op == 8:
                return None
            if op == 9:
                self._send(10, payload)
                continue
            if op in (0, 1, 2):
                if op in (1, 2):
                    self.binary = op == 2
                    self.parts = []
                self.parts.append(payload)
                if sum(len(p) for p in self.parts) > MAX_WS_MESSAGE:
                    return None
                if fin:
                    data, self.parts = b"".join(self.parts), []
                    if self.binary:
                        continue
                    return data.decode("utf-8", "replace")

    def _send(self, op: int, payload: bytes) -> None:
        mask = os.urandom(4)
        head = bytes([0x80 | op, 0x80 | len(payload)]) if len(payload) < 126 else bytes([0x80 | op, 0xFE]) + struct.pack("!H", len(payload))
        self.sock.sendall(head + mask + bytes(b ^ mask[i % 4] for i, b in enumerate(payload)))


class Jobs:
    def __init__(self) -> None:
        self.client_id = "formvfx-" + secrets.token_hex(8)
        self.records: dict[str, dict] = {}
        self._follower: Follower | None = None
        self._lock = threading.Lock()
        self.tasks: set[asyncio.Task] = set()

    def follower(self, address: str) -> Follower:
        with self._lock:
            if self._follower is None or self._follower.address != address:
                if self._follower:
                    self._follower.stop()
                self._follower = Follower(address, self.client_id)
            return self._follower

    def settle(self) -> None:
        if any(r["job"].get("state") not in FINAL for r in self.records.values()):
            return
        with self._lock:
            if self._follower is not None:
                self._follower.stop()
                self._follower = None

    def view(self, jid: str) -> dict:
        rec = self.records.get(jid)
        if rec is None:
            raise BridgeError(f"No ComfyUI job {jid} in this formvfx session.", 404, "not_found")
        out: dict = {"job": rec["job"]}
        f = self._follower
        if f and rec["job"].get("state") not in FINAL:
            live = f.progress.get(jid)
            if live:
                out["job"] = {**rec["job"], "progress": live}
        if f and f.preview.get(jid):
            out["preview"] = f.preview[jid]
        if rec.get("landed") is not None:
            out["landed"] = rec["landed"]
        if rec.get("error"):
            out["error"] = rec["error"]
        return out


jobs = Jobs()


async def _io(fn, *args):
    return await asyncio.get_running_loop().run_in_executor(pool, fn, *args)


async def _engine(command: str, params: dict) -> Any:
    from ..engine import rpc

    return await rpc.execute(command, params, "comfy")


async def _project_root(job_id: str) -> Path:
    summary = await _engine("project.summary", {})
    path = summary.get("path") if isinstance(summary, dict) else None
    if path:
        return Path(path).parent / "Footage" / f"comfy-{job_id}"
    return config.data_dir() / "comfy" / job_id


def _item_path(project: dict, item_id: int) -> tuple[str | None, dict]:
    stack: list[Any] = [project]
    while stack:
        cur = stack.pop()
        if isinstance(cur, dict):
            if cur.get("id") == item_id and "name" in cur:
                src = cur.get("kind")
                if isinstance(src, dict) and src.get("type") == "Footage":
                    for k in ("path", "file"):
                        if isinstance(src.get(k), str):
                            return src[k], src
            stack.extend(cur.values())
        elif isinstance(cur, list):
            stack.extend(cur)
    return None, {}


def _sequence_files(first: Path) -> list[Path]:
    stem = first.stem.rstrip("0123456789")
    digits = len(first.stem) - len(stem)
    if not digits:
        return [first]
    return sorted(p for p in first.parent.iterdir() if p.suffix.lower() == first.suffix.lower() and p.stem.startswith(stem) and p.stem[len(stem):].isdigit() and len(p.stem) - len(stem) == digits)


async def _layer_info(src: dict) -> tuple[dict, dict]:
    comp = src.get("comp")
    info = await _engine("comp.info", {"comp": comp} if comp is not None else {})
    lid = src.get("layer")
    row = next((r for r in info.get("layers") or [] if r.get("id") == lid or (isinstance(lid, str) and (r.get("name") == lid or f"#{r.get('index')}" == lid))), None)
    if row is None:
        raise BridgeError(f"There is no layer {lid!r} in that composition.", 400, "bad_source")
    return info, row


def _frame_range(src: dict, info: dict, row: dict) -> tuple[int, int]:
    fps = float(info.get("frameRate") or 30)
    rng = src.get("range") or src.get("frames")
    if rng is not None:
        if not (isinstance(rng, list) and len(rng) == 2 and all(isinstance(v, int) and not isinstance(v, bool) for v in rng) and rng[0] <= rng[1]):
            raise BridgeError("The frame range must be two whole frame numbers, first then last.", 400, "bad_source")
        return rng[0], rng[1]
    wa = info.get("workArea")
    if isinstance(wa, list) and len(wa) == 2:
        start, end = float(wa[0]), float(wa[1])
    elif isinstance(wa, dict):
        start, end = float(wa.get("start", 0)), float(wa.get("start", 0)) + float(wa.get("duration", info.get("duration") or 0))
    else:
        start, end = float(row.get("in") or 0), float(row.get("out") or info.get("duration") or 0)
    return round(start * fps), max(round(start * fps), round(end * fps) - 1)


async def _render_range(info: dict, first: int, last: int, folder: Path, exr: bool) -> list[Path]:
    fps = float(info.get("frameRate") or 30)
    folder.mkdir(parents=True, exist_ok=True)
    ext = "exr" if exr else "png"
    files = []
    for n in range(first, last + 1):
        path = folder / f"plate_{n:05d}.{ext}"
        await _engine("comp.saveFrameAs", {"path": str(path), "time": n / fps, "comp": info.get("id")})
        files.append(path)
    if not all(p.is_file() for p in files):
        raise BridgeError("The engine did not write every frame of the plate.", 500, "plate_failed")
    return files


def _check_count(count: int, limits: dict) -> None:
    for key, words in (("max_frames", "frames"), ("max_files_per_input", "files in one input")):
        cap = limits.get(key)
        if isinstance(cap, int) and cap > 0 and count > cap:
            raise BridgeError(f"The plate has {count} frames, and this ComfyUI server takes at most {cap} {words}: shorten the range.", 413, "too_large")


def _movie_refused(slot: str) -> BridgeError:
    return BridgeError(f"The {slot} slot needs a movie file: pick a movie footage layer or a movie file as its source.", 400, "bad_source")


async def _direct_footage(row: dict, info: dict, first: int, last: int) -> Path | None:
    if row.get("type") != "Footage" or row.get("source") is None or row.get("effects") or row.get("masks") or row.get("animated"):
        return None
    if abs(float(row.get("stretch") or 100) - 100) > 1e-6 or abs(float(row.get("in") or 0) - float(row.get("start") or 0)) > 1e-6:
        return None
    found, item = _item_path(await _engine_project(), row["source"])
    if not found or not Path(found).is_file():
        return None
    fps = float(info.get("frameRate") or 30)
    length = float(item.get("duration") or 0)
    if abs(float(row.get("out") or 0) - float(row.get("in") or 0) - length) > 0.5 / fps:
        return None
    if first != round(float(row.get("in") or 0) * fps) or last != round(float(row.get("out") or 0) * fps) - 1:
        return None
    return Path(found)


async def _save_still(info: dict, frame: int, path: Path) -> Path:
    fps = float(info.get("frameRate") or 30)
    path.parent.mkdir(parents=True, exist_ok=True)
    await _engine("comp.saveFrameAs", {"path": str(path), "time": frame / fps, **({"comp": info["id"]} if info.get("id") is not None else {})})
    if not path.is_file():
        raise BridgeError("The engine did not write the still for the plate.", 500, "plate_failed")
    return path


async def _plate(slot: str, slot_type: str, src: dict, folder: Path, address: str, exr: bool, limits: dict) -> tuple[Any, dict]:
    still = slot_type in STILL_SLOTS
    ext = "exr" if exr else "png"
    if src.get("file") or src.get("path"):
        p = Path(str(src.get("file") or src.get("path"))).expanduser()
        if p.is_dir():
            files = sorted(f for f in p.iterdir() if f.suffix.lower() in STILL_EXT)
        elif p.is_file():
            files = [p]
        else:
            raise BridgeError(f"There is no file at {p}.", 400, "bad_source")
        if not files:
            raise BridgeError(f"There are no frames in {p}.", 400, "bad_source")
        movie = files[0].suffix.lower() in MOVIE_EXT
        if slot_type == "movie" and not movie:
            raise _movie_refused(slot)
        if movie and (still or slot_type in ("frames", "keyframes")):
            raise BridgeError(f"The {slot} slot takes still frames, not a movie file.", 400, "bad_source")
        if still or slot_type == "keyframes":
            files = files[:1]
        _check_count(len(files), limits)
        kind = "movie" if movie else "still" if still or slot_type == "keyframes" else "sequence"
        made = await _io(upload, kind, files, address)
        value: Any = [{"frame": 0, "input": made.get("id")}] if slot_type == "keyframes" else made.get("id")
        return value, {"files": [str(f) for f in files]}
    info, row = await _layer_info(src)
    first, last = _frame_range(src, info, row)
    fps = float(info.get("frameRate") or 30)
    meta = {"comp": info.get("id"), "layer": row.get("id"), "index": row.get("index"), "start": row.get("start") or 0, "first": first, "last": last, "fps": fps, "rendered": True}
    if still:
        path = await _save_still(info, first, folder / f"plate_{first:05d}.{ext}")
        made = await _io(upload, "still", [path], address)
        return made.get("id"), meta
    if slot_type == "keyframes":
        keys = []
        for n in range(first, last + 1, KEYFRAME_STEP):
            path = await _save_still(info, n, folder / f"key_{n:05d}.{ext}")
            made = await _io(upload, "still", [path], address)
            keys.append({"frame": n - first, "input": made.get("id")})
        return keys, meta
    _check_count(last - first + 1, limits)
    direct = await _direct_footage(row, info, first, last)
    files: list[Path] = []
    if direct is not None and direct.suffix.lower() in MOVIE_EXT and slot_type != "frames":
        made = await _io(upload, "movie", [direct], address)
        return made.get("id"), {**meta, "rendered": False}
    if slot_type == "movie":
        raise _movie_refused(slot)
    if direct is not None and direct.suffix.lower() in STILL_EXT:
        files = _sequence_files(direct)
        if len(files) != last - first + 1:
            files = []
    if files:
        meta["rendered"] = False
    else:
        files = await _render_range(info, first, last, folder / "plate", exr)
    made = await _io(lambda: upload("sequence", files, address, fps, first))
    return made.get("id"), meta


async def _engine_project() -> dict:
    from ..engine import rpc

    return await rpc.dispatch("project.json", {}, "comfy")


def _random_seed() -> int:
    return random.randint(0, 2**53 - 1)


async def run(params: dict) -> dict:
    address = load_settings()["address"]
    wid = str(params.get("workflow") or "")
    if not wid:
        raise BridgeError("Pick a workflow to run.", 400, "bad_request")
    shake = await _io(_ensure_ready, address)
    limits = shake.get("limits") if isinstance(shake.get("limits"), dict) else {}
    entry = await _io(workflow, wid, address)
    entry = entry.get("workflow", entry) if isinstance(entry, dict) else {}
    types = {s.get("name"): s.get("type") for s in entry.get("slots") or []}
    slots = dict(params.get("slots") or {})
    sources = params.get("sources") or {}
    summary = await _engine("project.summary", {})
    exr = str((summary or {}).get("bitDepth", "")).startswith("32")
    tag = secrets.token_hex(6)
    work = config.data_dir() / "comfy" / "plates" / tag
    first_meta: dict | None = None
    picture_layers = {(s.get("comp"), s.get("layer")) for n, s in sources.items() if isinstance(s, dict) and s.get("layer") is not None and types.get(n) not in ("mask", None)}
    for name, src in sources.items():
        if not isinstance(src, dict):
            raise BridgeError(f"The source for {name} must name a layer or a file.", 400, "bad_source")
        kind = types.get(name)
        if kind is None:
            raise BridgeError(f"The workflow {wid} has no slot named {name}.", 400, "bad_slot")
        if kind not in MEDIA_SLOTS:
            raise BridgeError(f"The {name} slot takes a value, not a layer or a file.", 400, "bad_slot")
        if kind == "mask" and src.get("layer") is not None and (src.get("comp"), src.get("layer")) in picture_layers:
            raise BridgeError(f"The {name} slot needs a mask: select a mask layer (white where the change goes) as that slot's source.", 400, "bad_source")
        value, meta = await _plate(name, str(kind), src, work / name, address, exr, limits)
        slots[name] = value
        if first_meta is None and "layer" in meta:
            first_meta = meta
    jobs.follower(address)
    body = {"workflow": wid, "slots": slots, "client_id": jobs.client_id, "reuse": params.get("reuse", True) is not False}
    made = await _io(lambda: request("POST", "/jobs", address=address, body=body, timeout=30))
    job = made.get("job") or {}
    jid = job.get("id")
    if not isinstance(jid, str) or not JOB_ID.match(jid):
        jobs.settle()
        raise BridgeError("The FormBridge pack did not return a job id formvfx accepts.", 502, "bad_answer")
    jobs.records[jid] = {"job": job, "request": {"workflow": wid, "slots": {k: v for k, v in (params.get("slots") or {}).items()}, "sources": sources, "reuse": params.get("reuse", True), "land": params.get("land", True) is not False}, "source": first_meta, "landed": None, "error": None, "address": address, "entry": entry}
    task = asyncio.get_running_loop().create_task(_follow(jid))
    jobs.tasks.add(task)
    task.add_done_callback(jobs.tasks.discard)
    return {"job": job}


def _fail_job(rec: dict, code: str, message: str) -> None:
    rec["error"] = message
    rec["job"] = {**rec["job"], "state": "failed", "error": {"code": code, "message": message}}


async def _follow(jid: str) -> None:
    rec = jobs.records[jid]
    address = rec["address"]
    failures = 0
    try:
        while rec["job"].get("state") not in FINAL:
            await asyncio.sleep(POLL_SECONDS)
            try:
                rec["job"] = (await _io(lambda: request("GET", f"/jobs/{jid}", address=address))).get("job") or rec["job"]
                failures = 0
            except BridgeError as exc:
                if exc.status == 404:
                    _fail_job(rec, "not_found", "ComfyUI no longer knows this job (was it restarted?).")
                    return
                failures += 1
                if failures >= MAX_POLL_FAILURES:
                    _fail_job(rec, "unreachable", f"Lost touch with ComfyUI while the job ran: {exc}")
                    return
    finally:
        jobs.settle()
    if rec["job"].get("state") == "done" and rec["request"].get("land"):
        try:
            rec["landed"] = await land(jid)
        except Exception as exc:
            rec["error"] = f"The result could not be brought into the project: {exc}"


async def land(jid: str) -> dict:
    rec = jobs.records[jid]
    job, address = rec["job"], rec["address"]
    folder = await _project_root(jid)
    pictures: list[tuple[str, Path, dict]] = []
    mattes: list[tuple[str, Path, dict]] = []
    texts: list[str] = []
    for out in job.get("outputs") or []:
        kind = out.get("kind")
        files = out.get("files") or []
        if not files:
            continue
        sub = folder / safe_name(out.get("name") or kind)
        paths = []
        for f in files:
            name = safe_name(f.get("name") or f.get("file_id"))
            paths.append(await _io(download, f.get("file_id"), sub / name, address))
        if kind == "text":
            texts.extend(p.read_text(encoding="utf-8", errors="replace") for p in paths)
            continue
        target = (pictures if kind in PICTURE_KINDS else mattes if kind in MATTE_KINDS else None)
        if target is not None:
            target.append((str(out.get("name") or kind), sorted(paths)[0], out))
    if not pictures and not mattes:
        return {"items": [], "layers": [], "folder": str(folder), "text": texts}
    src = rec.get("source") or {}
    fps = float(src.get("fps") or (pictures or mattes)[0][2].get("fps") or 30)
    time_at = float(src.get("first") or 0) / fps if src.get("rendered") else float(src.get("start") or 0)
    index = src.get("index")
    comp = src.get("comp")
    steps: list[dict] = []
    for label, path, out in mattes + pictures:
        steps.append({"command": "file.import", "params": {"paths": [str(path)], "sequence": (out.get("frames") or 1) > 1, "sequenceFrameRate": out.get("fps") or fps}})
    n = len(steps)
    layer_step: dict[str, int] = {}
    for i, (label, _, _) in enumerate(mattes + pictures):
        add = {"item": f"${i + 1}.items.0", "time": time_at}
        if comp is not None:
            add["comp"] = comp
        if index:
            add["index"] = index
        steps.append({"command": "layer.addItem", "params": add})
        layer_step[label] = n + i + 1
    if mattes and pictures:
        matte_ref = f"${layer_step[mattes[0][0]]}.layer"
        for label, _, _ in pictures:
            sm = {"layer": f"${layer_step[label]}.layer", "matte": matte_ref, "kind": "luma"}
            if comp is not None:
                sm["comp"] = comp
            steps.append({"command": "layer.setTrackMatte", "params": sm})
    made = await _engine("engine.batch", {"steps": steps, "label": f"ComfyUI: {rec['entry'].get('title') or rec['request']['workflow']}"})
    results = made.get("results") if isinstance(made, dict) else []
    items = [((results[i] or {}).get("items") or [None])[0] for i in range(n)]
    layers = [(results[n + i] or {}).get("layer") for i in range(len(mattes) + len(pictures))]
    return {"items": items, "layers": layers, "folder": str(folder), "text": texts}


async def retry(jid: str) -> dict:
    rec = jobs.records.get(jid)
    if rec is None:
        raise BridgeError(f"No ComfyUI job {jid} in this formvfx session.", 404, "not_found")
    req = dict(rec["request"])
    slots = dict(req.get("slots") or {})
    seeds = [s.get("name") for s in rec["entry"].get("slots") or [] if s.get("type") == "seed"]
    for name in seeds:
        slots[name] = _random_seed()
    req["slots"] = slots
    req["reuse"] = False
    return await run(req)


async def cancel(jid: str) -> dict:
    if not JOB_ID.match(jid or ""):
        raise BridgeError(f"{jid} is not a ComfyUI job id.", 400, "bad_request")
    rec = jobs.records.get(jid)
    address = rec["address"] if rec else load_settings()["address"]
    job = (await _io(lambda: request("POST", f"/jobs/{jid}/cancel", address=address, body={}))).get("job") or {}
    if rec is not None and job:
        rec["job"] = job
    return {"job": job}
