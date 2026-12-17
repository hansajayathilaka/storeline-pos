# Storeline

Keyboard-first desktop point-of-sale, inventory and double-entry accounting for retail and trade shops. Works offline on a single Windows PC, with an optional LAN mode for more counters.

**Stack:** Rust core · Tauri 2 · Svelte 5 + Vite + TypeScript · SQLite.

**Status:** requirements final; implementation starts with milestone M0.

## Start here

| Document | Content |
|---|---|
| [docs/README.md](docs/README.md) | Requirements index (overview, architecture, features F01–F22) |
| [docs/04-plan/tech-stack.md](docs/04-plan/tech-stack.md) | Tools, libraries, repository layout |
| [docs/04-plan/roadmap.md](docs/04-plan/roadmap.md) | Milestones and go-live plan |
| [docs/04-plan/dev-environment.md](docs/04-plan/dev-environment.md) | Setup and everyday commands |
| [CONTRIBUTING.md](CONTRIBUTING.md) | Branches, PRs, required checks, releases |
| `pnpm -C ui e2e:real` | Browser suite against the real backend and the production UI (see [dev-environment](docs/04-plan/dev-environment.md) §2a) |
| [legacy/README.md](legacy/README.md) | The old system and its data (not in version control) |
| [CLAUDE.md](CLAUDE.md) | Rules and conventions for working on this repository |
