# Contributing

Read [CLAUDE.md](CLAUDE.md) first: it holds the rules that must never break (core isolation, one transaction per business event, append-only history, typed contract). Setup and everyday commands are in [docs/04-plan/dev-environment.md](docs/04-plan/dev-environment.md).

## Branches and pull requests

- `main` is protected: no direct pushes, no force pushes, linear history.
- Work on a branch and open a pull request. Branch names:
  - `slice/<n>-<topic>` for a build slice from the backend plan (`slice/7-ci-release`)
  - `feat/Fnn-<topic>` for a feature (`feat/F04-item-search`)
  - `fix/<topic>` for a bug fix
- **Squash merge only.** The PR title becomes the commit message on `main`, so it follows the format below.
- A change that alters behaviour updates the spec in `docs/` in the same PR (see the `edit-spec` rules in CLAUDE.md).

## Commit messages and PR titles

Both use [Conventional Commits](https://www.conventionalcommits.org/):

```
<type>(<scope>): <summary>
```

- **Summary:** imperative ("add", not "added"), starts lower case, no final full stop. Keep the whole line within 72 characters.
- **Scope** (optional): the feature id (`F04`) or the area (`ui`, `core`, `db`, `import`, `ci`, `deps`).
- **One PR, one type.** If a PR needs two, split it. If it cannot be split, use the type with the larger version bump.

| Type | Use for | Version bump |
|---|---|---|
| `feat` | New behaviour a user can see | minor |
| `fix` | Bug fix | patch |
| `perf` | Faster, same behaviour | patch |
| `refactor` | Code change, same behaviour | none |
| `docs` | Documentation and specs only | none |
| `test` | Tests only | none |
| `build` | Build, packaging, dependencies | none |
| `ci` | GitHub Actions workflows | none |
| `chore` | Anything else | none |
| `revert` | Undo an earlier change | patch |

**Breaking changes** add `!` after the type or scope and a `BREAKING CHANGE:` line in the body saying what the user or installer must do. Examples: a database an older version cannot open, a removed command, a changed setting.

Examples:

```
feat(F04): add vehicle multi-select to the item card
fix(ui): open payment only after invoice totals are current
refactor(core): move rounding into one module
feat(db)!: store quantities in thousandths
```

The PR description says what changed and why. Commits inside a branch use the same format.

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

- Versions are SemVer `X.Y.Z`, tagged `vX.Y.Z`. `sl-server --version` prints `<version>+<git short sha>`.
- **A merge to `main`** publishes a release with the Linux and Windows archives, the installers and `SHA256SUMS`. Releases are never drafts or pre-releases, and old ones are kept.
- **The next version** is the last release plus the largest bump among the commits since it (table above). Before `1.0.0`, a breaking change bumps the minor number; from `1.0.0` it bumps the major number. If every change is "none", nothing is released. The first release is the `Cargo.toml` version.
- The workflow writes the version into `Cargo.toml` for the build only. To force a higher number (for example `1.0.0`), raise `[workspace.package] version` in a PR titled `chore: release <version>`.
- Build the same archives locally with `cargo xtask release` (output in `target/release-artifacts/`; `--dry-run` shows the steps).
- Archives: `storeline-<version>-x86_64-unknown-linux-gnu.tar.gz` and `storeline-<version>-x86_64-pc-windows-msvc.zip`. Workflows: [.github/workflows/ci.yml](.github/workflows/ci.yml), [.github/workflows/release.yml](.github/workflows/release.yml).

## Migrations and generated code

- Never edit an applied migration; add a new numbered file (`cargo xtask check-migrations` enforces it).
- Never hand-edit `ui/src/lib/api/generated/`; run `cargo xtask codegen`.
- Legacy data under `legacy/` is never committed or sent to outside services.
