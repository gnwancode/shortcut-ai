"""
shortcutAI — AI Router
API endpoints for AI actions, history, and export.
"""

import asyncio
import json
import logging
import time
from typing import Optional

from fastapi import APIRouter, HTTPException, Query
from fastapi.responses import StreamingResponse, PlainTextResponse
from pydantic import BaseModel, Field

from services.actions import execute_action, execute_action_stream, get_provider
from services.context_detector import detect_content_type
from services.history import (
    get_history,
    search_history,
    delete_interaction,
    clear_all_history,
    get_interactions_by_ids,
    get_interaction_by_id,
    save_interaction,
)
from config import config_manager

logger = logging.getLogger(__name__)
router = APIRouter(prefix="/api/ai", tags=["AI"])

# Simple in-memory TTL cache for provider health (avoids hitting quotas every call)
_providers_cache: dict = {"data": None, "ts": 0.0}
_PROVIDERS_TTL = 60.0


# --- Request/Response Models ---

class ActionRequest(BaseModel):
    action_id: str = Field(max_length=64)
    content: str = Field(default="", max_length=20000)
    image_base64: Optional[str] = Field(default=None, max_length=7_000_000)
    image_mime_type: Optional[str] = Field(default=None, max_length=64)
    target_lang: Optional[str] = Field(default=None, max_length=16)
    user_prompt: Optional[str] = Field(default=None, max_length=20000)
    provider: Optional[str] = Field(default=None, max_length=32)
    model: Optional[str] = Field(default=None, max_length=128)
    stream: bool = True


class ActionResponse(BaseModel):
    text: str
    action_id: str
    provider: str
    model: str


class DetectRequest(BaseModel):
    content: str = Field(default="", max_length=20000)
    has_image: bool = False


class DetectResponse(BaseModel):
    content_type: str
    available_actions: list[dict]


class ProviderStatus(BaseModel):
    name: str
    enabled: bool
    healthy: bool
    models: list[str]
    supports_vision: bool = False


class ExportRequest(BaseModel):
    ids: list[int] = Field(max_length=200)


# --- Endpoints ---

@router.post("/detect")
async def detect_content(req: DetectRequest) -> DetectResponse:
    """Detect content type and return available actions."""
    content_type = detect_content_type(req.content, req.has_image)
    
    actions = []
    for prompt in config_manager.custom_prompts:
        if content_type in prompt.content_types:
            # has_target_lang lets popup generically show language selector
            has_target_lang = "{target_lang}" in (prompt.prompt_template or "")
            actions.append({
                "id": prompt.id,
                "name": prompt.name,
                "icon": prompt.icon,
                "description": prompt.description,
                "has_target_lang": has_target_lang,
            })
    
    return DetectResponse(
        content_type=content_type,
        available_actions=actions,
    )


@router.post("/action")
async def run_action(req: ActionRequest):
    """Execute an AI action. Returns streaming SSE or JSON."""
    try:
        if req.stream:
            collected: list[str] = []
            collected_chars = 0
            # Hard cap so a compromised/huge stream can't OOM the worker
            # or blow up the SQLite history row.
            MAX_COLLECTED_CHARS = 200_000

            async def event_generator():
                nonlocal collected_chars
                try:
                    async for chunk in execute_action_stream(
                        action_id=req.action_id,
                        content=req.content,
                        image_base64=req.image_base64,
                        image_mime_type=req.image_mime_type,
                        target_lang=req.target_lang,
                        user_prompt=req.user_prompt,
                        provider_name=req.provider,
                        model=req.model,
                    ):
                        collected.append(chunk)
                        collected_chars += len(chunk)
                        if collected_chars > MAX_COLLECTED_CHARS:
                            yield f"data: {json.dumps({'error': 'Response truncated: exceeded 200k char limit'})}\n\n"
                            break
                        yield f"data: {json.dumps({'chunk': chunk})}\n\n"

                    # Persist to history once the stream completes (truncated).
                    try:
                        provider = get_provider(req.provider)
                        preview = (req.content or req.user_prompt or ("(Gambar)" if req.image_base64 else ""))[:200]
                        full_response = "".join(collected)[:200_000]
                        save_interaction(
                            action_id=req.action_id,
                            content_preview=preview,
                            response=full_response,
                            provider=req.provider or config_manager.settings.active_provider,
                            model=req.model or getattr(provider, 'default_model', 'default'),
                        )
                    except Exception as hist_exc:
                        logger.warning(f"Failed to save history: {hist_exc}")

                    yield f"data: {json.dumps({'done': True})}\n\n"
                except Exception as e:
                    logger.error(f"Streaming error: {e}")
                    msg = str(e)
                    if "API key not configured" in msg or "disabled" in msg.lower():
                        hint = "\n\n💡 Buka Settings (klik kanan icon tray → Settings) untuk konfigurasi provider."
                        msg += hint
                    elif "503" in msg or "429" in msg or "unavailable" in msg.lower() or "overloaded" in msg.lower():
                        hint = "\n\n💡 Provider sedang sibuk. Coba lagi sebentar, atau ganti ke provider lain di Settings."
                        msg += hint
                    yield f"data: {json.dumps({'error': msg})}\n\n"
            
            return StreamingResponse(
                event_generator(),
                media_type="text/event-stream",
                headers={
                    "Cache-Control": "no-cache",
                    "Connection": "keep-alive",
                    "X-Accel-Buffering": "no",
                },
            )
        else:
            text = await execute_action(
                action_id=req.action_id,
                content=req.content,
                image_base64=req.image_base64,
                image_mime_type=req.image_mime_type,
                target_lang=req.target_lang,
                user_prompt=req.user_prompt,
                provider_name=req.provider,
                model=req.model,
            )
            settings = config_manager.settings
            return ActionResponse(
                text=text,
                action_id=req.action_id,
                provider=req.provider or settings.active_provider,
                model=req.model or "default",
            )
    except ValueError as e:
        raise HTTPException(status_code=400, detail=str(e))
    except Exception as e:
        logger.error(f"Action error: {e}")
        raise HTTPException(status_code=500, detail=str(e))


