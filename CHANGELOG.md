# Changelog

All notable changes to **ArcWeave** are documented in this file.

## [Unreleased]

## [0.4.5] - 2026-12-31

### Added
- Docked **ArcWeave Diagnostics** live panel (`ui@0.1` + `design@0.1`) in the SolidCraft plugin (`diagnostics-panel`), showing live preflight status, toolpath summary, bounds, and head-collision/flow findings, plus automatic updates after `configure` and `diagnostics`. Requires SolidCraft 0.70.0 or newer.

## [0.4.4] - 2026-12-29

### Fixed
- `HEAD_COLLISION` no longer depends on how the toolpath falls on the 1 mm collision grid. Clearances below 0.6 mm on the grid are now measured along the printed path itself. The export form's default vase was refused with a clearance of -0.08 mm where the path has +0.08 mm. The limit of -0.05 mm, the head envelopes and the unchecked zone around the nozzle tip are unchanged.
- Strand GLB export writes the file in one pass instead of collecting all vertices first, so it needs about the size of the file in memory. In SolidCraft the default vase ran into the plugin's 128 MiB limit. The files are unchanged.
- Strand STL export likewise writes straight into the file. In SolidCraft a 150 mm vase ran into the same limit. The files are unchanged.

## [0.4.3] - 2026-12-21

### Changed
- Refreshed SolidCraft Workshop listings, cover cards, and README requirements for `arcweave` and `arcweave-export` (no functional change).

## [0.4.2] - 2026-12-20

### Changed
- SolidCraft plugin `arcweave`: `save-machine-profile` now sits in the ArcWeave ribbon drop-down as **Save machine profile** instead of taking a button of its own labelled with its raw name, which also leaves room in the Model tab's Plugins group for other plugins' buttons.
- Version 0.4.2 for the workspace crates and both SolidCraft plugins; `arcweave-export` has no functional change.

## [0.4.1] - 2026-12-19

### Changed
- SolidCraft plugin `arcweave`: the replies of `configure`, `diagnostics` and `preview` carry `next_step` (`plugin`, `url`, `message`) naming the companion plugin ArcWeave Exporter, so scripts and agents that never see the log learn that G-code and 3MF export need it. `diagnostics` now writes the same hint to the log, as `configure` and `preview` already did.
- Version 0.4.1 for the workspace crates and both SolidCraft plugins; `arcweave-export` has no functional change.

## [0.3.1] - 2026-12-16

### Changed
- SolidCraft plugins (`arcweave`, `arcweave-export`): clearer companion plugin cross-linking in plugin descriptions, `configure` / `preview` log next-step hints pointing to `File › Export` and ArcWeave Exporter, and Workshop listings.
- Verified both SolidCraft plugins against SolidCraft `0.66.0`.

## [0.3.0] - 2026-12-12

> **Not yet tested on a printer.** Like the mesh generators in 0.2.0, the brim has passed the automated tests but has not been printed yet. Check the preview and the preflight findings before printing.

### Added
- `mesh-vase` and `mesh-nonplanar-top`: optional brim (`brim_width_mm`, 0 = off). Concentric rings around the first layer's outer outline, printed outside-in at half speed with role `skirt`, in the same layer as the body. Form field in both SolidCraft plugins, German label in ArcWeave Studio. The Studio viewer and the SolidCraft preview draw it light grey.
- `arcweave.preview` (command plugin, ribbon group ArcWeave): draws the generated toolpath into the open design as coloured 3D brush strokes in one 3D sketch, `ArcWeave Preview`, placed on the body for the mesh generators. A new run replaces the old sketch; `remove_only` deletes it. Fields `max_points`, `z_from_mm`, `z_to_mm`, `show_infill`, `show_travel`. To stay within SolidCraft's 256 host calls per run and 500 points per stroke it simplifies the paths (up to 0.1 mm) and then shows every n-th layer, keeping layers with non-planar paths first. The plugin now also requests `document.inspect`, `timeline.delete`, `sketch.create3d`, `sketch.brush_3d` and `sketch.finish`.

### Changed
- Version 0.3.0 for the workspace crates, both SolidCraft plugins and ArcWeave Studio.

### Documentation
- `docs/SOLIDCRAFT-QUICKSTART.md`: short English guide with example pictures for users who find ArcWeave in a plugin directory.
- `docs/SOLIDCRAFT-ANLEITUNG.md`: toolpath preview in SolidCraft.

## [0.2.0] - 2026-12-10

> **Not yet tested on a printer.** The mesh generators (`mesh-vase`, `mesh-nonplanar-top`) have passed the automated tests and live runs in SolidCraft, but no part has been printed with them yet. With the generic Klipper machine profile the head envelope only allows top-skin slopes of roughly 10-12°; steeper areas stay planar. Check the preview and the preflight findings before printing.

