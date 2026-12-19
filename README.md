# ArcWeave

[![License: MIT OR Apache-2.0](https://img.shields.io/badge/License-MIT%20OR%20Apache--2.0-blue.svg)](#license)
[![Language: Rust](https://img.shields.io/badge/Language-Rust-orange.svg)](#workspace-layout)
[![Status: v0.1 Experimental](https://img.shields.io/badge/Status-v0.1%20Experimental%20%28Early%20Release%29-yellow.svg)](#roadmap)
[![Live Preview: ArcWeave Studio](https://img.shields.io/badge/Live%20Preview-ArcWeave%20Studio-2ea44f.svg)](https://srv1320820.hstgr.cloud/arcweave/)
[![Ko-fi](https://img.shields.io/badge/Ko--fi-support-FF5E5B.svg?logo=ko-fi&logoColor=white)](https://ko-fi.com/hainlein)
[![Buy Me a Coffee](https://img.shields.io/badge/Buy%20Me%20a%20Coffee-support-FFDD00.svg?logo=buy-me-a-coffee&logoColor=black)](https://www.buymeacoffee.com/spookyger0)

**Printer-agnostic, non-planar 3D printing toolpath engine in Rust (`MIT OR Apache-2.0`). Built with a portable core for SolidCraft plugins, CLI & slicer post-processing, Klipper, and WebAssembly.**

> [!WARNING]
> **Early Release (`v0.1`, Experimental) — Safety & Hardware Disclaimer (Use at Your Own Risk):** ArcWeave is an early experimental release; generated non-planar and free-strand 3D toolpaths have not yet been broadly field-tested across printer kinematics and move X, Y, and Z simultaneously. Incorrect `MachineProfile` settings, print-head collision envelopes, Z-offsets, or start/end G-code can cause collisions with the print bed, printed geometry, or gantry. Built-in preflight checks are best-effort aids, not a safety guarantee. Always inspect generated G-code in a previewer, supervise dry runs and initial prints, and never leave a printer unattended. All software and generated outputs are provided **"AS IS"** without warranty of any kind (`MIT OR Apache-2.0`).

---

## Overview

Instead of slicing a 3D mesh strictly into flat horizontal layers, **ArcWeave** generates three-dimensional toolpaths directly—segment by segment—with explicit control over:

- **Cross-section & extrusion** (width, height, volumetric flow cap for 1.75 mm and 2.85 mm filaments)
- **Motion & timing** (per-segment speed, automatic layer-time slowdown, retract, wipe, Z-hop)
- **Thermal & cooling** (dynamic part/aux fan ramps, bridge & free-strand cooling, per-segment temperature)
- **Multi-extruder support** (`tool_id` built into the intermediate representation from day one)
- **Collision & preflight safety** (3D heightfield and customizable print-head collision envelopes)

ArcWeave is designed from the ground up as a **clean-room**, **printer-independent** engine: the core contains zero hardcoded printer models, zero third-party slicer start G-code, and zero filesystem/network I/O.

---

## Visual Previews

Rendered directly from ArcWeave's `ToolpathIR` (`cargo run -p arcweave-xtask -- build-examples`), colored by relative volumetric flow rate:

| Non-Planar Wave Vase (`nonplanar-vase`) | Free-Strand Woven Lattice (`strand-wall`) | Non-Planar Dome (`nonplanar-dome`) |
| --- | --- | --- |
| ![ArcWeave Non-Planar Wave Vase preview](examples/preview/demo-wave-vase.png) | ![ArcWeave Free-Strand Woven Wall preview](examples/preview/demo-strand-wall.png) | ![ArcWeave Non-Planar Dome preview](examples/preview/demo-nonplanar-dome.png) |
| Continuous spiral wave modulation ([`.sc`](examples/solidcraft/demo-wave-vase.sc) · [`.glb`](examples/preview/demo-wave-vase.glb) · [`spec`](examples/specs/nonplanar-vase.json)) | Open interwoven airborne lattice over planar base ([`.sc` preview](examples/solidcraft/demo-strand-wall-preview.sc) · [`.glb`](examples/preview/demo-strand-wall.glb) · [`spec`](examples/specs/strand-wall.json)) | Curved dome/lamp-shade shells with ripples ([`.glb`](examples/preview/demo-nonplanar-dome.glb) · [`spec`](examples/specs/nonplanar-dome.json)) |

---

## Design Principles

1. **100% Printer-Agnostic (Zero Printer Hardcoding)**
   No crate in the core knows specific printer brands or model names. Machines are described purely by capabilities in [`MachineProfile`](schemas/machine-profile.schema.json) (kinematics, build volume, extruder offsets, head collision envelope, motion limits, fan channels, and firmware dialect).
2. **Clean-Room & Permissively Licensed (`MIT OR Apache-2.0`)**
   Written cleanly from scratch without any copied AGPL/GPL code or bundled third-party slicer templates. Dual-licensing under `MIT OR Apache-2.0` ensures one-way compatibility with AGPL-3.0 / GPL-3.0 ecosystems (e.g., OrcaSlicer, PrusaSlicer, Klipper/Moonraker) as well as commercial or closed-source integration.
3. **Core-First / Hexagonal Architecture**
   All geometry, physics, safety, and format serialization live in pure, WASI-free, I/O-free Rust libraries operating solely on structs and byte buffers (`&[u8]` / `Vec<u8>`). Hosts (CAD plugins, CLI, browser WASM, desktop apps, C++/Python bindings) are thin, replaceable adapters.
4. **Bring-Your-Own-Profile**
   Rather than shipping proprietary or AGPL-licensed printer start/end G-code, ArcWeave pairs minimal built-in standard templates (Marlin, Klipper, RepRapFirmware) with a local **Universal Profile Importer** that extracts machine bounds, templates, and container metadata directly from a user's own `.gcode` or `.gcode.3mf` export.
5. **Safety & Diagnostics as First-Class Output**
   Every generation run outputs both a compact `ToolpathIR` and a parallel `DiagnosticReport` containing preflight findings and per-segment metrics (`volumetric_flow`, `speed`, `layer_time`, `overhang_deg`, `unsupported_span`, `collision_margin`).

---

## Architecture Overview

```text
┌────────────────────────────────────────────────────────────────────────────┐
│ LAYER 1: HOST ADAPTERS (thin shells, no slicing or physics logic)          │
│  • adapter-solidcraft  : WASM Component (craft:plugin@0.2.0: UI + Export)  │
│  • adapter-cli         : Native binary (standalone, post-proc., Klipper)   │
│  • adapter-wasm        : Browser WebAssembly bindings for Three.js UI      │
│  • adapter-ffi         : C-ABI library for C++ slicers (Orca/Prusa)        │
│  • bindings/python     : Zero-dependency Python ctypes bindings            │
│  • desktop     (opt.)  : Optional Tauri wrapper (same UI + native core)    │
└────────────────────────────────────┬───────────────────────────────────────┘
                                     │ ProjectSpec + MachineProfile + MaterialProfile
                                     ▼
┌────────────────────────────────────────────────────────────────────────────┐
│ LAYER 2: GEOMETRY & GENERATORS (pure Rust, no WASI, no I/O)                │
│  • Parametric non-planar generators (spiral/vase, sinus, vortex, strands)  │
│  • Generic calibration generators (strand, speed, temp, overhang, seam)    │
│  • External geometry: 2D/3D contours & guide curves (SolidCraft, SVG)      │
│  • Existing G-code ingestion for slicer post-processing                    │
└────────────────────────────────────┬───────────────────────────────────────┘
                                     │ ToolpathIR (printer-neutral, flat, multi-tool)
                                     ▼
┌────────────────────────────────────────────────────────────────────────────┐
│ LAYER 3: PHYSICS, PLANNING & SAFETY PIPELINE (pure Rust)                   │
│  • Extrusion physics (cross-section, 1.75 / 2.85 mm, volumetric flow cap)  │
│  • Automatic layer-time slowdown, cooling ramps, retract / wipe / Z-hop    │
│  • 3D heightfield + parametric/asymmetric head collision checking          │
│  • Preflight validator & per-segment diagnostics (for 3D heatmaps)         │
└────────────────────────────────────┬───────────────────────────────────────┘
                                     │ ValidatedToolpath + DiagnosticReport
                                     ▼
┌────────────────────────────────────────────────────────────────────────────┐
│ LAYER 4: DIALECTS, FORMATS & PROFILE IMPORTER (byte-based, clean-room)     │
│  • Universal Profile Importer (parses user .gcode / .gcode.3mf locally)    │
│  • Firmware dialects: Marlin, Klipper, RepRapFirmware, 3MF G-code packer   │
│  • Geometry exports: strand 3D mesh (STL / GLB), ToolpathIR JSON           │
└────────────────────────────────────┬───────────────────────────────────────┘
                                     │ Output bytes (.gcode / .gcode.3mf / .stl)
                                     ▼
┌────────────────────────────────────────────────────────────────────────────┐
│ LAYER 5: OPTIONAL TRANSPORT (strictly outside core & SolidCraft WASM)      │
│  • Local file output  • Moonraker REST API  • OctoPrint  • LAN upload      │
└────────────────────────────────────────────────────────────────────────────┘
```

---

## Target Integrations

| Target Ecosystem | Integration Path | Capabilities |
| --- | --- | --- |
| **SolidCraft** | `crates/adapter-solidcraft` + `adapter-solidcraft-export` (`craft:plugin@0.2.0`) | Declarative parameter panels (`ui@0.1`, `dialog@0.1`), `inspect.measure` & `sketch.inspect` contour extraction, hidden-note (`ARCWEAVE_SPEC_V1`) spec handoff to the exporter, project storage (`storage@0.1`), user profiles (`user-storage@0.1`), direct export (`formats@0.2`). |
| **Klipper / Moonraker** | `klipper` dialect + `adapter-cli` (static native binary) | Native `PRINT_START`/`PRINT_END`, `SET_VELOCITY_LIMIT`, `SET_PRESSURE_ADVANCE`, `EXCLUDE_OBJECT` support, plus zero-dependency LAN HTTP upload via `arcweave upload-moonraker`. |
| **OrcaSlicer / PrusaSlicer / Cura** | `.gcode.3mf` exchange, CLI post-processing, `adapter-ffi`, `bindings/python/arcweave.py` | Preserves `.gcode.3mf` container metadata & writes `Metadata/plate_1.gcode.md5`; includes CLI post-processing hook, C-ABI shared/static library (`arcweave.h`), and Python 3 `ctypes` bindings. |
| **Browser & Desktop** | `crates/adapter-wasm` + offline `Three.js` UI (optional Tauri app) | Zero-CDN interactive 3D toolpath viewer with segment scrubber and diagnostic heatmaps (flow, speed, layer time, overhang, collision margin). |

---

## Core Data Contracts (`schemas/`)

All adapters and engines communicate through versioned JSON Schema (Draft 2020-12) contracts:

| Contract | Schema | Purpose |
| --- | --- | --- |
| **MachineProfile** | [`schemas/machine-profile.schema.json`](schemas/machine-profile.schema.json) | Kinematics, coordinate origin, box/cylinder build volume, `1..N` extruders with collision envelopes, bed/chamber limits, fan channels, motion limits, firmware dialect, templates, and provenance. |
| **MaterialProfile** | [`schemas/material-profile.schema.json`](schemas/material-profile.schema.json) | Material family, density, temperature bounds, volumetric flow limit, minimum layer time, cooling curves, and free-strand solidification parameters. |
| **ProjectSpec** | [`schemas/project-spec.schema.json`](schemas/project-spec.schema.json) | Generator ID, parameter map, external 2D/3D contour or SVG path inputs, tool-to-material assignments, output target, and safety options. |
| **ToolpathIR** | [`schemas/toolpath-ir.schema.json`](schemas/toolpath-ir.schema.json) | Units, tool table, flat segment array (`tool_id`, coordinates, cross-section, speed, fans, temp, role, flags), and parallel `diagnostics` (`summary`, `findings`, `segment_metrics`). |

---

## Workspace Layout

```text
ArcWeave/
├── .github/workflows/          # CI (ci.yml) & multi-OS release (release.yml)
├── LICENSE-MIT
├── LICENSE-APACHE
├── NOTICE
├── README.md
├── CHANGELOG.md
├── CONTRIBUTING.md
├── SECURITY.md
├── Cargo.toml                  # Rust workspace manifest
├── schemas/                    # Versioned JSON Schemas (Draft 2020-12)
│   ├── machine-profile.schema.json
│   ├── material-profile.schema.json
│   ├── project-spec.schema.json
│   └── toolpath-ir.schema.json
├── crates/
│   ├── core/                   # ToolpathIR, generators, extrusion, slowdown, collision, safety
│   ├── formats/                # Universal profile importer, dialect writers, 3MF packer (+MD5), STL/GLB
│   ├── adapter-cli/                # Standalone CLI, slicer post-processing, Moonraker HTTP upload
│   ├── adapter-solidcraft-common/  # Shared SolidCraft helpers & bundled craft:plugin@0.2.0 WIT
│   ├── adapter-solidcraft/         # SolidCraft command-plugin (configure, diagnostics, profiles)
│   ├── adapter-solidcraft-export/  # SolidCraft exporter-plugin (.gcode, .gcode3mf, .awstl, .awglb)
│   ├── xtask/                      # Builds WASM components, zips & SolidCraft/preview examples
│   ├── adapter-wasm/               # Browser WebAssembly bindings (WASI-free wasm-bindgen)
│   └── adapter-ffi/                # C-ABI shared/static library & arcweave.h for C++ slicers
├── bindings/
│   └── python/arcweave.py          # Zero-dependency Python 3 ctypes wrapper for arcweave-ffi
├── deploy/
│   └── vps/                        # Static Docker + Nginx + Caddy templates for self-hosting
├── examples/                       # Ready-to-open SolidCraft .sc files, .stl/.glb/.png previews & specs
│   ├── README.md
│   ├── solidcraft/
│   ├── preview/
│   └── specs/
├── plugins/
│   ├── arcweave/                   # SolidCraft command plugin manifest & test cases
│   └── arcweave-export/            # SolidCraft exporter plugin manifest & test cases
├── ui/                             # Offline-first Vite + Three.js + WASM browser studio
└── docs/
    ├── ARCHITECTURE.md         # Full architecture specification & ADRs (German)
    ├── SOLIDCRAFT-ANLEITUNG.md # User guide for ArcWeave & ArcWeave Exporter in SolidCraft (German)
    └── WEB-AND-ECOSYSTEM.md      # Website, domain, schema hosting & distribution plan (German)
```

---

## Quickstart (CLI MVP)

Requires Rust 2024 toolchain (`cargo` / `rustc`). All core and format crates compile natively and for `wasm32-unknown-unknown` without WASI.

```sh
# Run unit tests across the workspace
cargo test --workspace

# List built-in generators and clean-room machine/material presets
cargo run -p arcweave-cli -- list-generators
cargo run -p arcweave-cli -- list-presets

# Generate a sample project specification
cargo run -p arcweave-cli -- sample-spec --generator nonplanar-vase --out spec.json

# Import a printer profile from your own .gcode or .gcode.3mf export
cargo run -p arcweave-cli -- import-profile --in my_slicer_export.gcode.3mf --out machine.json

# Generate G-code / .gcode.3mf / STL / flow-heatmap GLB with full preflight diagnostics
cargo run -p arcweave-cli -- generate --spec spec.json --machine machine.json --out out.gcode.3mf --report diagnostics.json

# Run as a slicer post-processing script (OrcaSlicer / PrusaSlicer / Cura)
cargo run -p arcweave-cli -- post-process --in sliced_part.gcode

# Upload directly to Klipper / Moonraker over LAN HTTP (optional --api-key / --start)
cargo run -p arcweave-cli -- upload-moonraker --host http://192.168.1.50:7125 --in out.gcode
```

### Quickstart (Python `ctypes` Bindings)

```sh
cargo build -p arcweave-ffi --release
python bindings/python/arcweave.py
```

### Quickstart (Browser Studio — 100 % Local WASM + Three.js)

**Live Test Preview:** Try ArcWeave Studio directly in your browser on **[GitHub Pages](https://hainlein4711.github.io/ArcWeave/)** or on the **[VPS mirror](https://srv1320820.hstgr.cloud/arcweave/)** *(100 % client-side WASM — zero server processing)*.

```sh
# 1. Build browser WebAssembly bindings (requires wasm-bindgen 0.2.129 matching Cargo.lock)
cargo run -p arcweave-xtask -- build-wasm

# 2. Run locally or build static ui/dist/ bundle
cd ui && npm install && npm run dev
```

The mesh generators (`mesh-vase`, `mesh-nonplanar-top` with `lines` or `concentric` top skin) and the new `nonplanar-dome` generator (3D curved dome/bowl/lamp-shade shells) also run in Studio and SolidCraft.

For self-hosting the static `ui/dist/` bundle on your own VPS (Docker + Nginx/Caddy) or deploying via GitHub Pages (`.github/workflows/pages.yml`), see [`deploy/vps/README.md`](deploy/vps/README.md). Configurable cross-project footer links (e.g. to sibling projects) live in [`ui/src/projects.ts`](ui/src/projects.ts).

---

## Quickstart (SolidCraft Plugins — Phase 2)

### 1-Click Install in SolidCraft (**Install from URL…**)

Open **Preferences › Plugins › Install from URL…** in SolidCraft and install both packages by pasting:

- **Command plugin (`arcweave`):** `Hainlein4711/arcweave-solidcraft` *(or `https://github.com/Hainlein4711/arcweave-solidcraft`)*
- **Exporter plugin (`arcweave-export`):** `Hainlein4711/arcweave-export-solidcraft` *(or `https://github.com/Hainlein4711/arcweave-export-solidcraft`)*

Both manifests declare their respective mirror repository in `updates.github`, so SolidCraft 0.49+ automatically offers in-app updates for new releases.

### Manual `.zip` Install or Local Build

Alternatively, download `arcweave-<version>.zip` and `arcweave-export-<version>.zip` from [GitHub Releases](https://github.com/Hainlein4711/ArcWeave/releases) (or build locally into `dist/arcweave.zip` and `dist/arcweave-export.zip`) and install both via **Preferences › Plugins › Install plugin…**:

```sh
# Build release wasm32 components and dist/arcweave.zip + dist/arcweave-export.zip
cargo run -p arcweave-xtask -- build-solidcraft

# Validate and run host test suites against SolidCraft CLI
solidcraft-cli plugin check plugins/arcweave
solidcraft-cli plugin check plugins/arcweave-export
solidcraft-cli plugin test plugins/arcweave --require-cases
solidcraft-cli plugin test plugins/arcweave-export --require-cases
```

To try ArcWeave immediately, open any ready-made scene in [`examples/solidcraft/`](examples/README.md) (`demo-wave-vase.sc`, `demo-strand-wall.sc`, or `demo-strand-wall-preview.sc` with embedded 3D strands), or inspect [`examples/preview/`](examples/preview/) and regenerate via `cargo run -p arcweave-xtask -- build-examples`.

New users: the [SolidCraft quick start](docs/SOLIDCRAFT-QUICKSTART.md) shows the five steps from body to G-code, including the toolpath preview in SolidCraft.

For a detailed German walkthrough (UI workflow, design-dimension derivation, generators, custom profile import, and SolidCraft chat/CLI troubleshooting), see [`docs/SOLIDCRAFT-ANLEITUNG.md`](docs/SOLIDCRAFT-ANLEITUNG.md).

---

## Roadmap

- [x] **Phase 0 — Architecture & Data Contracts:** Repository setup, dual license (`MIT OR Apache-2.0`), 5-layer hexagonal architecture, ADRs, and Draft 2020-12 JSON Schemas.
- [x] **Phase 1 — Core Foundation, Importer & CLI MVP:** Rust workspace (`core`, `formats`, `adapter-cli`), universal `.gcode`/`.gcode.3mf` profile importer with container metadata preservation, parametric `nonplanar-vase` & `strand-calib` generators, automatic volumetric flow cap & layer-time slowdown, 3D heightfield collision checking, `marlin` / `klipper` / `rrf` / `gcode3mf` output (with `Metadata/plate_1.gcode.md5`), and binary STL strand export.
- [x] **Phase 2 — SolidCraft Plugins (`adapter-solidcraft` + `adapter-solidcraft-export`):** Two WASI-free WebAssembly Component plugins targeting SolidCraft (`craft:plugin@0.2.0`): `arcweave` (`commands@0.2`, `.sc` `storage@0.1`, user-wide `user-storage@0.1`, `inspect.measure`, `sketch.inspect`) and `arcweave-export` (`formats@0.2` exporter slots for `.gcode`, `.gcode3mf`, `.awstl`, `.awglb`, reading saved `ARCWEAVE_SPEC_V1` hidden notes + sketch contours), verified with `solidcraft-cli plugin check` and `plugin test --require-cases`.
- [x] **Phase 3 — Advanced Non-Planar Modes & Slicer Ecosystem:** Open free-strand woven walls (`strand-wall`), multi-extruder jobs (`tool_id > 0`) with asymmetric head envelopes (`generic-dual-corexy`), SVG path contour import, flow-heatmap binary glTF 2.0 (`.glb`) export, slicer post-processing (`arcweave post-process`), direct LAN Moonraker upload (`arcweave upload-moonraker`), browser WASM bindings (`adapter-wasm`), C-ABI bindings (`adapter-ffi` + `arcweave.h`), zero-dependency Python 3 `ctypes` bindings (`bindings/python/arcweave.py`), and the standalone **ArcWeave Studio** Three.js web app (`ui/`) with VPS & GitHub Pages deployment setups.

---

## Documentation & Governance

- [Architecture & MVP Specification](docs/ARCHITECTURE.md) *(detailed technical specification, Rust traits, SolidCraft integration details, and ADRs — currently in German)*
- [SolidCraft User Guide](docs/SOLIDCRAFT-ANLEITUNG.md) *(German guide for configuring and exporting with the SolidCraft plugins)*
- [Browser Studio VPS Deployment Guide](deploy/vps/README.md) *(Docker / Nginx / Caddy self-hosting templates for `ui/dist/` — German)*
- [Website, Hosting & Ecosystem Linking](docs/WEB-AND-ECOSYSTEM.md) *(static site architecture, GitHub Pages vs. custom domain, schema registry, SolidCraft Workshop & crates.io distribution — currently in German)*
- [Examples, SolidCraft Scenes & 3D Previews](examples/README.md) *(ready-to-open `.sc` designs, `.stl` / `.glb` / `.png` strand previews, and CLI specs)*
- [Contributing Guide](CONTRIBUTING.md) · [Security Policy](SECURITY.md) · [Changelog](CHANGELOG.md) · [Third-Party Notice](NOTICE) · [CI Workflow](.github/workflows/ci.yml) · [Pages Workflow](.github/workflows/pages.yml)

## Support

ArcWeave is free and open-source (`MIT OR Apache-2.0`). If it saves you time or helps with your 3D printing projects, you can optionally support its development on [Ko-fi](https://ko-fi.com/hainlein) or [Buy Me a Coffee](https://www.buymeacoffee.com/spookyger0).

## License

Dual-licensed under either:

- **MIT License** ([LICENSE-MIT](LICENSE-MIT))
- **Apache License, Version 2.0** ([LICENSE-APACHE](LICENSE-APACHE))

at your option.
