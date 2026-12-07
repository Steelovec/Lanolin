import math
import os
from collections.abc import Mapping
from dataclasses import dataclass, field

import httpx


class ConfigError(ValueError):
    """The provider or input settings are invalid."""


@dataclass(frozen=True)
class Settings:
    provider: str
    base_url: str
    model: str
    api_key: str = field(repr=False)
    timeout_seconds: float
    max_input_chars: int
    allow_private_to_remote: bool

    @classmethod
    def from_env(cls, env: Mapping[str, str] | None = None) -> "Settings":
        env = os.environ if env is None else env
        provider = env.get("LANOLIN_PROVIDER", "ollama").strip().lower()
        if provider not in {"ollama", "api"}:
            raise ConfigError("LANOLIN_PROVIDER must be ollama or api.")

        raw_url = env.get("LANOLIN_BASE_URL", "").strip()
        authority = raw_url.partition("://")[2].partition("/")[0]
        try:
            url = httpx.URL(raw_url)
        except httpx.InvalidURL:
            raise ConfigError("LANOLIN_BASE_URL must be a valid HTTP(S) URL.") from None
        if (
            url.scheme not in {"http", "https"} or not url.host or url.userinfo
            or "@" in authority or "?" in raw_url or "#" in raw_url
            or any(char.isspace() for char in raw_url)
        ):
            raise ConfigError("LANOLIN_BASE_URL must be an HTTP(S) URL without credentials, query, or fragment.")
        if provider == "api" and url.scheme != "https":
            raise ConfigError("LANOLIN_BASE_URL must use HTTPS for the hosted API.")

        model = env.get("LANOLIN_MODEL", "").strip()
        if not model or not model.isprintable():
            raise ConfigError("LANOLIN_MODEL must name a model with printable characters.")
        api_key = env.get("LANOLIN_API_KEY", "")
        if provider == "api" and not api_key:
            raise ConfigError("LANOLIN_API_KEY is required for the hosted API.")
        if provider == "ollama" and api_key:
            raise ConfigError("LANOLIN_API_KEY must be empty for Ollama.")
        if any(not 33 <= ord(char) <= 126 for char in api_key):
            raise ConfigError("LANOLIN_API_KEY must contain only printable ASCII without spaces.")

        try:
            timeout = float(env.get("LANOLIN_TIMEOUT_SECONDS", "30"))
            if not math.isfinite(timeout) or timeout <= 0:
                raise ValueError
        except ValueError:
            raise ConfigError("LANOLIN_TIMEOUT_SECONDS must be a positive finite number.") from None
        try:
            max_chars = int(env.get("LANOLIN_MAX_INPUT_CHARS", "6000"))
            if max_chars <= 0:
                raise ValueError
        except ValueError:
            raise ConfigError("LANOLIN_MAX_INPUT_CHARS must be a positive integer.") from None

        allow_private = env.get("LANOLIN_ALLOW_PRIVATE_TO_REMOTE", "false").strip().lower()
        if allow_private not in {"true", "false"}:
            raise ConfigError("LANOLIN_ALLOW_PRIVATE_TO_REMOTE must be true or false.")
        return cls(
            provider=provider,
            base_url=str(url).rstrip("/"),
            model=model,
            api_key=api_key,
            timeout_seconds=timeout,
            max_input_chars=max_chars,
            allow_private_to_remote=allow_private == "true",
        )

    def redact(self, text: str) -> str:
        return text.replace(self.api_key, "[redacted]") if self.api_key else text


def validate_config(kind: str, env: dict[str, str]) -> dict:
    """Expose the real validators to the port recorder without process credentials."""
    if env is None:
        env = {}
    if kind == "host":
        from lanolin.forgejo import ForgejoSettings

        settings = ForgejoSettings.from_env(env)
        return {"url": settings.url}
    settings = Settings.from_env(env)
    return {
        "provider": settings.provider,
        "base_url": settings.base_url,
        "model": settings.redact(settings.model),
        "timeout_seconds": settings.timeout_seconds,
        "max_input_chars": settings.max_input_chars,
        "allow_private_to_remote": settings.allow_private_to_remote,
    }
