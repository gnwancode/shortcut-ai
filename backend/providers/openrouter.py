"""
shortcutAI — OpenRouter Provider
BYOK support for OpenRouter (access to hundreds of models with one API key).
Uses OpenAI-compatible API format.
"""

from .openai_compat import OpenAICompatProvider


class OpenRouterProvider(OpenAICompatProvider):
    """Provider for OpenRouter API (BYOK). OpenAI-compatible."""

    def __init__(
        self,
        api_key: str,
        base_url: str = "https://openrouter.ai/api/v1",
        default_model: str = "meta-llama/llama-3.3-70b-instruct",
    ):
        super().__init__(
            api_key=api_key,
            default_model=default_model,
            base_url=base_url,
            extra_headers={
                "HTTP-Referer": "https://rightclick-ai.app",
                "X-Title": "shortcutAI",
            },
            provider_name="openrouter",
        )
