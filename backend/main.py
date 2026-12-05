"""
shortcutAI — Backend Server
FastAPI application entry point.
"""

import logging
import sys
import os
import uuid
from pathlib import Path

# Add backend directory to path
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

from fastapi import FastAPI, Request
from fastapi.middleware.cors import CORSMiddleware
from starlette.responses import JSONResponse
import uvicorn

from routers import ai, settings
from services.rate_limiter import rate_limiter

# --- Logging ---
logging.basicConfig(
    level=logging.INFO,
    format="%(asctime)s [%(levelname)s] %(name)s: %(message)s",
    handlers=[logging.StreamHandler(sys.stdout)],
)
logger = logging.getLogger("rightclick-ai")

# --- App ---
app = FastAPI(
    title="shortcutAI",
    description="AI-powered right-click context menu assistant",
    version="0.2.0",
)

# --- Auth Token for Electron ↔ Backend ---
# Persisted to a file so Electron can read it and so the token stays stable
# across backend restarts (uvicorn reload / crash-restart no longer break auth).
_DATA_DIR = Path(os.environ.get(
    "RIGHTCLICK_AI_DATA",
    Path.home() / ".rightclick-ai"
))
_DATA_DIR.mkdir(parents=True, exist_ok=True)
AUTH_TOKEN_FILE = _DATA_DIR / "auth_token"


def _load_or_create_auth_token() -> str:
    """Reuse the persisted token, or generate + persist a new one."""
    try:
        if AUTH_TOKEN_FILE.exists():
            token = AUTH_TOKEN_FILE.read_text(encoding="utf-8").strip()
            if token:
                return token
    except OSError:
        pass

    token = str(uuid.uuid4())
    try:
        AUTH_TOKEN_FILE.write_text(token, encoding="utf-8")
        # Hide the file on Windows
        try:
            import ctypes
            ctypes.windll.kernel32.SetFileAttributesW(str(AUTH_TOKEN_FILE), 0x02)
        except Exception:
            pass
    except OSError:
        logger.warning("Could not persist auth token file")
    return token


AUTH_TOKEN = _load_or_create_auth_token()


@app.middleware("http")
async def security_middleware(request: Request, call_next):
    """Combined auth + rate limit middleware (avoids BaseHTTPMiddleware nesting issues)."""
    # Allow CORS preflight requests through without auth
    if request.method == "OPTIONS":
        return await call_next(request)

    # Auth: require X-Auth-Token on all /api/* routes
    if request.url.path.startswith("/api"):
        token = request.headers.get("X-Auth-Token")
        if token != AUTH_TOKEN:
            return JSONResponse(status_code=403, content={"detail": "Forbidden"})

    # Rate limit: per-endpoint buckets so a burst on one endpoint
    # (e.g. polling /providers) can't starve the others.
    _RATE_LIMITED_ROUTES = frozenset({
        ("POST", "/api/ai/action"),
        ("POST", "/api/ai/detect"),
        ("GET", "/api/ai/providers"),
        ("POST", "/api/ai/export"),
        ("PUT", "/api/settings"),
        ("GET", "/api/ai/history/search"),
    })
    if (request.method, request.url.path) in _RATE_LIMITED_ROUTES:
        client_ip = request.client.host if request.client else "127.0.0.1"
        bucket_key = f"{client_ip}:{request.method}:{request.url.path}"
        if not rate_limiter.allow(bucket_key):
            return JSONResponse(status_code=429, content={"detail": "Rate limit exceeded"})

    return await call_next(request)


# CORS — allow Electron renderer (null) and local development
app.add_middleware(
    CORSMiddleware,
    allow_origins=["*"],
    allow_credentials=False,
    allow_methods=["*"],
    allow_headers=["*"],
)

# --- Routers ---
app.include_router(ai.router)
app.include_router(settings.router)


@app.get("/")
async def root():
    return {
        "app": "shortcutAI",
        "version": "0.2.0",
        "status": "running",
    }


@app.get("/health")
async def health():
    return {"status": "ok"}


# --- Entry Point ---
if __name__ == "__main__":
    # reload is opt-in (dev only) to avoid a second process + double memory;
    # auth is stable across restart regardless because the token lives in a file.
    uvicorn.run(
        "main:app",
        host="127.0.0.1",
        port=8765,
        reload=os.environ.get("RIGHTCLICK_AI_DEV") == "1",
        log_level="info",
    )
