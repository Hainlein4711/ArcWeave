# Contributing to ArcWeave

Thank you for your interest in contributing to **ArcWeave**!

## Strict Clean-Room & Printer-Agnostic Policy

ArcWeave is dual-licensed under **`MIT OR Apache-2.0`** and intentionally avoids copyleft dependencies or vendor lock-in. Every contribution **must** follow these rules:

1. **No AGPL/GPL code or templates:** Do **not** copy or port code, machine config dumps, or start/end G-code templates from third-party slicers (such as Bambu Studio, OrcaSlicer, PrusaSlicer, or Cura) or other AGPL/GPL projects.
2. **Zero printer hardcoding:** Do **not** hardcode brand names or specific printer models into `arcweave-core` or `arcweave-formats`. Capabilities must be modeled generically via `MachineProfile` or extracted locally via `UniversalProfileImporter`.
3. **Keep `core`, `formats`, `adapter-wasm`, and `adapter-solidcraft*` WASI-free:** Never introduce filesystem, system-clock, or network I/O into those crates. File/network transports belong strictly in `adapter-cli` (Layer 5).

## Before Submitting a Pull Request

Ensure all local checks pass cleanly:

```sh
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo check -p arcweave-core -p arcweave-formats -p arcweave-wasm --target wasm32-unknown-unknown
cargo run -p arcweave-xtask -- build-solidcraft
```

If SolidCraft (`solidcraft-cli`) is installed locally, also verify both plugin packages:

```sh
solidcraft-cli plugin check plugins/arcweave
solidcraft-cli plugin check plugins/arcweave-export
solidcraft-cli plugin test plugins/arcweave --require-cases
solidcraft-cli plugin test plugins/arcweave-export --require-cases
```

## Licensing of Contributions

By submitting a pull request, you agree that your contributions are licensed under both the **MIT License** (`LICENSE-MIT`) and the **Apache License, Version 2.0** (`LICENSE-APACHE`).
