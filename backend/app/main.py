from __future__ import annotations

import atexit

from fastapi import Depends, FastAPI, HTTPException, Request
from fastapi.middleware.cors import CORSMiddleware
from fastapi.responses import FileResponse
from fastapi.staticfiles import StaticFiles
from pydantic import BaseModel, Field

from .api.bench import router as bench_router
from .api.ephemeris import router as ephemeris_router
from .api.geocode import router as geocode_router
from .api.gnss import router as gnss_router
from .api.jobs import router as jobs_router
from .api.motion import router as motion_router
from .api.quick import router as quick_router
from .api.routes import router as routes_router
from .api.storage import router as storage_router
from .api.time import router as time_router
from .api.tracks import router as tracks_router
from .api.trajectory import router as trajectory_router
from .config import settings
from .paths import store
from .services import cleanup, health, jobs, quick, sdr, ui_settings

app = FastAPI(title="GNSS-B210", version="0.1.0")
app.include_router(routes_router)
app.include_router(bench_router)
app.include_router(ephemeris_router)
app.include_router(geocode_router)
app.include_router(gnss_router)
app.include_router(jobs_router)
app.include_router(motion_router)
app.include_router(trajectory_router)
app.include_router(quick_router)
app.include_router(storage_router)
app.include_router(time_router)
app.include_router(tracks_router)

app.add_middleware(
    CORSMiddleware,
    allow_origins=["http://localhost:5173", "http://127.0.0.1:5173"],
    allow_credentials=True,
    allow_methods=["*"],
    allow_headers=["*"],
)


def require_token(request: Request) -> None:
    if not settings.token:
        return
    auth = request.headers.get("authorization", "")
    if auth != f"Bearer {settings.token}":
        raise HTTPException(status_code=401, detail="invalid token")


def _shutdown_processes() -> None:
    try:
        quick.stop()
    except Exception:
        pass
    try:
        jobs.stop_all_jobs()
    except Exception:
        pass


atexit.register(_shutdown_processes)


@app.on_event("startup")
def _startup() -> None:
    settings.ensure_dirs()
    cleanup.start_background()


@app.on_event("shutdown")
def _shutdown() -> None:
    _shutdown_processes()


@app.get("/api/v1/version")
def version() -> dict[str, str]:
    return {"name": "gnss-b210", "version": app.version}


@app.get("/api/v1/health")
def health_endpoint() -> dict:
    return health.health()


@app.get("/api/v1/devices", dependencies=[Depends(require_token)])
def devices() -> dict:
    h = health.health()
    active = sdr.active_driver()
    return {
        "devices": [
            {
                "id": h["device"]["serial_expected"],
                "type": "b210",
                "driver": active.id,
                "serial": h["device"]["serial_expected"],
                "uhd_args": f"serial={h['device']['serial_expected']}",
                "found": h["device"]["found"],
                "usb": h["usb"],
                "gpsdo": h["clock"]["gpsdo"],
                "fpga_ok": h["fpga"]["ok"],
                "capabilities": active.to_dict(),
            }
        ],
        "active_driver": active.id,
        "drivers": sdr.list_drivers(),
    }


class UiSettingsPatch(BaseModel):
    timezone_offset_min: int | None = Field(default=None, ge=-720, le=840)
    time_format: str | None = None
    auto_retime: bool | None = None
    auto_signal_profile: bool | None = None


@app.get("/api/v1/settings", dependencies=[Depends(require_token)])
def get_settings() -> dict:
    return {
        "root": str(settings.root),
        "layout": store().describe(),
        "host": settings.host,
        "port": settings.port,
        "device_serial": settings.device_serial,
        "fpga_expected_md5": settings.fpga_expected_md5,
        "allow_tx": settings.allow_tx,
        "web_dist": str(settings.web_dist),
        "ui": ui_settings.load(),
    }


@app.put("/api/v1/settings/ui", dependencies=[Depends(require_token)])
def put_ui_settings(req: UiSettingsPatch) -> dict:
    return ui_settings.save(req.model_dump(exclude_unset=True))


# Serve the built SPA when present. In dev, use `npm run dev` (Vite proxy).
if settings.web_dist.exists():
    assets = settings.web_dist / "assets"
    if assets.exists():
        app.mount("/assets", StaticFiles(directory=assets), name="assets")

    @app.get("/{full_path:path}")
    def spa(full_path: str) -> FileResponse:
        candidate = settings.web_dist / full_path
        if full_path and candidate.is_file():
            return FileResponse(candidate)
        return FileResponse(settings.web_dist / "index.html")

else:

    @app.get("/")
    def root() -> dict:
        return {
            "message": "web/dist not built",
            "hint": "cd web && npm install && npm run build",
            "api": "/api/v1/health",
        }
