import os
import re
from collections.abc import Iterator, Mapping
from contextlib import contextmanager
from dataclasses import dataclass, field
from itertools import count
from pathlib import PurePosixPath
from urllib.parse import quote

import httpx
from pydantic import BaseModel, ConfigDict, TypeAdapter, ValidationError

from .project import LANGUAGES, MANIFESTS, SKIP_DIRS, TEXT_SUFFIXES, ProjectContext
from .settings import ConfigError


class ForgejoError(RuntimeError):
    """A Forgejo request or response failed."""


@dataclass(frozen=True)
class ForgejoSettings:
    url: str
    token: str = field(repr=False)

    @classmethod
    def from_env(cls, env: Mapping[str, str] | None = None) -> "ForgejoSettings":
        env = os.environ if env is None else env
        token = env.get("FORGEJO_TOKEN", "")
        if not token or any(not 33 <= ord(char) <= 126 for char in token):
            raise ConfigError("Set FORGEJO_TOKEN to a Forgejo access token in the environment.")
        raw_url = env.get("FORGEJO_URL", "").strip()
        try:
            url = httpx.URL(raw_url)
        except httpx.InvalidURL:
            raise ConfigError("FORGEJO_URL must be a valid HTTP(S) site URL.") from None
        authority = raw_url.partition("://")[2].partition("/")[0]
        if (
            url.scheme not in {"http", "https"} or not url.host or url.userinfo
            or "@" in authority or "?" in raw_url or "#" in raw_url
            or any(char.isspace() for char in raw_url) or token in str(url)
        ):
            raise ConfigError("FORGEJO_URL must be a site URL without credentials, query, or fragment.")
        return cls(str(url).rstrip("/"), token)

    def redact(self, text: str) -> str:
        return text.replace(self.token, "[redacted]")


class Repository(BaseModel):
    model_config = ConfigDict(strict=True)

    id: int
    full_name: str
    description: str
    private: bool
    default_branch: str
    empty: bool


class Topics(BaseModel):
    topics: list[str]


class BranchCommit(BaseModel):
    id: str


class Branch(BaseModel):
    commit: BranchCommit


class TreeEntry(BaseModel):
    path: str
    type: str
    mode: str


class TreePage(BaseModel):
    tree: list[TreeEntry] | None
    truncated: bool


REPOSITORIES = TypeAdapter(list[Repository] | None)
LANGUAGE_STATS = TypeAdapter(dict[str, int] | None)
README_NAMES = {"readme", "readme.md", "readme.markdown", "readme.rst", "readme.txt"}
API_ERRORS = {
    401: "Forgejo rejected the credentials. Check FORGEJO_TOKEN.",
    403: "Forgejo denied permission. Check the token scope and repository permissions.",
    404: "Forgejo resource not found or hidden from this token.",
}


def repo_path(name: str) -> str:
    parts = name.split("/")
    if len(parts) != 2 or any(
        part in {".", ".."} or not re.fullmatch(r"[\w.-]+", part) for part in parts
    ):
        raise ValueError("Expected a Forgejo repository in owner/name form.")
    return "/repos/" + "/".join(quote(part, safe="") for part in parts)


def decode_repo_page(payload: str) -> list[dict]:
    """Characterize the list response without an HTTP request."""
    try:
        repositories = REPOSITORIES.validate_json(payload, strict=True)
    except ValidationError:
        raise ForgejoError("Forgejo returned an unexpected response.") from None
    return [repo.model_dump() for repo in repositories or []]


