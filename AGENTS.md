# Working on tidy

Run `git config core.hooksPath .githooks` once per clone.

- Every commit that changes `src/`, `npm/`, `build.rs` or `.pre-commit-hooks.yaml` needs a change set: `changes/next/<short-name>.md`. The first line is `type: added`, `type: changed`, `type: fixed` or `type: internal`; the rest is one or two plain sentences for people who use tidy. The commit hook rejects agent commits without one. Never bypass it with `--no-verify`.
- Change sets are published on the Changes page of the website. `internal` ones are not shown.
- When releasing, rename `changes/next` to `changes/<version>` and add its date to `changes/releases.json`.
- No code comments. Use clear names.
- `fixtures/bad-site` is wrong on purpose. Only run tidy there with `-n`.
- Before committing: `cargo clippy --all-targets -- -D warnings` and `cargo test`. For `site/`: `npm run build`.
- The website uses only the tokens and parts on its style guide page (`site/src/StyleGuide.tsx`).
