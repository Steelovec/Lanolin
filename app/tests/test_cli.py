import json
import logging
from pathlib import Path

import httpx
import pytest

from lanolin import cli

FIXTURE = Path(__file__).parent / "fixtures" / "widget"
TEST_KEY = "test-value"


@pytest.fixture
def requests(monkeypatch):
    variables = {
        "LANOLIN_PROVIDER": "api",
        "LANOLIN_BASE_URL": "https://provider.test/v1",
        "LANOLIN_MODEL": "test-model",
        "LANOLIN_API_KEY": TEST_KEY,
        "LANOLIN_TIMEOUT_SECONDS": "3",
        "LANOLIN_MAX_INPUT_CHARS": "1000",
        "LANOLIN_ALLOW_PRIVATE_TO_REMOTE": "false",
    }
    for name, value in variables.items():
        monkeypatch.setenv(name, value)
    sent = []

    def handler(request):
        body = json.loads(request.content)
        sent.append(body)
        if len(body["messages"]) == 1:
            answer = TEST_KEY
        else:
            answer = '{"description":"Sorts words.","tags":["cli","python","sorting"]}'
        return httpx.Response(200, json={"choices": [{"message": {"content": answer}}]})

    client = httpx.Client
    monkeypatch.setattr(cli.httpx, "Client", lambda **kwargs: client(
        transport=httpx.MockTransport(handler), **kwargs,
    ))
    return sent


def test_describe_prints_only_result(requests, capsys, caplog):
    caplog.set_level(logging.INFO)
    assert cli.main(["describe", str(FIXTURE)]) == 0
    assert json.loads(capsys.readouterr().out)["tags"] == ["cli", "python", "sorting"]
    assert len(requests) == 1
    assert "repo='widget'" in caplog.text
    assert "sorts a list of words" not in caplog.text.lower()
    assert TEST_KEY not in caplog.text


def test_private_flag_blocks_request(requests, capsys):
    assert cli.main(["describe", str(FIXTURE), "--private"]) == 1
    captured = capsys.readouterr()
    assert "private project" in captured.err
    assert captured.out == ""
    assert requests == []


def test_check_provider_does_not_print_provider_text(requests, capsys):
    assert cli.main(["check-provider"]) == 0
    captured = capsys.readouterr()
    assert TEST_KEY not in captured.out + captured.err
    result = json.loads(captured.out)
    assert result["status"] == "success"
    assert result["model"] == "test-model"
    assert result["response_seconds"] >= 0
