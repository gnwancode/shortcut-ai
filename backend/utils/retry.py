"""
shortcutAI — Shared retry helper
Exponential backoff with jitter, used by all AI providers.
"""
import asyncio
import random
from typing import Callable, Awaitable, TypeVar

T = TypeVar("T")

RETRYABLE_CODES = {429, 500, 502, 503, 504}
RETRYABLE_SUBSTRINGS = ("unavailable", "overloaded", "rate", "timeout", "capacity", "connection", "refused", "reset", "temporarily")


def is_retryable_error(err: Exception) -> bool:
    """Heuristic: status code or message indicates a transient failure."""
    # httpx / OpenAI / Anthropic style: status_code / code / status
    for attr in ("status_code", "code", "status"):
        v = getattr(err, attr, None)
        try:
            if v is not None and int(v) in RETRYABLE_CODES:
                return True
        except Exception:
            pass
        # some SDKs expose `response.status_code`
        resp = getattr(err, "response", None)
        if resp is not None:
            sc = getattr(resp, "status_code", None)
            try:
                if sc is not None and int(sc) in RETRYABLE_CODES:
                    return True
            except Exception:
                pass
    # httpx specific exception types (ConnectError etc.) are retryable
    name = type(err).__name__
    if name in ("ConnectError", "RemoteProtocolError", "ReadTimeout", "ConnectTimeout", "PoolTimeout"):
        return True
    msg = str(err).lower()
    return any(s in msg for s in RETRYABLE_SUBSTRINGS)


async def retry_with_backoff(
    fn: Callable[[], Awaitable[T]],
    *,
    max_retries: int = 2,
    base_delay: float = 1.5,
    max_delay: float = 8.0,
) -> T:
    """Retry `fn` on transient errors with exponential backoff + jitter."""
    last: Exception | None = None
    for attempt in range(max_retries + 1):
        try:
            return await fn()
        except Exception as e:
            last = e
            if attempt < max_retries and is_retryable_error(e):
                delay = min(base_delay * (2 ** attempt) + random.uniform(0, 0.6), max_delay)
                await asyncio.sleep(delay)
                continue
            raise
    # should be unreachable
    if last is not None:
        raise last
    raise RuntimeError("retry_with_backoff: no attempt made")
