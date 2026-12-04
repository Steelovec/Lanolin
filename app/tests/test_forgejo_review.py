import json

import httpx
import pytest

from lanolin import cli, review


@pytest.fixture
def fake(monkeypatch, tmp_path):
    monkeypatch.chdir(tmp_path)
    for key, value in {
        "FORGEJO_URL": "https://forgejo.test",
        "FORGEJO_TOKEN": "fixture-value",
        "LANOLIN_PROVIDER": "api",
        "LANOLIN_API_KEY": "fixture-provider",
        "LANOLIN_BASE_URL": "https://provider.test/v1",
        "LANOLIN_MODEL": "test-model",
        "LANOLIN_ALLOW_PRIVATE_TO_REMOTE": "false",
    }.items():
        monkeypatch.setenv(key, value)
    monkeypatch.setattr(review, "sleep", lambda _: None)
    state = {
        "repo": {"id": 42, "full_name": "me/project", "description": "", "private": False,
                 "default_branch": "main", "empty": False},
        "topics": [], "requests": [], "has_readme": True, "error": None,
        "paginated_tree": False, "fail_put": False,
    }

    def handler(request):
        state["requests"].append(request)
        path = request.url.path.removeprefix("/api/v1")
        if request.url.host == "provider.test":
            assert request.headers["Authorization"] == "Bearer fixture-provider"
            prompt = json.loads(request.content)["messages"][1]["content"]
            assert "src.py" in prompt and "Python" in prompt
            return httpx.Response(200, json={"choices": [{"message": {
                "content": '{"description":"A tool.","tags":["python","tools","cli"]}',
            }}]})
        assert request.headers["Authorization"] == "token fixture-value"
        if state["error"]:
            return httpx.Response(state["error"], text="fixture-value")
        if path == "/user/repos":
            return httpx.Response(200, json=[state["repo"]] if request.url.params["page"] == "1" else [])
        if path == "/repos/me/project":
            if request.method == "PATCH":
                assert json.loads(request.content) == {"description": "A tool."}
                state["repo"]["description"] = "A tool."
            return httpx.Response(200, json=state["repo"])
        if path == "/repos/me/project/topics":
            if request.method == "PUT":
                assert json.loads(request.content) == {"topics": ["python", "tools", "cli"]}
                if state["fail_put"]:
                    return httpx.Response(403, text="fixture-value")
                state["topics"] = ["python", "tools", "cli"]
                return httpx.Response(204)
            topics = state["topics"] if request.url.params["page"] == "1" else []
            return httpx.Response(200, json={"topics": topics})
        if path.endswith("/branches/main"):
            return httpx.Response(200, json={"commit": {"id": "a" * 40}})
        if path.endswith("/git/trees/" + "a" * 40):
            entries = [{"path": "src.py", "type": "blob", "mode": "100644"}]
            if state["has_readme"]:
                entries.append({"path": "README.md", "type": "blob", "mode": "100644"})
            if state["paginated_tree"]:
                if request.url.params["page"] == "1":
                    return httpx.Response(200, json={"tree": entries[:1], "truncated": True})
                entries = entries[1:]
            return httpx.Response(200, json={"tree": entries, "truncated": False})
        if path.endswith("/raw/README.md"):
            assert request.url.params["ref"] == "a" * 40
            return httpx.Response(200, content=b"# A tool")
        if path.endswith("/languages"):
            return httpx.Response(200, json={"Python": 123})
        raise AssertionError(f"Unexpected request {request.method} {path}")

    client = httpx.Client
    monkeypatch.setattr(cli.httpx, "Client", lambda **kw: client(
        transport=httpx.MockTransport(handler), **kw,
    ))
    return state


def writes(fake):
    return [request.method for request in fake["requests"]
            if request.url.host == "forgejo.test" and request.method != "GET"]


def test_propose_only_reads_forgejo(fake, tmp_path):
    assert cli.main(["propose"]) == 0
    assert writes(fake) == []
    path = tmp_path / "proposals.json"
    payload = json.loads(path.read_text())
    assert payload["proposals"][0]["new"]["description"] == "A tool."
    assert "fixture-value" not in path.read_text()
    assert path.stat().st_mode & 0o777 == 0o600


