# SecretHub

Local-first developer secret and project environment manager for Windows.

## Start here

See the [中文使用指南](docs/USAGE.md) for Windows setup, local backups, and optional AI client integration. The installer and the code in this checkout may differ. Connecting an AI client is not required for local use.

- **Save a credential:** enter the value in SecretHub Desktop, not in a chat. Keep sensitive group variables marked secret.
- **Prepare a project:** search and select multiple entries, choose individual group variables, and preview the target `.env`. Review overwrites and skip unwanted keys before writing. If a write is rejected after an external edit, preview again.
- **Ask an agent:** start with “List the environment variable names this project needs and tell me which are missing. Do not write files.” Review the proposed changes in Desktop before approving an export.

The MCP catalog can be read while the vault is locked. It excludes personal logins unless marked for development, cards, and notes. It can return non-secret group values when explicitly enabled. Exported `.env` files contain plaintext; other programs with filesystem access can read them.

## Development

```powershell
npm install --prefix apps/desktop
npm install --prefix apps/mcp
npm test
npm run typecheck
npm run build
npm run mcp:test
npm run mcp:smoke
cargo test --workspace
```

For browser E2E, start Vite from the repository root. In a second terminal at the same location, run the test with Python Playwright and Chrome installed:

```powershell
npm --prefix apps/desktop run dev -- --host 127.0.0.1 --port 1420
```

```powershell
python tests/e2e/golden_path.py
```

For a desktop debug bundle, run `npx tauri build --debug` from `apps/desktop` after preparing the MCP sidecar. The MSI and NSIS bundles are written to `target/debug/bundle`. The actual vault database lives in the per-user Tauri app-data directory, not in the repository.

## CLI and MCP

Build the shared-core CLI with `cargo build -p secrethub-cli`. It supports `status`, metadata-only `catalog`, hidden-input `create`, and `run --secret-id ... -- <program>` runtime injection without writing `.env`; set `SECRETHUB_DB_PATH` to target a specific local vault. Build and smoke-test the metadata-only MCP server with `npm run mcp:smoke`, then run `node apps/mcp/dist/index.js` over stdio.

The MCP server opens SQLite read-only and never decrypts credential payloads. It queues requests for SecretHub Desktop. For a project environment plan, Desktop shows the proposed changes and requires confirmation before writing files.

For runtime injection, copy `.secrethub.toml.example` to `.secrethub.toml` in a project and list only environment-key names. The file contains no Secret values and can be committed. Run `secrethub-cli run -- <program>` from that project.

The V3.5 proxy policy foundation is in `crates/proxy`: it issues short-lived tokens and validates fixed provider origins without storing token plaintext. HTTP forwarding remains a separate implementation gate.

For AI-driven project setup, the repository includes `skills/secrethub-project-env/SKILL.md`. Register this skill together with the local SecretHub MCP server in the AI coding client. The skill checks project requirements, SecretHub metadata, `hasValue`, and API-key validation status before it creates a confirmation-required project environment plan. Missing, unvalidated, invalid, or unauthorized credentials stop the workflow and ask the user to configure them locally before the AI retries; plaintext values never enter the AI context.
The forwarding binary is documented in `apps/proxy/README.md`; real-provider smoke remains deliberately unconfigured unless a user enters a test credential locally.

Add Secret is template-first: choose a mainstream domestic/global provider, then choose a curated model or `Custom model ID`. The provider's API-key page, default API-key environment key, model ID and model environment key are prefilled. The API-key environment key is optional; an empty key is retained as a local vault entry but is omitted from `.env` output. Provider templates are local and value-free in `packages/provider-definitions/providers.json`, the single catalog shared by the desktop UI, the Rust provider registry (key detection, validation URLs, fixed origins) and the MCP recommender, so they can be reviewed or extended without touching encrypted payload handling.

For manual inspection after creating/unlocking the local vault, import the synthetic fixture `tests/fixtures/manual-test-fixture.txt` through the Import button as `.env` content. It contains no usable credentials and is safe for local UI/export testing; the native vault is intentionally not pre-seeded silently.

## Security

Read [SECURITY.md](SECURITY.md) before using real credentials. Never paste a real API key into chat, tests, fixtures or commits.
