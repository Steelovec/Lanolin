# Decisions

## ADR-001: Waive 88 obligations
Status: accepted (2026-12-07)
Context: no recorded case exercises 88 obligations: `export:app/lanolin/cli.py#logger`, `export:app/lanolin/cli.py#main`, `export:app/lanolin/describe.py#DescribeError`, `export:app/lanolin/describe.py#DescriptionResult`, `export:app/lanolin/describe.py#DescriptionResult.confidence`, `export:app/lanolin/describe.py#FENCE`, `export:app/lanolin/describe.py#INSTRUCTIONS`, `export:app/lanolin/describe.py#Metadata`, `export:app/lanolin/describe.py#Metadata.description`, `export:app/lanolin/describe.py#Metadata.model_config` and 78 more, listed in rust/obligations-decisions.toml
Decision: waived, because These Python symbols implement the CLI and were never a supported import API. The Rust service and CLI expose the documented operations, and the two deterministic bridges have separate exact gates.
Consequences: `app lift` no longer stops on them, and nothing proves the lifted program reproduces them; delete the entry from the decisions file to make them block again

## ADR-002: Waive 11 obligations
Status: accepted (2026-12-07)
Context: no recorded case exercises 11 obligations: `command:app/lanolin/cli.py#check-provider`, `command:app/lanolin/cli.py#describe`, `command:app/lanolin/review.py#apply`, `command:app/lanolin/review.py#propose`, `flag:app/lanolin/cli.py#describe/--private`, `flag:app/lanolin/cli.py#describe/<path>`, `flag:app/lanolin/review.py#--dry-run`, `flag:app/lanolin/review.py#--limit`, `flag:app/lanolin/review.py#--overwrite`, `flag:app/lanolin/review.py#apply/--yes` and 1 more, listed in rust/obligations-decisions.toml
Decision: waived, because The CLI recording covers 15 error cases. The new web and queue workflow is covered by Rust integration tests. The legacy Forgejo metadata-write workflow was explicitly replaced by Lanolin-owned metadata.
Consequences: `app lift` no longer stops on them, and nothing proves the lifted program reproduces them; delete the entry from the decisions file to make them block again

## ADR-003: Waive 44 obligations
Status: accepted (2026-12-07)
Context: no recorded case exercises 44 obligations: `error:app/lanolin/__main__.py#(module):raise SystemExit(main())`, `error:app/lanolin/cli.py#main:raise ProviderError("Provider returned an empty completion."`, `error:app/lanolin/describe.py#Metadata.one_line:raise ValueError("Description must be a non-empty single lin`, `error:app/lanolin/describe.py#describe:raise DescribeError( "Refusing to send a private project to `, `error:app/lanolin/describe.py#describe:raise DescribeError("Provider output contained a protected c`, `error:app/lanolin/describe.py#describe:raise DescribeError("Provider returned invalid description o`, `error:app/lanolin/forgejo.py#Forgejo._json:raise ForgejoError("Forgejo returned an unexpected response.`, `error:app/lanolin/forgejo.py#Forgejo._request:raise ForgejoError("Forgejo request path contained a protect`, `error:app/lanolin/forgejo.py#Forgejo._request:raise ForgejoError(f"Could not complete the Forgejo {method}`, `error:app/lanolin/forgejo.py#Forgejo._request:raise ForgejoError(f"{reason} (HTTP {status}, {method})")` and 34 more, listed in rust/obligations-decisions.toml
Decision: waived, because Python-specific exceptions, logging, approval prompts and API mutation failure modes are outside the Rust contract. Rust checks typed failures, privacy enforcement, provider errors, and durable retries with tests.
Consequences: `app lift` no longer stops on them, and nothing proves the lifted program reproduces them; delete the entry from the decisions file to make them block again

## ADR-004: Attest 5 families: command, flag, route, env, error-path
Status: accepted (2026-12-07)
Context: the ledger cannot prove these families complete (`command`: partial, 4 listed, 5 not listed; `flag`: partial, 7 listed, 6 not listed; `route`: none-found, 0 listed, 0 not listed; `env`: unknown, 0 listed, 2 not listed; `error-path`: partial, 45 listed, 0 not listed)
Decision: attested by a person, because Reviewed all Python modules and 41 Python tests. The original interface is the four-command CLI documented in the plan; its environment is explicitly inventoried and the Rust replacement has a loopback web service with no Python runtime.
Consequences: `app lift` accepts the families as they are listed today; the attestation stops holding as soon as the ledger of any of them changes, and a new one is then needed
