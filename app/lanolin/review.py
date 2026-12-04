import argparse
import json
import os
import sys
from collections.abc import Iterable
from itertools import islice
from pathlib import Path
from tempfile import NamedTemporaryFile
from time import sleep

import httpx
from pydantic import BaseModel, ConfigDict, ValidationError

from .describe import DescribeError, DescriptionResult, describe
from .forgejo import Forgejo, ForgejoError, ForgejoSettings
from .project import ProjectContext
from .providers import OpenAICompatibleProvider, ProviderError
from .settings import ConfigError, Settings

PROPOSALS_PATH = Path("proposals.json")
PAUSE_SECONDS = 0.25


class Proposal(BaseModel):
    model_config = ConfigDict(extra="forbid", strict=True)

    repo: str
    repo_id: int
    old_description: str
    old_topics: list[str]
    new: DescriptionResult


class ProposalFile(BaseModel):
    model_config = ConfigDict(extra="forbid", strict=True)

    forgejo_url: str
    proposals: list[Proposal]


def _positive_int(value: str) -> int:
    try:
        number = int(value)
    except ValueError:
        raise argparse.ArgumentTypeError("limit must be a positive integer") from None
    if number < 1:
        raise argparse.ArgumentTypeError("limit must be a positive integer")
    return number


def add_commands(commands) -> None:
    propose = commands.add_parser("propose", help="Generate metadata proposals from Forgejo.")
    propose.add_argument("--repo", help="Select one repository by owner/name.")
    apply = commands.add_parser("apply", help="Review and apply metadata proposals.")
    apply.add_argument("--yes", action="store_true", help="Approve all normal-confidence proposals.")
    for parser in (propose, apply):
        parser.add_argument("--overwrite", action="store_true", help="Include repos with a description and topics.")
        parser.add_argument("--dry-run", action="store_true", help="Preview without writing proposals or metadata.")
        parser.add_argument("--limit", type=_positive_int, help="Inspect at most this many repositories.")


def _paced[T](items: Iterable[T], limit: int | None):
    for index, item in enumerate(islice(items, limit)):
        if index:
            sleep(PAUSE_SECONDS)
        yield item


def _safe_value(value, settings: ForgejoSettings) -> str:
    return json.dumps(settings.redact(value)) if isinstance(value, str) else json.dumps(
        [settings.redact(item) for item in value]
    )


def _write_proposals(payload: ProposalFile) -> None:
    # Create the private file beside the destination so replacement is atomic.
    with NamedTemporaryFile(mode="w", encoding="utf-8", dir=PROPOSALS_PATH.parent, delete=False) as stream:
        temporary = Path(stream.name)
        try:
            json.dump(payload.model_dump(), stream, indent=2)
            stream.write("\n")
            stream.close()
            os.replace(temporary, PROPOSALS_PATH)
        finally:
            temporary.unlink(missing_ok=True)


def _propose(args, forgejo: Forgejo, client: httpx.Client) -> int:
    config = Settings.from_env() if not args.dry_run else None
    provider = OpenAICompatibleProvider(client, config) if config else None
    settings = forgejo.settings
    repositories = [forgejo.repository(args.repo)] if args.repo else forgejo.repositories()
    payload = ProposalFile(forgejo_url=settings.url, proposals=[])
    failed = False
    for repo in _paced(repositories, args.limit):
        name = _safe_value(config.redact(repo.full_name) if config else repo.full_name, settings)
        try:
            if repo.private and config and config.provider == "api" and not config.allow_private_to_remote:
                print(f"Skipped {name}: private project is blocked for the hosted provider.")
                continue
            topics = forgejo.topics(repo.full_name)
            if repo.description.strip() and topics and not args.overwrite:
                print(f"Skipped {name}: description and topics already exist.")
                continue
            if args.dry_run:
                print(f"Would consider {name}{' (private)' if repo.private else ''}.")
                continue

            assert config is not None and provider is not None
            context = forgejo.context(repo, config.max_input_chars)
            private = repo.private
            if config.provider == "api" and not config.allow_private_to_remote:
                # The repository may have changed visibility since the listing was fetched.
                current = forgejo.repository(repo.full_name)
                if current.id != repo.id or current.private:
                    print(f"Skipped {name}: repository identity or privacy changed before generation.")
                    continue
                private = current.private
            context = ProjectContext(
                settings.redact(context.readme), settings.redact(context.file_tree), settings.redact(context.languages),
            )
            result = describe(context, provider, config, private=private)
            proposal = Proposal(
                repo=repo.full_name, repo_id=repo.id, old_description=repo.description, old_topics=topics, new=result,
            )
            if any(settings.token in value for value in [
                proposal.repo, proposal.old_description, *proposal.old_topics, result.description, *result.tags,
            ]):
                raise DescribeError("Proposal contained a protected credential.")
            if config.api_key and any(config.api_key in value for value in [
                proposal.repo, proposal.old_description, *proposal.old_topics,
            ]):
                raise DescribeError("Proposal contained a protected credential.")
            payload.proposals.append(proposal)
        except (DescribeError, ForgejoError, ProviderError, ValueError) as error:
            message = settings.redact(config.redact(str(error)) if config else str(error))
            print(f"Error for {name}: {message}", file=sys.stderr)
            failed = True
    if not args.dry_run:
        _write_proposals(payload)
        print(f"Wrote {len(payload.proposals)} proposal(s) to {PROPOSALS_PATH}.")
    return int(failed)


