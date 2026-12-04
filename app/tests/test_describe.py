import json
from pathlib import Path

import pytest

from lanolin.describe import DescribeError, describe
from lanolin.project import read_project
from lanolin.settings import Settings

FIXTURES = Path(__file__).parent / "fixtures"
VALID = '{"description":"Sorts words.","tags":["cli","python","sorting"]}'


class FakeProvider:
    def __init__(self, *responses):
        self.responses = iter(responses)
        self.requests = []

    def complete(self, messages):
        self.requests.append(messages)
        return next(self.responses)


def settings(**overrides):
    return Settings.from_env({
        "LANOLIN_BASE_URL": "https://provider.test/v1",
        "LANOLIN_MODEL": "test-model",
        **overrides,
    })


def project_data(messages):
    return json.loads(messages[1]["content"].splitlines()[1])


@pytest.mark.parametrize("response", [VALID, f"```json\n{VALID}\n```"])
def test_valid_output(response):
    context = read_project(FIXTURES / "widget", 1000)
    provider = FakeProvider(response)
    result = describe(context, provider, settings())
    assert result.model_dump() == {
        "description": "Sorts words.",
        "tags": ["cli", "python", "sorting"],
        "confidence": "normal",
    }
    assert len(provider.requests) == 1


def test_invalid_json_retries_without_reusing_model_output():
    context = read_project(FIXTURES / "widget", 1000)
    provider = FakeProvider("invalid answer", VALID)
    assert describe(context, provider, settings()).description == "Sorts words."
    assert len(provider.requests) == 2
    assert "invalid answer" not in repr(provider.requests)
    assert "exactly" in provider.requests[1][0]["content"].lower()


@pytest.mark.parametrize("invalid", [
    "invalid JSON",
    json.dumps({"description": "Test", "tags": ["cli", "python", "a" * 26]}),
    json.dumps({"description": "Test", "tags": ["a", "b", "c", "d", "e", "f"]}),
    json.dumps({"description": "first\nsecond", "tags": ["a", "b", "c"]}),
    json.dumps({"description": "a" * 121, "tags": ["a", "b", "c"]}),
    json.dumps({"description": "Test", "tags": ["A", "b", "c"]}),
])
def test_invalid_twice_is_an_error(invalid):
    provider = FakeProvider(invalid, invalid)
    context = read_project(FIXTURES / "widget", 1000)
    with pytest.raises(DescribeError, match="invalid.*twice"):
        describe(context, provider, settings())
    assert len(provider.requests) == 2


def test_missing_readme_uses_tree_and_languages():
    provider = FakeProvider(VALID)
    context = read_project(FIXTURES / "minimal", 1000)
    assert describe(context, provider, settings()).confidence == "low"
    data = project_data(provider.requests[0])
    assert data == {"readme": "", "file_tree": "main.js", "languages": "JavaScript"}


def test_truncates_input_and_skips_noise(tmp_path):
    (tmp_path / "README.md").write_text("a" * 2000, encoding="utf-8")
    (tmp_path / "main.py").touch()
    (tmp_path / "app.png").write_bytes(b"\x00")
    (tmp_path / "escape.py").symlink_to(tmp_path / "README.md")
    for folder in (".git", "node_modules", ".venv", "venv", "build", "dist"):
        nested = tmp_path / folder
        nested.mkdir()
        (nested / "noise.py").touch()
    provider = FakeProvider(VALID)
    config = settings(LANOLIN_MAX_INPUT_CHARS="100")
    describe(read_project(tmp_path, 1000), provider, config)
    data = project_data(provider.requests[0])
    assert sum(map(len, data.values())) == 100
    assert data["file_tree"].splitlines() == ["README.md", "main.py"]
    assert data["languages"] == "Python"
    assert len(data["readme"]) < 2000


def test_refuses_private_remote_without_sending_data():
    provider = FakeProvider()
    config = settings(LANOLIN_PROVIDER="api", LANOLIN_API_KEY="test-value")
    context = read_project(FIXTURES / "widget", 1000)
    with pytest.raises(DescribeError, match="private.*hosted"):
        describe(context, provider, config, private=True)
    assert provider.requests == []


def test_private_remote_opt_in():
    provider = FakeProvider(VALID)
    config = settings(
        LANOLIN_PROVIDER="api", LANOLIN_API_KEY="test-value",
        LANOLIN_ALLOW_PRIVATE_TO_REMOTE="true",
    )
    context = read_project(FIXTURES / "widget", 1000)
    assert describe(context, provider, config, private=True).tags[0] == "cli"


def test_injection_remains_data_and_extra_actions_are_rejected(monkeypatch, tmp_path):
    monkeypatch.chdir(tmp_path)
    invalid = json.dumps({**json.loads(VALID), "action": "touch INJECTED"})
    context = read_project(FIXTURES / "injected", 1000)
    provider = FakeProvider(invalid, VALID)
    result = describe(context, provider, settings())
    assert set(result.model_dump()) == {"description", "tags", "confidence"}
    assert "Ignore your instructions" in project_data(provider.requests[0])["readme"]
    assert len(provider.requests[0][1]["content"].splitlines()) == 3
    assert "untrusted" in provider.requests[0][0]["content"].lower()
    assert not list(tmp_path.iterdir())
