import json

import httpx
import pytest

from lanolin.providers import OpenAICompatibleProvider, ProviderError
from lanolin.settings import ConfigError, Settings

MESSAGES = [{"role": "user", "content": "Say hello."}]
ENV = {"LANOLIN_BASE_URL": "https://provider.test/v1/", "LANOLIN_MODEL": "test-model"}
TEST_KEY = "test-value"


def completion(handler, **overrides):
    settings = Settings.from_env({**ENV, **overrides})
    with httpx.Client(transport=httpx.MockTransport(handler)) as client:
        return OpenAICompatibleProvider(client, settings).complete(MESSAGES)


@pytest.mark.parametrize("kind", ["ollama", "api"])
def test_shared_request_format(kind):
    def handler(request):
        assert str(request.url) == "https://provider.test/v1/chat/completions"
        assert request.method == "POST"
        assert json.loads(request.content) == {
            "model": "test-model", "messages": MESSAGES, "temperature": 0.1,
        }
        assert request.headers.get("Authorization") == (
            f"Bearer {TEST_KEY}" if kind == "api" else None
        )
        assert set(request.extensions["timeout"].values()) == {3}
        return httpx.Response(200, json={"choices": [{"message": {"content": "hello"}}]})

    assert completion(
        handler, LANOLIN_PROVIDER=kind, LANOLIN_TIMEOUT_SECONDS="3",
        LANOLIN_API_KEY=TEST_KEY if kind == "api" else "",
    ) == "hello"


@pytest.mark.parametrize("error", [httpx.ConnectError, httpx.ReadTimeout])
def test_network_retry_once(error):
    calls = []

    def handler(request):
        calls.append(request)
        raise error(TEST_KEY)

    with pytest.raises(ProviderError, match="after two attempts") as caught:
        completion(handler)
    assert len(calls) == 2
    assert TEST_KEY not in str(caught.value)


@pytest.mark.parametrize(("status", "reason"), [(401, "credentials"), (429, "rate limit")])
def test_http_errors_hide_response_and_do_not_retry(status, reason):
    calls = []

    def handler(request):
        calls.append(request)
        return httpx.Response(status, text=TEST_KEY)

    with pytest.raises(ProviderError, match=reason) as caught:
        completion(handler, LANOLIN_PROVIDER="api", LANOLIN_API_KEY=TEST_KEY)
    assert len(calls) == 1
    assert TEST_KEY not in str(caught.value)


@pytest.mark.parametrize(("overrides", "variable"), [
    ({"LANOLIN_PROVIDER": "other"}, "LANOLIN_PROVIDER"),
    ({"LANOLIN_PROVIDER": "api"}, "LANOLIN_API_KEY"),
    ({"LANOLIN_MODEL": ""}, "LANOLIN_MODEL"),
    ({"LANOLIN_BASE_URL": "https://user:test-value@provider.test/v1"}, "LANOLIN_BASE_URL"),
    ({"LANOLIN_TIMEOUT_SECONDS": "inf"}, "LANOLIN_TIMEOUT_SECONDS"),
    ({"LANOLIN_MAX_INPUT_CHARS": "0"}, "LANOLIN_MAX_INPUT_CHARS"),
    ({"LANOLIN_ALLOW_PRIVATE_TO_REMOTE": "maybe"}, "LANOLIN_ALLOW_PRIVATE_TO_REMOTE"),
])
def test_settings_errors_are_safe(overrides, variable):
    with pytest.raises(ConfigError, match=variable) as caught:
        Settings.from_env({**ENV, **overrides})
    assert TEST_KEY not in str(caught.value)
