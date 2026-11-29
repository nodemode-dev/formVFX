from __future__ import annotations

import asyncio

from fastapi import APIRouter, Body, HTTPException

from ..services import formbridge as fb

router = APIRouter(prefix="/api/comfy", tags=["comfy"])


def _fail(exc: fb.BridgeError) -> HTTPException:
    status = exc.status if 400 <= exc.status < 600 else 502
    return HTTPException(status, str(exc))


async def _io(fn, *args):
    try:
        return await asyncio.get_running_loop().run_in_executor(fb.pool, fn, *args)
    except fb.BridgeError as exc:
        raise _fail(exc) from None


@router.get("/settings")
def get_settings() -> dict:
    return fb.load_settings()


@router.put("/settings")
def put_settings(values: dict = Body(...)) -> dict:
    try:
        return fb.save_settings(values if isinstance(values, dict) else {})
    except fb.BridgeError as exc:
        raise _fail(exc) from None
    except OSError as exc:
        raise HTTPException(500, f"Could not save the ComfyUI settings: {exc}") from None


@router.get("/handshake")
async def handshake() -> dict:
    return await _io(fb.handshake)


@router.get("/workflows")
async def workflows() -> dict:
    listed = await _io(fb.workflows)
    rows = listed.get("workflows") or []

    async def one(entry: dict) -> dict:
        try:
            ready = await asyncio.get_running_loop().run_in_executor(fb.pool, lambda: fb.readiness(entry.get("id"), None, fb.READINESS_TIMEOUT))
            return {**entry, "ready": bool(ready.get("ready")), "readiness": ready, "readinessText": fb.readiness_words(ready)}
        except fb.BridgeError as exc:
            return {**entry, "ready": False, "readinessText": str(exc)}

    return {"workflows": list(await asyncio.gather(*(one(r) for r in rows)))}


@router.get("/workflows/{wid}/readiness")
async def readiness(wid: str) -> dict:
    ready = await _io(fb.readiness, wid)
    return {**ready, "text": fb.readiness_words(ready)}


@router.post("/run")
async def run(params: dict = Body(...)) -> dict:
    try:
        return await fb.run(params if isinstance(params, dict) else {})
    except fb.BridgeError as exc:
        raise _fail(exc) from None
    except ValueError as exc:
        raise HTTPException(400, str(exc)) from None


@router.get("/jobs/{jid}")
def job(jid: str) -> dict:
    try:
        return fb.jobs.view(jid)
    except fb.BridgeError as exc:
        raise _fail(exc) from None


@router.post("/jobs/{jid}/cancel")
async def cancel(jid: str) -> dict:
    try:
        return await fb.cancel(jid)
    except fb.BridgeError as exc:
        raise _fail(exc) from None


@router.post("/jobs/{jid}/retry")
async def retry(jid: str) -> dict:
    try:
        return await fb.retry(jid)
    except fb.BridgeError as exc:
        raise _fail(exc) from None
    except ValueError as exc:
        raise HTTPException(400, str(exc)) from None