### Added
- `mesh-nonplanar-top` generator: solid print of any closed SolidCraft body (walls, solid and sparse infill per planar layer) whose top skin follows the body's top surface where the slope and the head envelope allow. The lowest skin layer varies its bead height to fill the planar staircase. New form fields `wall_count`, `top_layers`, `infill_percent`, `max_top_slope_deg`; new segment roles `infill` and `non_planar_top`. The edge of the non-planar zone is smoothed (rounded opening and a small closing) instead of following the 0.4 mm grid.
- `mesh-vase` generator: continuous spiral along the outer skin of any closed SolidCraft body, read via `model.mesh` (form fields `mesh_body`, `mesh_tolerance_mm`, `point_spacing_mm`). Plugins request `model.mesh` and a fuel limit of 1e11.
- `arcweave-core`: `mesh` (planar sections of triangle meshes) and `geom2d` (Boolean operations, insets, hatching, iso-contours) modules. New dependency `i_overlay` (MIT OR Apache-2.0).
- `arcweave-core`: `NOZZLE_FLANK_SLOPE` preflight warning when extrusion segments are steeper than the nozzle flank allows (`90° − cone_half_angle_deg`, or the lowest `LayeredPolygon` slice along the travel direction). Reported once with count and worst slope; disabled together with `safety.collision_check`.
- `arcweave-core`: `HEAD_COLLISION` now also samples travel moves every 2 mm, so a travel that sweeps across printed material is caught even when both end points are clear.
- ArcWeave Studio: STL import (binary and ASCII) for the mesh generators, with German labels for their fields. New WASM binding `import_stl_mesh_json` and `TriMesh::from_stl` in `arcweave-core`.
- CI: SolidCraft plugin check/test now runs as a matrix against SolidCraft 0.58.0 and 0.59.0.

### Changed
- Profile importer: Bambu Studio / OrcaSlicer reference files are split on their machine start/end markers, absolute end-Z moves are parked safely, and slicer ballast (config block, comment-only lines, trailing comments) is stripped so real start blocks fit the 48 KiB plugin budget.
- Version 0.2.0 for the workspace crates, both SolidCraft plugins and ArcWeave Studio.
- `HEAD_COLLISION` check skips material at most 0.02 mm above the nozzle tip and keeps per-block height maxima; 3-4x faster with the same findings.

### Documentation
- `docs/SOLIDCRAFT-ANLEITUNG.md`: printing your own bodies with `mesh-vase` and `mesh-nonplanar-top`.
- `docs/SOLIDCRAFT-ANLEITUNG.md`: new section on all finding codes with remedies, known limits of the checks, and example preview images.

## [0.1.0] - 2026-12-08

### Added
- **Phase 0 — Architecture & Schemas:** Printer-agnostic 5-layer hexagonal design (`docs/ARCHITECTURE.md`), dual license (`MIT OR Apache-2.0`), website/ecosystem plan (`docs/WEB-AND-ECOSYSTEM.md`), and Draft 2020-12 JSON Schemas (`schemas/*.schema.json`).
- **Phase 1 — Core, Formats & CLI MVP:**
  - `arcweave-core`: `ToolpathIR`, `nonplanar-vase` & `strand-calib` generators, volumetric flow throttling, automatic layer-time slowdown, 3D `HeightField` collision checks (`ConeCylinder` & `LayeredPolygon`), clean-room machine/material presets.
  - `arcweave-formats`: pure-Rust ZIP reader/writer, `UniversalProfileImporter` for `.gcode`/`.gcode.3mf`, `marlin`/`klipper`/`rrf`/`gcode3mf` dialect writers, `Gcode3mfPacker`, and binary `StlMeshExporter`.
  - `arcweave-cli`: `list-generators`, `list-presets`, `sample-spec`, `import-profile`, `generate`.
- **Phase 2 — SolidCraft Plugins (`craft:plugin@0.2.0`):**
  - `arcweave` command plugin (`configure`, `diagnostics`, `save-machine-profile`) with `.sc` design storage (`storage@0.1`), user-wide profiles (`user-storage@0.1`), and `inspect.measure` dimension derivation.
  - `arcweave-export` exporter plugin (`gcode`, `gcode3mf`, `strand-stl`, `strand-glb`).
  - `arcweave-xtask`: `build-solidcraft` WASM Component encoder & `<id>.zip` packager (`arcweave.zip`, `arcweave-export.zip`) with `updates.github` auto-update manifest support.
- **Phase 3 — Ecosystem & Polish:**
  - `hybrid-vessel` generator (closed non-planar base transitioning into an open free-strand lattice crown with reinforcing top rim rings), horizontal cross-section presets (`circle`, `squircle`, `polygon`, `flower`, `oval`), `nonplanar_start_z_mm`, `flat_top_rim`, and summarized unsupported-span preflight warnings.
  - `strand-wall` free-strand lattice generator with solidification pacing & unsupported-span warnings.
  - Multi-extruder support (`tool_id > 0`) with `generic-dual-corexy` asymmetric head envelopes.
  - Pure-Rust SVG path `d` outline parser (`svg.rs`), binary glTF 2.0 heatmap exporter (`GlbMeshExporter`), slicer `post-process` mode, browser WASM bindings (`arcweave-wasm`), C-ABI library + `arcweave.h` (`arcweave-ffi`), Python `ctypes` wrapper (`bindings/python/arcweave.py`), Moonraker CLI upload (`upload-moonraker`), 3MF metadata/MD5 preservation, and SolidCraft `storage.get` / `sketch.inspect` coupling.
  - **ArcWeave Studio (`ui/`):** Offline-first Vite + Three.js + WebAssembly browser studio with interactive 3D toolpath playback (speed control, layer stepping, click-to-pause), localized DE/EN UI with hover tooltips, `xtask build-wasm`, GitHub Pages workflow (`.github/workflows/pages.yml`), and Docker/Nginx/Caddy VPS self-hosting templates (`deploy/vps/`).
  - **Examples, Previews & Safety Disclaimers:** Pure-Rust 3D preview renderer (`xtask build-examples`), ready-to-open SolidCraft `.sc` scenes, `.stl`/`.glb`/`.png` strand previews, and explicit hardware-safety / use-at-your-own-risk disclaimers across docs, CLI, G-code headers, SolidCraft plugins, and Studio.
