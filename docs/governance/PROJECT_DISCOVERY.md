# Project Discovery

## Current state

- Project root: this checkout.
- Current implementation: Tauri desktop application (React/TypeScript + Rust), local SQLite vault, MCP sidecar, CLI, Windows installer and project-specific agent skills.
- Repository history includes development-only handoff and design records; review them separately before publishing.
- Target: Windows 11 first, macOS later.

## Execution mode

`single-maintainer with AI assistance`; keep release, installation, security and cross-platform acceptance evidence separate.

## Complexity

`COMPLEX`: desktop UI + native core + cryptography + filesystem export + security acceptance.

## Real resources

No login, private credential or real provider key is needed for synthetic development. Clean-machine Windows and macOS installation acceptance remain separate release gates.
