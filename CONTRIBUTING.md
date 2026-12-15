# Contributing

Read [CLAUDE.md](CLAUDE.md) first: it holds the rules that must never break (core isolation, one transaction per business event, append-only history, typed contract). Setup and everyday commands are in [docs/04-plan/dev-environment.md](docs/04-plan/dev-environment.md).

## Branches and pull requests

- `main` is protected: no direct pushes, no force pushes, linear history.
- Work on a branch and open a pull request. Branch names:
  - `slice/<n>-<topic>` for a build slice from the backend plan (`slice/7-ci-release`)
  - `feat/Fnn-<topic>` for a feature (`feat/F04-item-search`)
  - `fix/<topic>` for a bug fix
- **Squash merge only.** The PR title becomes the commit message on `main`; write it as one imperative line.
- A change that alters behaviour updates the spec in `docs/` in the same PR (see the `edit-spec` rules in CLAUDE.md).

## Required checks

A PR can merge only when these pass (GitHub branch protection, "require status checks"):

| Check | What it runs |
|---|---|
| `rust (ubuntu-latest)` | fmt, clippy `-D warnings` (workspace minus `storeline-desktop`), `check-deps`, `check-migrations`, `seed-export --check`, `codegen --check`, `cargo deny`, nextest |
| `rust (windows-latest)` | the same, minus `seed-export --check` and `cargo deny` |
| `desktop (ubuntu-latest)` | the UI for Tauri (`build:tauri`), then clippy `-D warnings` on `storeline-desktop` (WebKitGTK packages installed first) |
| `desktop (windows-latest)` | the same on Windows |
| `ui` | `pnpm -C ui` lint, check, test, build (with the bundle budget) |

`perf (search 20k items)` also runs on every PR; add it to the required list once it has proven stable on GitHub's runners.

Run the same checks locally before pushing: `cargo xtask ci`.

## Releases and versioning

- The single version source is `[workspace.package] version` in the root `Cargo.toml` (SemVer, starting at `0.1.0`). `sl-server --version` prints `<version>+<git short sha>`.
- **Every merge to `main`** publishes a **pre-release** named `v<version>-main.<run_number>` (for example `v0.1.0-main.42`) with the Linux and Windows archives and `SHA256SUMS`. Only the 10 newest pre-releases are kept.
- **A full release is manual.** Bump `version` in `Cargo.toml` in a PR, merge it, then tag the merge commit and push the tag:

  ```
  git tag v0.2.0 <merge-commit>
  git push origin v0.2.0
  ```

  The tag must equal `v<Cargo.toml version>`; the workflow refuses a mismatch.
- Build the same archives locally with `cargo xtask release` (output in `target/release-artifacts/`; `--dry-run` shows the steps).
- Archives: `storeline-<version>-x86_64-unknown-linux-gnu.tar.gz` and `storeline-<version>-x86_64-pc-windows-msvc.zip`. Workflows: [.github/workflows/ci.yml](.github/workflows/ci.yml), [.github/workflows/release.yml](.github/workflows/release.yml).

## Migrations and generated code

- Never edit an applied migration; add a new numbered file (`cargo xtask check-migrations` enforces it).
- Never hand-edit `ui/src/lib/api/generated/`; run `cargo xtask codegen`.
- Legacy data under `legacy/` is never committed or sent to outside services.