@router.get("/providers")
async def list_providers() -> list[ProviderStatus]:
    """List all providers and their status (cached 60s, parallel checks)."""
    # Serve from cache if fresh
    now = time.monotonic()
    if _providers_cache["data"] is not None and (now - _providers_cache["ts"]) < _PROVIDERS_TTL:
        return _providers_cache["data"]

    settings = config_manager.settings
    provider_configs = [
        ("ollama", settings.ollama.enabled),
        ("openai", settings.openai.enabled),
        ("gemini", settings.gemini.enabled),
        ("anthropic", settings.anthropic.enabled),
        ("openrouter", settings.openrouter.enabled),
    ]

    async def check_one(name: str, enabled: bool):
        healthy = False
        models: list[str] = []
        if enabled:
            try:
                provider = get_provider(name)
                # timeout each provider so one slow provider doesn't block all
                healthy = await asyncio.wait_for(provider.health_check(), timeout=4.0)
                if healthy:
                    models = await asyncio.wait_for(provider.list_models(), timeout=6.0)
            except Exception:
                healthy = False
                models = []
        # vision flag (capability, not health) — fail closed: unknown => False
        try:
            p_inst = get_provider(name) if enabled else None
            supports_vision = bool(getattr(p_inst, "supports_vision", False)) if p_inst else False
        except Exception:
            supports_vision = False
        return ProviderStatus(
            name=name,
            enabled=enabled if name != "ollama" else settings.ollama.enabled,
            healthy=healthy,
            models=models[:20],
            supports_vision=supports_vision,
        )

    results = await asyncio.gather(*(check_one(n, e) for n, e in provider_configs))
    _providers_cache["data"] = list(results)
    _providers_cache["ts"] = now
    return _providers_cache["data"]


def clear_providers_cache():
    """Invalidate the providers cache (call after settings change)."""
    _providers_cache["data"] = None
    _providers_cache["ts"] = 0.0


# --- History Endpoints ---

@router.get("/history")
async def list_history(limit: int = Query(default=50, le=200), offset: int = 0):
    """Get recent AI interaction history."""
    items = get_history(limit=limit, offset=offset)
    return {"items": items, "limit": limit, "offset": offset}


@router.delete("/history")
async def clear_all_history_endpoint():
    """Clear all interaction history."""
    count = clear_all_history()
    return {"cleared": True, "count": count}


@router.get("/history/search")
async def search_history_endpoint(q: str = Query(..., min_length=1), limit: int = Query(default=50, le=200)):
    """Search interaction history by content or response."""
    items = search_history(query=q, limit=limit)
    return {"items": items, "query": q, "limit": limit}


@router.get("/history/{interaction_id}")
async def get_single_history(interaction_id: int):
    """Get a single history item with its full response."""
    item = get_interaction_by_id(interaction_id)
    if not item:
        raise HTTPException(status_code=404, detail="History item not found")
    return item


@router.delete("/history/{interaction_id}")
async def delete_history_item(interaction_id: int):
    """Delete a single history item by ID."""
    deleted = delete_interaction(interaction_id)
    if not deleted:
        raise HTTPException(status_code=404, detail="History item not found")
    return {"deleted": True, "id": interaction_id}


# --- Export Endpoint ---

@router.post("/export")
async def export_history(req: ExportRequest):
    """Export selected history items as markdown file download."""
    if not req.ids:
        raise HTTPException(status_code=400, detail="No IDs provided")
    
    items = get_interactions_by_ids(req.ids)
    if not items:
        raise HTTPException(status_code=404, detail="No matching history items found")
    
    lines = ["# shortcutAI — Exported History\n"]
    for item in items:
        lines.append(f"## {item['action_id']} — {item.get('provider', 'unknown')}/{item.get('model', 'unknown')}")
        lines.append(f"*{item.get('created_at', '')}*\n")
        if item.get('content_preview'):
            lines.append(f"**Input:** {item['content_preview']}\n")
        if item.get('response'):
            lines.append(f"**Response:**\n\n{item['response']}\n")
        lines.append("---\n")
    
    markdown = "\n".join(lines)
    return PlainTextResponse(
        content=markdown,
        media_type="text/markdown",
        headers={"Content-Disposition": "attachment; filename=rightclick-ai-export.md"},
    )
