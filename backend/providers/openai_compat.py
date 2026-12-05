"""
shortcutAI — OpenAI-compatible base provider
Shared generate / streaming / message formatting for OpenAI & OpenRouter.
"""
from typing import AsyncGenerator, Optional
from openai import AsyncOpenAI

from .base import BaseProvider, AIMessage, AIResponse
from utils.retry import retry_with_backoff


class OpenAICompatProvider(BaseProvider):
    """Base for any OpenAI-compatible Chat Completions API."""

    name = "openai-compat"
    supports_vision = True
    supports_streaming = True

    def __init__(
        self,
        api_key: str,
        default_model: str,
        base_url: Optional[str] = None,
        extra_headers: Optional[dict] = None,
        provider_name: str = "openai-compat",
    ):
        self.api_key = api_key
        self.default_model = default_model
        self.name = provider_name
        kwargs: dict = {"api_key": api_key}
        if base_url:
            kwargs["base_url"] = base_url
        if extra_headers:
            kwargs["default_headers"] = extra_headers
        # timeout: 30s connect, 120s read (accommodates long generations)
        try:
            import httpx

            kwargs["timeout"] = httpx.Timeout(30.0, read=120.0)
        except Exception:
            pass
        self.client = AsyncOpenAI(**kwargs)

    async def generate(
        self,
        messages: list[AIMessage],
        model: Optional[str] = None,
        temperature: float = 0.7,
        max_tokens: int = 8192,
    ) -> AIResponse:
        model = model or self.default_model
        formatted = self._format_messages(messages)
        response = await retry_with_backoff(
            lambda: self.client.chat.completions.create(
                model=model,
                messages=formatted,  # type: ignore[arg-type]
                temperature=temperature,
                max_tokens=max_tokens,
            )
        )
        return AIResponse(
            text=response.choices[0].message.content or "",
            model=model,
            provider=self.name,
            usage={
                "prompt_tokens": response.usage.prompt_tokens if response.usage else 0,
                "completion_tokens": response.usage.completion_tokens if response.usage else 0,
            },
        )

    async def generate_stream(
        self,
        messages: list[AIMessage],
        model: Optional[str] = None,
        temperature: float = 0.7,
        max_tokens: int = 8192,
    ) -> AsyncGenerator[str, None]:
        model = model or self.default_model
        formatted = self._format_messages(messages)
        stream = await retry_with_backoff(
            lambda: self.client.chat.completions.create(
                model=model,
                messages=formatted,  # type: ignore[arg-type]
                temperature=temperature,
                max_tokens=max_tokens,
                stream=True,
            )
        )
        async for chunk in stream:
            if chunk.choices and chunk.choices[0].delta.content:
                yield chunk.choices[0].delta.content

    async def list_models(self) -> list[str]:
        try:
            models = await self.client.models.list()
            return sorted([m.id for m in models.data])[:50]
        except Exception:
            return [self.default_model]

    async def health_check(self) -> bool:
        try:
            await self.client.models.list()
            return True
        except Exception:
            return False

    def _format_messages(self, messages: list[AIMessage]) -> list[dict]:
        formatted = []
        for msg in messages:
            if msg.image_base64:
                content = [
                    {"type": "text", "text": msg.content},
                    {
                        "type": "image_url",
                        "image_url": {
                            "url": f"data:{msg.image_mime_type or 'image/png'};base64,{msg.image_base64}"
                        },
                    },
                ]
                formatted.append({"role": msg.role, "content": content})
            else:
                formatted.append({"role": msg.role, "content": msg.content})
        return formatted
