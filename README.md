# ArcWeave

**ArcWeave** ist eine druckerunabhängige, lizenzsaubere (**MIT OR Apache-2.0**) Engine für **non-planare 3D-Druck-Werkzeugbahnen** in Rust.

Statt ein 3D-Mesh ausschließlich in ebene Schichten zu zerlegen, beschreibt ArcWeave Bahnen direkt im dreidimensionalen Raum – Segment für Segment mit präziser Kontrolle über Querschnitt, Volumenfluss, Geschwindigkeit, Kühlung, Temperatur, Extruder (`tool_id`) und Druckkopf-Kollisionssicherheit.

## Leitprinzipien

- **100 % druckerunabhängig:** Keine fest verdrahteten Druckermodelle im Kern. Alle Maschinenfähigkeiten kommen aus generischen `MachineProfile`-Definitionen, Firmware-Dialekten (`marlin`, `klipper`, `rrf`, `gcode3mf`) und einem lizenzsauberen **Bring-Your-Own-Profile**-Importer.
- **Clean-Room-Architektur (`MIT OR Apache-2.0`):** Vollständig neu entwickelt ohne fremden AGPL-/GPL-Code oder gebündelte Slicer-Startcodes. Einseitig kompatibel mit Open-Source-Slicern (OrcaSlicer, PrusaSlicer, Cura), Klipper/Moonraker, SolidCraft sowie kommerziellen Anwendungen.
- **Core-First / Hexagonale Architektur:** Ein einziger I/O-freier Rust-Kern speist unterschiedliche Zielumgebungen:
  - **SolidCraft-Plugin** (WebAssembly Component nach `craft:plugin@0.2.0`)
  - **CLI & Post-Processing** (Standalone, Orca/Prusa Post-Processing, Klipper-Host)
  - **Browser & Desktop** (WebAssembly + Three.js, optional Tauri)
  - **Native Bindings** (C-ABI für C++-Slicer, `PyO3` für Python-Ökosysteme)

## Status

Phase 0 (Architektur & Datenverträge). Das Fundament ist definiert in:

- [Architektur- & MVP-Spezifikation](docs/ARCHITECTURE.md)
- [Schemas](schemas/):
  - [MachineProfile Schema](schemas/machine-profile.schema.json)
  - [MaterialProfile Schema](schemas/material-profile.schema.json)
  - [ProjectSpec Schema](schemas/project-spec.schema.json)
  - [ToolpathIR Schema](schemas/toolpath-ir.schema.json)

## Lizenz

Dual-lizenziert unter [MIT](LICENSE-MIT) oder [Apache-2.0](LICENSE-APACHE), nach deiner Wahl.
