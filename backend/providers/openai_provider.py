"""
shortcutAI — OpenAI Provider
BYOK support for OpenAI API (GPT-4o, etc.)
"""

from .openai_compat import OpenAICompatProvider


class OpenAIProvider(OpenAICompatProvider):
    """Provider for OpenAI API (BYOK)."""

    def __init__(self, api_key: str, default_model: str = "gpt-4o-mini"):
        super().__init__(
            api_key=api_key,
            default_model=default_model,
            provider_name="openai",
        )

    async def list_models(self) -> list[str]:
        try:
            models = await self.client.models.list()
            return sorted(
                [m.id for m in models.data if "gpt" in m.id or "o1" in m.id or "o3" in m.id]
            )
        except Exception:
            return ["gpt-4o", "gpt-4o-mini", "o3-mini"]
