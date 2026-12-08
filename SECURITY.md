# Security Policy

## Reporting a Vulnerability

If you discover a security or safety vulnerability in ArcWeave (for example: G-code template injection, malformed `.gcode.3mf` / ZIP path-traversal issues, out-of-bounds memory access in `arcweave-ffi`, or preflight bypasses that could cause unsafe printer motion), please **do not open a public issue**.

Instead, report it privately via GitHub Security Advisories at `https://github.com/Hainlein4711/ArcWeave/security/advisories/new`. For general bugs, feature requests, or questions, please open a GitHub Issue.

## Security & Safety Scope

- **Preflight Validation:** `arcweave-core` validates finite coordinates, build-volume bounds, nozzle temperatures, and head-envelope clearances before emitting print files. Never rely on unverified external files without physical inspection on first print.
- **WASM Sandbox:** Core, format, and SolidCraft plugin crates are strictly WASI-free (`wasm32-unknown-unknown`) with no filesystem or network imports.
- **User-Imported Profiles:** `UniversalProfileImporter` processes untrusted `.gcode` / `.gcode.3mf` archives in memory with bounded container entry sizes and enforces placeholder substitution checks at export time.
