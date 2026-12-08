# ArcWeave Examples & 3D Previews

Ready-to-open **SolidCraft** design files, **CLI project specifications**, and **compact 3D strand preview meshes** (`.stl` / `.glb` / `.png`) demonstrating non-planar wave vases (`nonplanar-vase`) and interwoven free-strand lattice walls (`strand-wall`).

> [!WARNING]
> Example specs target generic presets (`generic-klipper`, `pla`). Always adapt coordinates, Z-offsets, temperatures, and print-head clearances to your own printer and inspect generated G-code in a previewer before printing (provided **"AS IS"**, use at your own risk).

| Non-Planar Wave Vase (`nonplanar-vase`) | Free-Strand Woven Lattice (`strand-wall`) |
| --- | --- |
| ![ArcWeave Non-Planar Wave Vase](preview/demo-wave-vase.png) | ![ArcWeave Free-Strand Lattice Wall](preview/demo-strand-wall.png) |

## Contents

### 1. SolidCraft Designs (`examples/solidcraft/`)
- **[`demo-wave-vase.sc`](solidcraft/demo-wave-vase.sc)** — Rounded-square CAD envelope (`VaseEnvelope`, `40 × 40 × 28 mm`), named XY sketch `Outline`, and a pre-saved `nonplanar-vase` configuration (`ARCWEAVE_SPEC_V1` hidden note).
- **[`demo-strand-wall.sc`](solidcraft/demo-strand-wall.sc)** — Octagonal CAD envelope (`StrandWallEnvelope`, radius `22 mm`, height `18 mm`), named XY sketch `Outline`, and a pre-saved `strand-wall` lattice configuration.
- **[`demo-strand-wall-preview.sc`](solidcraft/demo-strand-wall-preview.sc)** — Centered 3D extruded strand mesh (`ArcWeaveStrandWall`) imported directly into a SolidCraft scene so you can orbit and inspect the woven non-planar strands immediately without slicing first.

#### Quick Walkthrough in SolidCraft
1. Install both plugins in SolidCraft via **Preferences › Plugins › Install from URL…** (`Hainlein4711/arcweave-solidcraft` and `Hainlein4711/arcweave-export-solidcraft`) — or locally via **Install plugin…** using `dist/arcweave.zip` and `dist/arcweave-export.zip`.
2. Open any `.sc` file under `examples/solidcraft/` in SolidCraft.
3. Click **Export** and choose **`arcweave-export`** (`.gcode`, `.gcode3mf`, `.awstl`, or `.awglb`). With `use_saved_config` enabled (default), the exporter picks up the embedded `ARCWEAVE_SPEC_V1` preset automatically—or type `Outline` into `sketch_name` to project the design's 2D sketch contour instead.
4. Optionally run **ArcWeave › Configure** or **ArcWeave › Diagnostics** to tweak parameters (`use_design_dimensions`, `wave_amplitude_mm`, `twist_deg`, `fields_per_rev`) and run preflight collision/flow checks.

### 2. 3D Strand Previews (`examples/preview/`)
Generated directly from `ToolpathIR` (`radial_sides = 4` for compact meshes, 2× supersampled 960×720 software-rendered PNGs):
- [`demo-wave-vase.png`](preview/demo-wave-vase.png) / [`demo-wave-vase.stl`](preview/demo-wave-vase.stl) / [`demo-wave-vase.glb`](preview/demo-wave-vase.glb) — `nonplanar-vase` (2,822 segments, GLB includes `COLOR_0` volumetric-flow heatmap vertices)
- [`demo-strand-wall.png`](preview/demo-strand-wall.png) / [`demo-strand-wall.stl`](preview/demo-strand-wall.stl) / [`demo-strand-wall.glb`](preview/demo-strand-wall.glb) — `strand-wall` lattice (2,500 segments, GLB includes `COLOR_0` flow heatmap)

*(Any `.glb` file can also be dropped straight into standard WebGL / Three.js viewers or the upcoming ArcWeave website.)*

### 3. CLI Specifications (`examples/specs/`)
- [`nonplanar-vase.json`](specs/nonplanar-vase.json)
- [`strand-wall.json`](specs/strand-wall.json)

```sh
cargo run -p arcweave-cli -- generate --spec examples/specs/nonplanar-vase.json --machine-preset generic-klipper --material-preset pla --out vase.gcode.3mf
cargo run -p arcweave-cli -- generate --spec examples/specs/strand-wall.json --machine-preset generic-klipper --material-preset pla --out wall.gcode
```

## Regenerating All Examples
```sh
cargo run -p arcweave-xtask -- build-examples
```
*(If `solidcraft-cli` is present in `PATH`, `SOLIDCRAFT_CLI`, or `C:\Program Files\SolidCraft\solidcraft-cli.exe`, `build-examples` regenerates all `.sc` files automatically; otherwise it refreshes `specs/` and `preview/`.)*
