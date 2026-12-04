from collections.abc import Sequence
from typing import Literal, Protocol, TypedDict

import httpx

from .settings import Settings


class Message(TypedDict):
    role: Literal["system", "user"]
    content: str


class Provider(Protocol):
    def complete(self, messages: Sequence[Message]) -> str: ...


class ProviderError(RuntimeError):
    """The provider could not produce a chat completion."""


class OpenAICompatibleProvider:
    def __init__(self, client: httpx.Client, settings: Settings):
        self.client = client
        self.settings = settings

    def complete(self, messages: Sequence[Message]) -> str:
        key = self.settings.api_key
        headers = {"Authorization": f"Bearer {key}"} if key else {}
        payload = {"model": self.settings.model, "messages": list(messages), "temperature": 0.1}

        for attempt in range(2):
            try:
                response = self.client.post(
                    f"{self.settings.base_url}/chat/completions",
                    headers=headers,
                    json=payload,
                    timeout=self.settings.timeout_seconds,
                    follow_redirects=False,
                )
                break
            except httpx.TransportError as error:
                if attempt:
                    reason = "timed out" if isinstance(error, httpx.TimeoutException) else "connection failed"
                    raise ProviderError(f"Provider request {reason} after two attempts.") from None
            except httpx.RequestError:
                raise ProviderError("Provider response could not be read.") from None

        if response.status_code == 401:
            raise ProviderError("Provider rejected the credentials (HTTP 401). Check the API key.")
        if response.status_code == 429:
            raise ProviderError("Provider rate limit reached (HTTP 429). Try again later.")
        if not response.is_success:
            raise ProviderError(f"Provider request failed (HTTP {response.status_code}).")

        try:
            content = response.json()["choices"][0]["message"]["content"]
        except (ValueError, KeyError, IndexError, TypeError):
            raise ProviderError("Provider returned an invalid chat completion response.") from None
        if not isinstance(content, str):
            raise ProviderError("Provider did not return a text completion.")
        return content
