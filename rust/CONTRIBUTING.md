# Contributing

1. Fork and branch from `main`; keep changes focused.
2. `cargo fmt --all`, `cargo clippy --workspace --all-targets`, `cargo test --workspace`.
3. `cd apps/web && npm run test && npx tsc --noEmit && npm run build`.
4. Add tests for behavior changes; provider and integration tests must not hit the network.
5. Never commit keys, databases, logs or build output.
6. Describe the user-visible change and how you verified it.

## Commits

`area: imperative summary` — e.g. `agent: verify tool results before completion`.

## Security

Report vulnerabilities privately to the maintainer before public disclosure.
