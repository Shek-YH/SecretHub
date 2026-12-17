# SecretHub V1 Task Ledger

The machine-readable ledger in `.ai-ledger/` is authoritative for execution state. This file is a human-readable phase map kept in sync at phase boundaries.

| ID | Phase | Goal | Status | Evidence |
|---|---|---|---|---|
| R01 | Architecture | decisions, threat model, data model, task decomposition | COMPLETED | design/governance docs |
| R02 | Core Security | KDF, AES-GCM, zeroization, redaction | COMPLETED | R02-R09 evidence |
| R03 | Storage | SQLite schema, migrations, repository | COMPLETED | storage/core tests |
| R04 | Vault | CRUD, mask/reveal/copy, lock lifecycle | COMPLETED | restart/unlock + CRUD tests |
| R05 | Desktop | shell, list, detail, add/edit, search, zh/en switch | COMPLETED | Vitest + Playwright E2E |
| R06 | Export | selection, folder picker, preview, dotenv, conflict, gitignore | COMPLETED | exporter tests + Tauri commands |
| R07 | Profile | create/edit/apply, project history | COMPLETED | profile/storage tests + UI pages |
| R08 | Provider | registry, detection, fixed validators | COMPLETED | registry + HTTPS/SSRF tests |
| R09 | QA | unit/integration/security/E2E/release artifacts | IN_PROGRESS | automated gates and isolated native Windows journey pass; clean-machine install, registration and upgrade remain |
| R10 | V2 MCP | metadata catalog, recommendation and confirmation-required plans | COMPLETED | MCP protocol smoke + TypeScript tests |
| R11 | CLI | shared-core status/catalog/hidden-input create | COMPLETED | Rust check/clippy/test/help smoke |
| R12 | Import / AI bridge | `.env`/JSON import and confirmation boundary | COMPLETED | parser/Tauri commands/pending-plan bridge; native manual visual acceptance remains under R09 |
| R13 | Agent Proxy | short-lived token and fixed endpoint policy | WAITING_USER | HTTP forwarding and unauthorized tests pass; real-provider smoke needs local test credential |
| R14 | Classification | type/category/scope/favorite/archived metadata and filters | COMPLETED | storage/core tests + desktop filters |
| R15 | Provider templates | provider-first add flow, model metadata and optional env key | COMPLETED | provider/model tests, E2E, Rust migration and Tauri package pass; real provider/manual acceptance remains separate |
| R16 | Credential routing | type-first Add Secret flow with dedicated non-API-key forms | COMPLETED | App tests 3/3, Golden E2E and Tauri rebuild pass |
| R17 | Reliability and quick actions | export feedback, edit persistence, system links and copy modes | COMPLETED | Rust workspace, desktop 7/7, MCP 4/4, E2E, security scan and Tauri package pass |
| R18 | Export and validation semantics | Env-only copy/export, select all, fixed-provider validation | COMPLETED | native command tests 2/2, Core 7/7, provider endpoint tests, desktop 7/7 and package gates pass |
| R19 | Request URL and profiles | request address Env projection and ID-backed profile CRUD | COMPLETED | Rust workspace, desktop 8/8, MCP 4/4 and Tauri package pass |
| R20 | Profile detail editor | draft-based profile membership editor with nested credential picker | COMPLETED | Desktop 9/9 and latest frontend build pass; final Tauri rebuild pending |