def _confirmed() -> bool:
    try:
        return input("Apply this proposal? [y/N] ").strip().lower() in {"y", "yes"}
    except EOFError:
        return False


def _apply(args, forgejo: Forgejo) -> int:
    settings = forgejo.settings
    try:
        payload = ProposalFile.model_validate_json(PROPOSALS_PATH.read_bytes())
    except ValidationError:
        raise ValueError("proposals.json is invalid. Run propose again.") from None
    if payload.forgejo_url != settings.url:
        raise ValueError("proposals.json targets a different Forgejo site. Run propose again.")

    failed = False
    for proposal in _paced(payload.proposals, args.limit):
        name = _safe_value(proposal.repo, settings)
        description_written = False
        try:
            new = proposal.new
            if any(settings.token in value for value in [proposal.repo, new.description, *new.tags]):
                raise ValueError("Proposal contained a protected credential.")
            repo = forgejo.repository(proposal.repo)
            if repo.id != proposal.repo_id or repo.full_name.casefold() != proposal.repo.casefold():
                print(f"Skipped {name}: repository identity changed since proposal.")
                continue
            topics = forgejo.topics(proposal.repo)
            needs_description = repo.description != new.description
            needs_topics = set(topics) != set(new.tags)
            if not (needs_description or needs_topics):
                print(f"Skipped {name}: already matches the proposal.")
                continue
            if repo.description.strip() and topics and not args.overwrite:
                print(f"Skipped {name}: description and topics already exist.")
                continue
            if (
                repo.description not in {proposal.old_description, new.description}
                or set(topics) not in (set(proposal.old_topics), set(new.tags))
            ):
                print(f"Skipped {name}: metadata changed since proposal. Run propose again.")
                continue

            print(f"{name} ({new.confidence} confidence)")
            print(f"  Description: {_safe_value(repo.description, settings)} -> {_safe_value(new.description, settings)}")
            print(f"  Topics: {_safe_value(topics, settings)} -> {_safe_value(new.tags, settings)}")
            if args.dry_run:
                continue
            if args.yes and new.confidence == "low":
                print(f"Skipped {name}: low confidence requires individual confirmation.")
                continue
            if not args.yes:
                if not _confirmed():
                    print(f"Skipped {name}: proposal declined.")
                    continue
                current = forgejo.repository(proposal.repo)
                if (
                    current.id != repo.id or current.full_name != repo.full_name
                    or current.description != repo.description
                    or set(forgejo.topics(proposal.repo)) != set(topics)
                ):
                    print(f"Skipped {name}: metadata changed during review. Run propose again.")
                    continue
            if needs_description:
                forgejo.write_description(proposal.repo, new.description)
                description_written = True
            if needs_topics:
                forgejo.write_topics(proposal.repo, new.tags)
            print(f"Applied {name}.")
        except (ForgejoError, ValueError) as error:
            message = settings.redact(str(error))
            if description_written:
                message = f"Description was updated but topics could not be confirmed. {message}"
            print(f"Error for {name}: {message}", file=sys.stderr)
            failed = True
    return int(failed)


def run(args) -> int:
    try:
        settings = ForgejoSettings.from_env()
        with httpx.Client(trust_env=False) as client:
            forgejo = Forgejo(client, settings)
            return _propose(args, forgejo, client) if args.command == "propose" else _apply(args, forgejo)
    except (ConfigError, ForgejoError, ValueError) as error:
        print(f"Error: {error}", file=sys.stderr)
    except OSError:
        print("Error: Could not read or write proposals.json.", file=sys.stderr)
    except KeyboardInterrupt:
        print("\nReview interrupted.", file=sys.stderr)
        return 130
    return 1