class Forgejo:
    def __init__(self, client: httpx.Client, settings: ForgejoSettings):
        self.client = client
        self.settings = settings

    @contextmanager
    def _request(self, method: str, path: str, *, params=None, payload=None):
        if quote(self.settings.token, safe="") in path:
            raise ForgejoError("Forgejo request path contained a protected credential.")
        try:
            with self.client.stream(
                method, f"{self.settings.url}/api/v1{path}",
                params=params, json=payload, headers={"Authorization": f"token {self.settings.token}"},
                timeout=30, follow_redirects=False,
            ) as response:
                status = response.status_code
                if not response.is_success:
                    reason = API_ERRORS.get(status, "Forgejo request failed.")
                    raise ForgejoError(f"{reason} (HTTP {status}, {method})")
                yield response
        except httpx.RequestError:
            raise ForgejoError(f"Could not complete the Forgejo {method} request. Check the connection.") from None

    def _json[T](self, path: str, schema: TypeAdapter[T], *, params=None) -> T:
        with self._request("GET", path, params=params) as response:
            try:
                return schema.validate_json(response.read(), strict=True)
            except ValidationError:
                raise ForgejoError("Forgejo returned an unexpected response.") from None

    def repositories(self) -> Iterator[Repository]:
        for page in count(1):
            repos = self._json("/user/repos", REPOSITORIES, params={"page": page, "limit": 50, "order_by": "id"})
            if not repos:
                return
            yield from repos

    def repository(self, name: str) -> Repository:
        return self._json(repo_path(name), TypeAdapter(Repository))

    def topics(self, name: str) -> list[str]:
        path = repo_path(name) + "/topics"
        topics = []
        for page in count(1):
            batch = self._json(path, TypeAdapter(Topics), params={"page": page, "limit": 50}).topics
            if not batch:
                return topics
            topics.extend(batch)

    def context(self, repo: Repository, max_chars: int) -> ProjectContext:
        if repo.empty:
            return ProjectContext("", "", "")
        path = repo_path(repo.full_name)
        branch = self._json(f"{path}/branches/{quote(repo.default_branch, safe='/')}", TypeAdapter(Branch))
        sha = branch.commit.id
        if not re.fullmatch(r"[a-fA-F0-9]{40}|[a-fA-F0-9]{64}", sha):
            raise ForgejoError("Forgejo returned an invalid default-branch commit ID.")

        entries = []
        readmes = []
        for page in count(1):
            tree = self._json(
                f"{path}/git/trees/{sha}", TypeAdapter(TreePage),
                params={"recursive": "true", "page": page, "per_page": 1000},
            )
            for entry in tree.tree or []:
                if entry.type != "blob" or entry.mode not in {"100644", "100755"}:
                    continue
                file = PurePosixPath(entry.path)
                if not file.parts or any(
                    part.startswith(".") or part.lower() in SKIP_DIRS for part in file.parts
                ):
                    continue
                name = file.name.lower()
                if len(file.parts) == 1 and name in README_NAMES:
                    readmes.append(file.name)
                suffix = file.suffix.lower()
                if name in MANIFESTS or suffix in LANGUAGES or suffix in TEXT_SUFFIXES or name in README_NAMES:
                    entries.append((name not in MANIFESTS, len(file.parts), entry.path))
            if not tree.truncated:
                break

        readme = ""
        if readmes:
            filename = quote(min(readmes), safe="")
            with self._request("GET", f"{path}/raw/{filename}", params={"ref": sha}) as response:
                data = next(response.iter_bytes(chunk_size=max_chars * 4 + 3), b"")
                readme = data.decode("utf-8-sig", errors="replace")[:max_chars].strip()
        stats = self._json(path + "/languages", LANGUAGE_STATS) or {}
        languages = ", ".join(
            f"{name}: {size} bytes" for name, size in sorted(stats.items(), key=lambda item: (-item[1], item[0]))
        )
        return ProjectContext(readme, "\n".join(entry for _, _, entry in sorted(entries)), languages)

    def write_description(self, name: str, description: str) -> None:
        with self._request("PATCH", repo_path(name), payload={"description": description}):
            pass

    def write_topics(self, name: str, topics: list[str]) -> None:
        with self._request("PUT", repo_path(name) + "/topics", payload={"topics": topics}):
            pass
