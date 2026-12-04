import os
from collections import Counter
from dataclasses import dataclass
from pathlib import Path

SKIP_DIRS = {"node_modules", "venv", "env", "virtualenv", "__pycache__", "build", "dist", "target", "out"}
MANIFESTS = {
    "dockerfile", "makefile", "go.mod", "cargo.toml", "package.json", "pyproject.toml",
    "requirements.txt", "gemfile", "composer.json", "pom.xml", "build.gradle", "tsconfig.json",
}
LANGUAGES = {
    ".c": "C", ".cpp": "C++", ".cs": "C#", ".css": "CSS", ".go": "Go", ".html": "HTML",
    ".java": "Java", ".js": "JavaScript", ".jsx": "JavaScript", ".kt": "Kotlin",
    ".lua": "Lua", ".php": "PHP", ".py": "Python", ".rb": "Ruby", ".rs": "Rust",
    ".sh": "Shell", ".sql": "SQL", ".swift": "Swift", ".ts": "TypeScript", ".tsx": "TypeScript",
}
TEXT_SUFFIXES = {".md", ".rst", ".txt", ".toml", ".json", ".yaml", ".yml", ".ini", ".xml"}


@dataclass(frozen=True)
class ProjectContext:
    readme: str
    file_tree: str
    languages: str


def read_project(root: Path, max_readme_chars: int) -> ProjectContext:
    if not root.is_dir():
        raise ValueError("PATH must be a project folder.")

    readme = ""
    for candidate in sorted(root.iterdir()):
        if (
            candidate.name.lower() in {"readme", "readme.md", "readme.rst", "readme.txt"}
            and not candidate.is_symlink() and candidate.is_file()
        ):
            with candidate.open(encoding="utf-8-sig", errors="replace") as stream:
                readme = stream.read(max_readme_chars).strip()
            break

    entries = []
    languages: Counter[str] = Counter()
    for directory, subdirs, files in os.walk(root):
        folder = Path(directory)
        subdirs[:] = sorted(
            name for name in subdirs
            if not name.startswith(".") and name.lower() not in SKIP_DIRS
        )
        for name in sorted(files):
            path = folder / name
            if name.startswith(".") or path.is_symlink() or not path.is_file():
                continue
            suffix = path.suffix.lower()
            priority = name.lower() in MANIFESTS
            language = LANGUAGES.get(suffix)
            if priority or language or suffix in TEXT_SUFFIXES or name.lower() == "readme":
                relative = path.relative_to(root)
                entries.append((not priority, len(relative.parts), relative.as_posix()))
            if language:
                languages[language] += 1

    return ProjectContext(
        readme=readme,
        file_tree="\n".join(entry for _, _, entry in sorted(entries)),
        languages=", ".join(name for name, _ in languages.most_common()),
    )
