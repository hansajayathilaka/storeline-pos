# Seed fixture

Master data for development, demo and training databases. **Never used for go-live**: the shop's
data comes from the F22 importer. All names and numbers are fictional; nothing is copied from
`legacy/`.

| File | What |
|---|---|
| `storeline-seed.v1.json` | The fixture. Generated: do not edit by hand |
| `csv-import.v1.json` | The package the UI makes from CSV files. Written by `csv.convert.test.ts` (`npx vitest run -u` in `ui/`) and imported by `masters_import.rs` |
| `schema.json` | JSON Schema of the file. The Rust model is `sl-app::seed::SeedFile` |

## Produce and check

```sh
pnpm -C ui seed:export          # regenerate from ui/src/lib/api/mock/seed/*
cargo xtask seed-export         # the same, through xtask
cargo xtask seed-export --check # validate; with ui dependencies installed, also compare
                                # the file with a fresh export
```

`--check` always validates the committed file with the Rust model. The comparison with the UI
builders needs `pnpm -C ui install`; without it that half is skipped with a message.
`generated_from` names the commit of the last change to the data and is ignored by the comparison.

## Import

```sh
cargo run -p sl-cli -- seed --db target/dev-data/shop.db --fixture fixtures/seed/storeline-seed.v1.json
```

`--dry-run` writes nothing. `--profile demo --allow-demo-users` also creates the demo users with
their PINs. The import refuses a database that holds posted documents or stock movements. It does
not create opening stock or opening balances (owner decision D5).
