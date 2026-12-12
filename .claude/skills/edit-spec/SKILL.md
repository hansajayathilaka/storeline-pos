---
name: edit-spec
description: Change Storeline requirement documents in docs/ - writing style, id rules, section structure, which other docs must change together, and owner-decision guardrails. Use for any edit to docs/01-overview, docs/02-architecture or docs/03-features.
---

# Edit the requirements

## Style
- Plain, direct English; present tense; "the system …" or imperative. Short sentences. Tables for requirement lists.
- Modern POS vocabulary (invoice, GRN, receipt, open item, FIFO layer, park draft). No old-system field names, numbered fields, old file names or old SRS ids — except in the F22 import mapping, which needs them.
- No `[OPEN]` / TBD markers or gap lists. Unresolved questions go to the "Open questions" table in `docs/04-plan/roadmap.md`.
- Name the product "Storeline". Describe the first shop only as the first deployment, not as the product's purpose.

## Ids
- `Fnn-FR-nnn` requirement, `Fnn-BR-nnn` business rule, `Fnn-AC-nnn` acceptance criterion, `NFR-xxx-nnn`, `SEC-nnn`, decisions `Dn`, integrity checks `IC-n`.
- Never renumber, reuse or delete-and-reuse an id. To drop a requirement, change its priority to **W** with one line saying why.
- New ids are appended to the end of their table. Each requirement has a MoSCoW priority.
- Acceptance criteria are testable: given/when/then or a concrete example with numbers.

## Change together
| If you change… | Also update |
|---|---|
| A table or column | Feature "Data" section and `02-architecture/data-model-overview.md` |
| A setting | F02 settings catalogue |
| A permission or role | `01-overview/users-and-roles.md` and `02-architecture/security.md` if it is a security rule |
| A command | Feature "Backend commands" section |
| A posting | Feature "Posting transaction" section and F16 account mapping |
| A key | `02-architecture/ui-guidelines.md` if global |
| A term | `01-overview/glossary.md` |
| A file or feature | `docs/README.md` index |

## Guardrails
Owner decisions D1–D13 (`01-overview/vision-and-scope.md` §4) and the architecture principles AP-1…AP-7 change only with the owner's explicit agreement. If an edit would contradict one, stop and ask.

After editing, grep `docs/` for the old wording and for every id you touched to catch broken references.
