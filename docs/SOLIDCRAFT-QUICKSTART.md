# ArcWeave for SolidCraft: quick start

ArcWeave makes non-planar toolpaths in SolidCraft: a body's curved top can be printed as curved layers instead of a staircase, and vases can follow a wavy spiral. You get G-code directly from SolidCraft.

> [!WARNING]
> **Experimental, not yet tested on a printer.** Non-planar moves change X, Y and Z at once. With an unsuitable machine profile the nozzle or the print head can hit the part. Look at every toolpath before printing, watch the first print, and never leave it unattended. With the generic Klipper profile only top surfaces up to about 10–12° are printed curved; steeper areas stay planar.

## 1. Install both plugins

In SolidCraft open **Preferences › Plugins › Install from URL…** and install, one after the other:

- `Hainlein4711/arcweave-solidcraft` (ArcWeave: settings, checks, preview)
- `Hainlein4711/arcweave-export-solidcraft` (ArcWeave Exporter: G-code and 3MF)

Both show up in the ribbon group **ArcWeave**.

## 2. Pick a body and a generator

Model a closed body, or open one. Then run **ArcWeave › `configure`**:

- **Generator:** `Mesh Non-Planar Top` for a solid part with a curved top, `Mesh Spiral Vase` for a single-wall vase that follows the body, or one of the parametric vases and strand lattices, which need no body.
- **Body to Print:** the body's name as the browser shows it, e.g. `Body1`.
- **Machine Profile:** a built-in profile (`generic-klipper`, `generic-marlin`, `generic-rrf`, `generic-dual-corexy`) or your own profile, saved once with the plugin command `arcweave.save-machine-profile` (see the full guide).

The settings are saved in the design.

## 3. Check

**ArcWeave › `diagnostics`** reports collisions with the print head, flow and layer-time limits, overhangs, and how much of the top is printed curved (`mesh_nonplanar_share`).

## 4. Look at the toolpath in SolidCraft

**ArcWeave › `preview`** (in the release after 0.2.0) draws the toolpath into the design as a 3D sketch named **ArcWeave Preview**. Hide the body in the browser to see it.

![Whole toolpath of a domed part: orange base, blue walls, grey infill, pink curved top](images/vorschau-gesamt.jpg)

Colours: orange base and solid layers, blue walls, grey infill, pink curved (non-planar) top, green non-planar vase walls, cyan free strands, thin red travel moves (only with **Show Travel Moves**).

SolidCraft limits how much one plugin run may draw, so large parts show every n-th layer; layers with curved paths are kept first. Set **From Height** and **To Height** to see one height range in full:

![Only the layers above 20 mm: the curved top in pink, the planar rim at the steep edges in blue](images/vorschau-deckflaeche.jpg)

Run `preview` again after a change; it replaces the old sketch. **Remove Preview Only** deletes it.

## 5. Export and print

SolidCraft's export dialog offers the ArcWeave formats:

- **ArcWeave Non-Planar 3MF** (`.gcode3mf`): G-code in a 3MF container, for slicers and printers that take one.
- **ArcWeave Non-Planar G-code** (`.gcode`).
- Strand preview STL (`.awstl`) and flow heatmap GLB (`.awglb`) to inspect in other viewers.

Open the G-code in a G-code viewer before printing. If a check found an error, the export stops and names it.

## More

- Full German guide with all fields and finding codes: [SOLIDCRAFT-ANLEITUNG.md](SOLIDCRAFT-ANLEITUNG.md)
- Source, issues and releases: https://github.com/Hainlein4711/ArcWeave
