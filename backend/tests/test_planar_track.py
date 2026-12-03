import random
import struct
import zlib

import pytest

from conftest import LOCAL_HEADER

W, H, FPS, FRAMES = 160, 120, 10, 8
REFERENCE = 0.3
REGION = [[50, 40], [110, 40], [110, 80], [50, 80]]


def write_texture(path):
    rnd = random.Random(7)
    cells = [[rnd.randrange(256) for _ in range(W // 4 + 2)] for _ in range(H // 4 + 2)]
    rows = b"".join(b"\x00" + bytes(cells[y // 4][x // 4] for x in range(W) for _ in range(3)) for y in range(H))

    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data) & 0xFFFFFFFF)

    path.write_bytes(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", W, H, 8, 2, 0, 0, 0)) + chunk(b"IDAT", zlib.compress(rows)) + chunk(b"IEND", b""))


@pytest.fixture
def keyed():
    from app.core import window_key

    return {**LOCAL_HEADER, window_key.HEADER: window_key.KEY}


@pytest.fixture
def rpc(client, keyed):
    def call(method, **params):
        body = client.post("/api/rpc", json={"jsonrpc": "2.0", "id": 1, "method": method, "params": params}, headers=keyed).json()
        return body

    return call


@pytest.fixture
def shot(rpc, tmp_path):
    def run(command, **params):
        body = rpc("command.execute", command=command, params=params)
        assert "result" in body, body
        return body["result"]

    png = tmp_path / "plane.png"
    write_texture(png)
    duration = FRAMES / FPS
    plate = run("comp.new", name="Plane", width=W, height=H, frameRate=FPS, duration=duration)["comp"]
    item = run("file.import", paths=[str(png)])["items"][0]
    image = run("layer.addItem", item=item, comp=plate)["layer"]
    for n in range(FRAMES):
        run("prop.addKey", layer=image, comp=plate, path="transform/position", time=n / FPS, value=[W / 2 + 1.5 * n, H / 2 + 0.8 * n])
    comp = run("comp.new", name="Shot", width=W, height=H, frameRate=FPS, duration=duration)["comp"]
    insert = run("layer.newSolid", name="Insert", color="#ff0000", comp=comp)["layer"]
    layer = run("layer.addItem", item=plate, comp=comp)["layer"]
    run("mask.new", layer=layer, comp=comp, vertices=REGION, closed=True)
    return {"comp": comp, "layer": layer, "insert": insert, "run": run}


def trackers(shot):
    status = shot["run"]("track.status", layer=shot["layer"], comp=shot["comp"])
    return status.get("trackers") or []


def test_the_rpc_tracks_forward_only_when_asked(rpc, shot):
    body = rpc("track.planar", layer=shot["layer"], comp=shot["comp"], reference=REFERENCE, track="forward")
    assert body["result"]["frames"] == FRAMES - round(REFERENCE * FPS), body
    assert body["result"]["held"] == []


def test_the_rpc_tracks_backward_only_when_asked(rpc, shot):
    body = rpc("track.planar", layer=shot["layer"], comp=shot["comp"], reference=REFERENCE, track="backward")
    assert body["result"]["frames"] == round(REFERENCE * FPS) + 1, body


def test_the_rpc_pins_from_the_existing_tracker_when_track_is_left_out(rpc, shot):
    first = rpc("track.planar", layer=shot["layer"], comp=shot["comp"], reference=REFERENCE, track="both")["result"]
    again = rpc("track.planar", layer=shot["layer"], comp=shot["comp"], reference=REFERENCE, target=shot["insert"])
    assert again["result"]["tracker"] == first["tracker"], again
    assert again["result"]["applied"] == FRAMES
    assert again["result"]["targetName"] == "Insert"
    assert len(trackers(shot)) == 1


def test_the_rpc_refuses_already_tracked_when_nothing_was_tracked(rpc, shot):
    body = rpc("track.planar", layer=shot["layer"], comp=shot["comp"], reference=REFERENCE, target=shot["insert"])
    assert "no Perspective tracker" in body["error"]["message"], body
