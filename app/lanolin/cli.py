import argparse
import json
import logging
import sys
from pathlib import Path
from time import perf_counter

import httpx

from . import review
from .describe import DescribeError, describe
from .project import read_project
from .providers import OpenAICompatibleProvider, ProviderError
from .settings import ConfigError, Settings

logger = logging.getLogger(__name__)


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(prog="python -m lanolin")
    commands = parser.add_subparsers(dest="command", required=True)
    describe_parser = commands.add_parser("describe", help="Describe a local project folder.")
    describe_parser.add_argument("path", type=Path)
    describe_parser.add_argument("--private", action="store_true", help="Mark the project as private.")
    commands.add_parser("check-provider", help="Test the configured provider.")
    review.add_commands(commands)
    args = parser.parse_args(argv)

    logging.basicConfig(level=logging.INFO, format="%(message)s")
    for library in ("httpx", "httpcore"):
        logging.getLogger(library).setLevel(logging.CRITICAL + 1)
    if args.command in {"propose", "apply"}:
        return review.run(args)
    try:
        settings = Settings.from_env()
    except ConfigError as error:
        print(f"Error: {error}", file=sys.stderr)
        return 1

    start = perf_counter()
    repo = "-"
    model = settings.redact(settings.model)
    status = "failure"
    try:
        with httpx.Client(trust_env=False) as client:
            provider = OpenAICompatibleProvider(client, settings)
            if args.command == "describe":
                repo = args.path.absolute().name
                context = read_project(args.path, settings.max_input_chars)
                result = describe(context, provider, settings, private=args.private).model_dump()
            else:
                if not provider.complete([{"role": "user", "content": "Reply with OK."}]).strip():
                    raise ProviderError("Provider returned an empty completion.")
                result = {
                    "status": "success", "model": model,
                    "response_seconds": round(perf_counter() - start, 3),
                }
        print(json.dumps(result))
        status = "success"
        return 0
    except (DescribeError, ProviderError, ValueError) as error:
        print(f"Error: {settings.redact(str(error))}", file=sys.stderr)
        return 1
    except OSError:
        print("Error: Could not read the project folder or README.", file=sys.stderr)
        return 1
    finally:
        logger.info(
            "repo=%r provider=%s model=%r duration_seconds=%.3f status=%s",
            settings.redact(repo), settings.provider, model, perf_counter() - start, status,
        )
