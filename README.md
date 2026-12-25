# SecretHub

Local-first developer secret and project environment manager for Windows.

## Status

The project is being built from the PRD in dependency order. The first release target is a secure vertical slice: create a master password, save encrypted secret metadata/payload, unlock after restart, select secrets, preview and export a `.env` file.

## Development

```powershell
npm install --prefix apps/desktop
npm run dev
npm test
npm run typecheck
npm run build
cargo test --workspace
npx tauri build --debug
```

The browser E2E uses the local Vite preview and the host-installed Chrome:

```powershell
python C:\Users\Administrator\.codex\skills\webapp-testing\scripts\with_server.py --server "npm --prefix apps/desktop run dev -- --host 127.0.0.1" --port 1420 -- python tests/e2e/golden_path.py
```

The MSI and NSIS bundles are written to `target/debug/bundle`. The actual vault database lives in the per-user Tauri app-data directory, not in the repository.

## CLI and MCP

Build the shared-core CLI with `cargo build -p secrethub-cli`. It supports `status`, metadata-only `catalog`, hidden-input `create`, and `run --secret-id ... -- <program>` runtime injection without writing `.env`; set `SECRETHUB_DB_PATH` to target a specific local vault. Build and smoke-test the metadata-only MCP server with `npm run mcp:smoke`, then run `node apps/mcp/dist/index.js` over stdio.

The MCP server exposes `secrethub_*` catalog/recommendation tools. It opens SQLite read-only, never decrypts payloads, and writes only a value-free pending plan; SecretHub Desktop must show the request and confirm before the existing safe export path writes project files.

For runtime injection, copy `.secrethub.toml.example` to `.secrethub.toml` in a project and list only environment-key names. The file contains no Secret values and can be committed. Run `secrethub-cli run -- <program>` from that project.

The V3.5 proxy policy foundation is in `crates/proxy`: it issues short-lived tokens and validates fixed provider origins without storing token plaintext. HTTP forwarding remains a separate implementation gate.

For AI-driven project setup, the repository includes `skills/secrethub-project-env/SKILL.md`. Register this skill together with the local SecretHub MCP server in the AI coding client. The skill checks project requirements, SecretHub metadata, `hasValue`, and API-key validation status before it creates a confirmation-required project environment plan. Missing, unvalidated, invalid, or unauthorized credentials stop the workflow and ask the user to configure them locally before the AI retries; plaintext values never enter the AI context.
The forwarding binary is documented in `apps/proxy/README.md`; real-provider smoke remains deliberately unconfigured unless a user enters a test credential locally.

Add Secret is template-first: choose a mainstream domestic/global provider, then choose a curated model or `Custom model ID`. The provider's API-key page, default API-key environment key, model ID and model environment key are prefilled. The API-key environment key is optional; an empty key is retained as a local vault entry but is omitted from `.env` output. Provider templates are local and value-free in `packages/provider-definitions/providers.json`, the single catalog shared by the desktop UI, the Rust provider registry (key detection, validation URLs, fixed origins) and the MCP recommender, so they can be reviewed or extended without touching encrypted payload handling.

For manual inspection after creating/unlocking the local vault, import the synthetic fixture `tests/fixtures/manual-test-fixture.txt` through the Import button as `.env` content. It contains no usable credentials and is safe for local UI/export testing; the native vault is intentionally not pre-seeded silently.

## Security

Read [SECURITY.md](SECURITY.md) before using real credentials. Never paste a real API key into chat, tests, fixtures or commits.

### Local macOS installation (single app)

Use `bash scripts/install-local-macos.sh` for local desktop builds, and launch
`/Applications/SecretHub.app`. The installer stops if SecretHub is running,
keeps the original vault untouched, registers the canonical app and removes
the generated bundle after the new installation is verified. No permanent app
backup is retained. For a pre-built bundle in the
same Cargo target directory, use `--install-built`. Do not launch temporary or
release-output copies directly. The desktop also uses Tauri's single-instance
plugin (focus existing window) and an OS-level exclusive vault startup lock.
The independent MCP sidecar remains supported.