def test_apply_confirms_then_writes(fake, monkeypatch, capsys):
    assert cli.main(["propose", "--repo", "me/project"]) == 0
    monkeypatch.setattr("builtins.input", lambda _: "n")
    assert cli.main(["apply"]) == 0
    assert writes(fake) == []

    def approve(_):
        assert 'Description: "" -> "A tool."' in capsys.readouterr().out
        assert writes(fake) == []
        return "y"

    monkeypatch.setattr("builtins.input", approve)
    monkeypatch.delenv("LANOLIN_MODEL")
    assert cli.main(["apply"]) == 0
    assert writes(fake) == ["PATCH", "PUT"]


def test_low_confidence_needs_individual_confirmation(fake, monkeypatch):
    fake["has_readme"] = False
    assert cli.main(["propose"]) == 0
    assert cli.main(["apply", "--yes"]) == 0
    assert writes(fake) == []
    monkeypatch.setattr("builtins.input", lambda _: "y")
    assert cli.main(["apply"]) == 0
    assert writes(fake) == ["PATCH", "PUT"]


def test_skip_populated_and_dry_run(fake, tmp_path):
    fake["repo"]["description"] = "Existing"
    fake["topics"] = ["legacy"]
    assert cli.main(["propose", "--limit", "1"]) == 0
    path = tmp_path / "proposals.json"
    assert json.loads(path.read_text())["proposals"] == []
    assert not any(request.url.host == "provider.test" for request in fake["requests"])
    assert cli.main(["propose", "--overwrite", "--limit", "1", "--dry-run"]) == 0
    assert json.loads(path.read_text())["proposals"] == []
    assert cli.main(["propose", "--overwrite"]) == 0
    assert cli.main(["apply", "--yes"]) == 0
    assert cli.main(["apply", "--yes", "--overwrite", "--dry-run"]) == 0
    assert writes(fake) == []
    assert cli.main(["apply", "--yes", "--overwrite"]) == 0
    assert writes(fake) == ["PATCH", "PUT"]


def test_private_and_stale(fake, capsys):
    fake["repo"]["private"] = True
    assert cli.main(["propose"]) == 0
    assert not any(request.url.host == "provider.test" for request in fake["requests"])
    fake["repo"]["private"] = False
    assert cli.main(["propose"]) == 0
    fake["repo"]["description"] = "Edited since proposal"
    assert cli.main(["apply", "--yes", "--overwrite"]) == 0
    assert writes(fake) == []
    assert "changed since proposal" in capsys.readouterr().out


def test_finds_readme_on_second_tree_page_and_respects_repo_limit(fake, tmp_path):
    fake["paginated_tree"] = True
    assert cli.main(["propose", "--limit", "1"]) == 0
    listed = [request for request in fake["requests"] if request.url.path.endswith("/user/repos")]
    assert len(listed) == 1
    payload = json.loads((tmp_path / "proposals.json").read_text())
    assert payload["proposals"][0]["new"]["confidence"] == "normal"


def test_change_during_confirmation_blocks_write(fake, monkeypatch):
    assert cli.main(["propose"]) == 0

    def approve(_):
        fake["topics"] = ["added-during-review"]
        return "y"

    monkeypatch.setattr("builtins.input", approve)
    assert cli.main(["apply"]) == 0
    assert writes(fake) == []


def test_partial_write_can_resume_after_review(fake, capsys):
    assert cli.main(["propose"]) == 0
    fake["fail_put"] = True
    assert cli.main(["apply", "--yes"]) == 1
    assert "Description was updated but topics could not be confirmed" in capsys.readouterr().err
    fake["fail_put"] = False
    assert cli.main(["apply", "--yes"]) == 0
    assert writes(fake) == ["PATCH", "PUT", "PUT"]


@pytest.mark.parametrize(("status", "reason"), [(401, "credentials"), (403, "permission"), (404, "not found")])
def test_api_errors_are_safe(fake, capsys, status, reason):
    fake["error"] = status
    assert cli.main(["propose", "--repo", "me/project"]) == 1
    captured = capsys.readouterr()
    assert f"HTTP {status}" in captured.err
    assert reason in captured.err
    assert "fixture-value" not in captured.err
