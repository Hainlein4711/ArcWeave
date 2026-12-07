# ArcWeave – Architektur- & MVP-Spezifikation

Stand: 2026-12-07 · Phase 0 (Grundarchitektur & Datenverträge) · Lizenz: `MIT OR Apache-2.0`

---

## 1. Vision & Leitprinzipien

**ArcWeave** ist eine **druckerunabhängige, modulare Engine für non-planare 3D-Druck-Werkzeugbahnen** in Rust. Sie erzeugt aus parametrischen Modellen, freien Kurven/Konturen oder bestehenden CAD-Geometrien dreidimensionale, kontinuierliche oder mehrteilige Werkzeugbahnen mit segmentgenauer Steuerung von Querschnitt, Volumenfluss, Geschwindigkeit, Kühlung, Temperatur und Extruder (`tool_id`).

### Verbindliche Leitprinzipien

1. **100 % druckerunabhängig (Zero Printer Hardcoding):**
   Kein Crate im Kern kennt konkrete Druckernamen oder Herstellermarken. Maschinen verhalten sich ausschließlich über ihre deklarierten Fähigkeiten im `MachineProfile` (Kinematik, Bauraum, Extruder-Offsets, Druckkopf-Hüllkurve, Motion-Limits, Firmware-Dialekt und Lebenszyklus-Templates).
2. **Clean-Room & Dual-License (`MIT OR Apache-2.0`):**
   Der gesamte Code entsteht als eigenständige Neuentwicklung ohne Übernahme fremden AGPL-/GPL-Codes und ohne gebündelte Slicer-Startcodes (z. B. aus OrcaSlicer oder anderen Slicern). Durch `MIT OR Apache-2.0` ist ArcWeave einseitig kompatibel mit AGPL-3.0/GPL-3.0-Ökosystemen (OrcaSlicer, PrusaSlicer, Klipper/Moonraker) und zugleich frei in kommerziellen, geschlossenen oder SaaS-Produkten einsetzbar.
3. **Core-First / Hexagonale Architektur:**
   Die gesamte Geometrie-, Physik-, Sicherheits- und Formatlogik lebt in I/O-freien Rust-Bibliotheken (`core`, `formats`). Sämtliche Oberflächen, CAD-Plugins, Slicer-Anbindungen, Browser-UIs und Drucker-Transporte sind dünne, austauschbare Adapter.
4. **Sicherheit & Diagnose als Erstklass-Output:**
   Jeder Lauf liefert neben der Bahn (`ToolpathIR`) einen strukturierten `DiagnosticReport` mit segmentgenauen Messwerten und Preflight-Prüfungen (Bauraum, Volumenstrom, Schichtzeit, Kollision, freie Stranglänge).

---

## 2. 5-Schichten-Architektur

```text
┌────────────────────────────────────────────────────────────────────────────┐
│ SCHICHT 1: HOST-ADAPTER (dünne Hüllen, kein Slicer-/Physik-Code)           │
│  • adapter-solidcraft  : WASM Component (craft:plugin@0.2.0: UI, Export)   │
│  • adapter-cli         : Native Binary (Standalone, Post-Proc., Klipper)   │
│  • adapter-wasm        : Browser-WASM-Bindings für Three.js-Vorschau       │
│  • adapter-ffi (Ph. 3) : C-ABI-Header für C++-Slicer (Orca/Prusa)          │
│  • adapter-py  (Ph. 3) : Python-Wheel via PyO3 (Cura, Moonraker, Scripts)  │
│  • desktop     (Ph. 2+) : Optional Tauri-App (selbe UI + nativer Core)     │
└────────────────────────────────────┬───────────────────────────────────────┘
                                     │ ProjectSpec + MachineProfile + MaterialProfile
                                     ▼
┌────────────────────────────────────────────────────────────────────────────┐
│ SCHICHT 2: GEOMETRIE- & DESIGN-SCHICHT (pure Rust, no WASI, no I/O)        │
│  • Parametrische Generatoren (Spirale/Vase, Sinus, Vortex, freie Stränge)  │
│  • Generische Kalibrier-Generatoren (Strang, Tempo, Temp, Überhang, Naht)  │
│  • Externe Geometrie: 2D/3D-Konturen & Kurven (SolidCraft-Skizzen, SVG)    │
│  • Später (Phase 3): Basis-G-Code-Ingestion für Slicer-Post-Processing     │
└────────────────────────────────────┬───────────────────────────────────────┘
                                     │ ToolpathIR (druckerneutral, flach, Multi-Tool)
                                     ▼
┌────────────────────────────────────────────────────────────────────────────┐
│ SCHICHT 3: PROZESS-, PHYSIK- & SICHERHEITS-PIPELINE (pure Rust)            │
│  • Extrusionsmodell (Rechteck-/Stadion-Querschnitt, 1,75 / 2,85 mm, E-Calc)│
│  • Volumenfluss-Cap: min(Extruder-Limit, Material-Limit) mit Auto-Drossel  │
│  • Zeit- & Kühlungsplanung: Auto-Layer-Time-Slowdown, Bridge-/Freistrang-  │
│    Lüfterrampen, Retract/Wipe/Z-Hop                                        │
│  • 3D-Höhenfeld + generisches/asymmetrisches Druckkopf-Kollisionsmodell    │
│  • Preflight-Validator + Per-Segment-Diagnose (Heatmap-Metriken & Warnungen)│
└────────────────────────────────────┬───────────────────────────────────────┘
                                     │ ValidatedToolpath + DiagnosticReport
                                     ▼
┌────────────────────────────────────────────────────────────────────────────┐
│ SCHICHT 4: DIALEKT-, FORMAT- & PROFIL-SCHICHT (lizenzsauber, byte-basiert) │
│  • Universal-Profil-Importer ("Bring-Your-Own-Profile"):                   │
│    parst User-.gcode / .gcode.3mf → extrahiert Start/End/Layer/Bauraum     │
│  • Firmware-Dialekte: [Generic/Marlin] [Klipper] [RepRapFirmware] [3MF-GC] │
│  • Geometrie-Exporte: [STL/GLB Strang-Mesh] [ToolpathIR JSON]              │
└────────────────────────────────────┬───────────────────────────────────────┘
                                     │ Bytes (.gcode / .gcode.3mf / .stl / .glb)
                                     ▼
┌────────────────────────────────────────────────────────────────────────────┐
│ SCHICHT 5: OPTIONALER TRANSPORT (strikt außerhalb Core & SolidCraft-WASM)  │
│  • Lokale Dateiablage  • Moonraker HTTP-API  • OctoPrint  • FTPS/LAN       │
└────────────────────────────────────────────────────────────────────────────┘
```

---

## 3. Strikte Core-Designregeln

Diese Regeln gelten verbindlich für `crates/core` und `crates/formats`, damit alle Adapter – insbesondere SolidCrafts `craft-plugin-wasm`-Sandbox und Browser-WASM – reibungslos funktionieren:

1. **Kein WASI, kein Dateisystem, kein Netzwerk im Core:**
   - Alle Parser, Importer, Generatoren und Exporter arbeiten ausschließlich auf In-Memory-Datenstrukturen und Byte-Slices (`&[u8]`, `Vec<u8>`).
   - Datei-Pfade, HTTP-Clients (Moonraker/OctoPrint) oder LAN-Protokolle gehören ausschließlich in Schicht 5 (`adapter-cli` oder `desktop`).
2. **Speicher- & Fuel-sparsames `ToolpathIR`:**
   - Wasmtime-Hosts begrenzen Rechen-Fuel und Speicher pro Aufruf.
   - Statt tief verschachtelter JSON-Bäume pro Punkt verwendet `ToolpathIR` im Speicher kompakte, flache Vektoren (`Vec<Segment>` mit `f32`/`u16`/`u8`-Feldern und string-internierten Rollen/Warnungen), sodass auch Bahnen mit **150.000+ Segmenten** deterministisch und schnell verarbeitet werden.
3. **Multi-Extruder (`tool_id`) ab Tag 1:**
   - Jedes Segment trägt eine `tool_id` (`u8`, Standard `0`). Dual-Extruder-, IDEX- und Toolchanger-Setups (z. B. linke/rechte Düse mit unterschiedlichem Durchmesser oder Tool-Offset) erfordern damit später keinen Umbau des IR.
4. **Deklarative Parameter-Schemas als Single Source of Truth:**
   - Jeder Generator beschreibt seine Parameter über ein einheitliches Schema (Typ, Einheit, Min/Max, Schrittweite, Default, Sichtbarkeits-Bedingung, Gruppe).
   - Daraus erzeugen `adapter-solidcraft` (`ui@0.1` / `dialog@0.1`), `adapter-cli` und das optionale Web-UI ihre Formulare automatisch ohne doppelte Logik.
5. **Determinismus & Reproduzierbarkeit:**
   - Keine zufälligen Seeds, keine Systemuhr im Core-Rechenpfad. Gleiche Eingaben (`ProjectSpec` + `MachineProfile` + `MaterialProfile`) liefern bitgenau denselben `ToolpathIR` und denselben Output.

---

## 4. Kern-Datenverträge & geplante Rust-Traits

Die vier versionierten JSON-Schemas liegen unter [`../schemas/`](../schemas/):

| Schema | Datei | Aufgabe |
| --- | --- | --- |
| **MachineProfile** | [`machine-profile.schema.json`](../schemas/machine-profile.schema.json) | Kinematik, Ursprung, Bauraum (Box/Zylinder), Extruder-Array (`1..N`) inkl. Kopf-Hüllprofil, Thermik, Lüfterkanäle, Motion-Limits, Dialekt, Templates, Herkunft |
| **MaterialProfile** | [`material-profile.schema.json`](../schemas/material-profile.schema.json) | Materialfamilie, Dichte, Temperaturbereiche, Max-Volumenfluss, min. Schichtzeit, Kühlkurve, Freistrang-Erstarrungsparameter |
| **ProjectSpec** | [`project-spec.schema.json`](../schemas/project-spec.schema.json) | Generator-ID + Parameter, optionale externe 2D/3D-Konturen/SVG-Pfade, Tool-zu-Material-Mapping, Zielformat, Sicherheitsoptionen |
| **ToolpathIR** | [`toolpath-ir.schema.json`](../schemas/toolpath-ir.schema.json) | Einheiten, Tool-Tabelle, kompakte Segmentliste (Bewegung/Extrusion/Verweilzeit/Toolwechsel) + per-Segment-Diagnose & Preflight-Bericht |

### Geplante Rust-Traits im Core (`crates/core` & `crates/formats`)

```rust
/// Beschreibt einen parametrisierbaren Bahngenerator (Schicht 2).
pub trait PathGenerator: Send + Sync {
    fn id(&self) -> &'static str;
    fn metadata(&self) -> GeneratorMetadata;
    fn parameter_schema(&self) -> ParameterSchema;
    fn generate(
        &self,
        spec: &ProjectSpec,
        machine: &MachineProfile,
        materials: &[MaterialProfile],
    ) -> Result<ToolpathIR, CoreError>;
}

/// Parst benutzereigene G-Code- oder .gcode.3mf-Dateien zu einem MachineProfile-Entwurf (Schicht 4).
pub trait ProfileImporter: Send + Sync {
    fn can_import(&self, filename: &str, bytes: &[u8]) -> bool;
    fn import_profile(&self, bytes: &[u8]) -> Result<ImportedProfile, FormatError>;
}

/// Serialisiert validiertes ToolpathIR in einen Firmware-G-Code-Dialekt (Schicht 4).
pub trait DialectWriter: Send + Sync {
    fn dialect(&self) -> FirmwareDialect;
    fn write_gcode(
        &self,
        toolpath: &ValidatedToolpath,
        machine: &MachineProfile,
        materials: &[MaterialProfile],
    ) -> Result<Vec<u8>, FormatError>;
}

/// Verpackt G-Code + Metadaten/Vorschau in Containerformate wie .gcode.3mf (Schicht 4).
pub trait ContainerPacker: Send + Sync {
    fn format_id(&self) -> &'static str;
    fn pack(
        &self,
        gcode: &[u8],
        toolpath: &ValidatedToolpath,
        machine: &MachineProfile,
    ) -> Result<Vec<u8>, FormatError>;
}

/// Erzeugt aus ToolpathIR ein 3D-Strang-Mesh (z. B. STL oder GLB) für CAD/Vorschau.
pub trait MeshExporter: Send + Sync {
    fn export_mesh(
        &self,
        toolpath: &ToolpathIR,
        options: &MeshExportOptions,
    ) -> Result<Vec<u8>, FormatError>;
}
```

---

## 5. Lizenzsauberes „Bring-Your-Own-Profile“-Konzept

Um jede Lizenzinfektion durch fremde Slicer-Vorlagen (AGPL-3.0) auszuschließen **und** gleichzeitig beliebige Drucker ohne Wartungsaufwand zu unterstützen, verfolgt ArcWeave eine zweigleisige Profilstrategie:

1. **Mitgelieferte Minimal-Templates (`provenance: "builtin-minimal"`):**
   - Selbst geschriebene, kurze Standard-Hooks für **Generic Marlin**, **Generic Klipper** (`PRINT_START`/`PRINT_END`) und **Generic RepRapFirmware**.
   - Enthalten keine herstellerspezifischen Slicer-Sequenzen.
2. **Universal-Profil-Importer (`provenance: "user-imported"`):**
   - Der Nutzer exportiert einmalig eine kleine Referenzdatei (`.gcode` oder `.gcode.3mf`) aus seinem gewohnten Slicer (OrcaSlicer, PrusaSlicer, Cura, Bambu Studio, Klipper-Makros).
   - Der Importer extrahiert rein lokal im Speicher:
     - **Bauraum & Koordinatenursprung** (aus Kommentaren, `CONFIG_BLOCK` / 3MF-Metadaten oder Bewegungs-Bounds),
     - **Extruder-Anzahl, Düsendurchmesser & Filamentdurchmesser**,
     - **Start-, Layer-Change-, Tool-Change- und End-Sequenzen**,
     - **Optionale 3MF-Container-Hülle** (ohne fremden Modellinhalt, nur Struktur/Metadaten-Gerüst für `.gcode.3mf`-Reimport).
   - Konkrete Zahlenwerte in den Lebenszyklus-Sequenzen werden durch typsichere Platzhalter ersetzt (`{{nozzle_temp}}`, `{{bed_temp}}`, `{{chamber_temp}}`, `{{print_max_z}}`, `{{layer_count}}`, `{{tool_id}}`).
   - **Sicherheitsprüfung beim Import & Export:** Übrig gebliebene Platzhalter, fehlende Temperatur-/Parkbefehle oder End-G-Codes, die unter die höchste gedruckte Z-Koordinate fahren, werden vom Preflight-Validator hart blockiert.

---

## 6. Host-Integrationen im Detail

### 6.1 SolidCraft (`crates/adapter-solidcraft`) – erster nativer CAD-Host
SolidCraft bietet über `craft:plugin@0.2.0` eine reine WebAssembly-Component-Schnittstelle (`WIT`) mit strikter Sandbox (kein Netzwerk, kein WASI). ArcWeave nutzt folgende Capabilities:

- **`commands@0.2`:** Registriert Kommandos wie `arcweave.generate`, `arcweave.validate`, `arcweave.import_profile` und liest über Host-Kommandos selektierte Skizzen/Konturen/Körpermaße aus dem offenen SolidCraft-Design.
- **`ui@0.1` + `dialog@0.1`:** Baut das Parameter-Panel und den Profil-Dialog deklarativ aus dem Core-`ParameterSchema` auf (inkl. Diagnose-Zusammenfassung und Statusrollen `ok` / `warn` / `danger`).
- **`storage@0.1`:** Speichert die `ProjectSpec` (`data.json`) und ggf. gecachte Ergebnis-Metadaten direkt im SolidCraft-Designcontainer (`plugins/arcweave/`), vollständig integriert in Undo/Redo.
- **`user-storage@0.1`:** Persistiert die vom Nutzer importierten `MachineProfile`- und `MaterialProfile`-JSONs über alle `.sc`-Designs hinweg. (Beachte: 1-MiB-Limit pro Aufruf beim Lesen/Schreiben von Dokumenten/Blobs → Profil- und Template-Blobs bei Bedarf sauber chunken oder kompakt halten.)
- **`design@0.1`:** Abonniert `design.changed`, um bei Änderungen an der CAD-Referenzskizze die non-planare Bahn und Sicherheitsbewertung automatisch neu zu berechnen.
- **`formats@0.2` (`exporter-plugin`):** Stellt einen direkten Export-Slot (*Non-Planar `.gcode` / `.gcode.3mf` / Strang-`.stl`*) bereit.
- **`screen@0.1` (optional ab Phase 2/3):** Rendert bei Bedarf eine leichte Werkzeugbahn-/Querschnittsvorschau direkt im SolidCraft-Panel.

### 6.2 Klipper & Moonraker
- **Dialekt-Unterstützung:** Eigener `klipper`-Writer mit Unterstützung für `PRINT_START`/`PRINT_END` (Übergabe von `EXTRUDER_TEMP`, `BED_TEMP`, `CHAMBER_TEMP`), `SET_VELOCITY_LIMIT`, `SET_PRESSURE_ADVANCE`, `EXCLUDE_OBJECT_DEFINE` und sauberem Arc/Linear-Output.
- **Ausführung:** `adapter-cli` läuft direkt als schlanke statische Binary (auch auf Raspberry Pi / Linux-ARM) und kann in Phase 3 optional direkt an die Moonraker-REST-API hochladen.

### 6.3 OrcaSlicer, PrusaSlicer & Cura
- **Stufe 1 (sofort):** Austausch über `.gcode.3mf` bzw. `.gcode` mit den vom Nutzer importierten Slicer-Profilen.
- **Stufe 2 (Phase 2/3):** `adapter-cli` als Slicer-**Post-Processing-Skript** (Slicer übergibt Pfad zur temporären G-Code-Datei; ArcWeave prüft, reichert an oder ersetzt definierte Bereiche non-planar).
- **Stufe 3 (Phase 3):** Dank `MIT OR Apache-2.0` und `crates/adapter-ffi` (`C-ABI` via `cbindgen`) bzw. `crates/adapter-py` (`PyO3`) technisch und rechtlich direkt in C++-Slicer (Orca/Prusa) oder Python-Plugins (Cura) einbettbar.

### 6.4 Browser-UI & Desktop-App (`adapter-wasm` + `ui/`)
- **Browser-App:** `crates/adapter-wasm` kompiliert den gesamten Core + Formats ins WebAssembly. Die Oberfläche (`TypeScript` + `Three.js`) wird zu 100 % lokal gebündelt (kein externes CDN) und bietet eine interaktive **3D-Diagnose-Vorschau**:
  - Segment-/Fortschritts-Slider mit animiertem Werkzeugkopf,
  - Farbcodierung nach `volumetric_flow`, `speed`, `layer_time`, `overhang_deg`, `unsupported_span` und `collision_margin`.
- **Desktop-App (optional mit Tauri):** Dieselbe `ui/`-Oberfläche gekoppelt an den nativen Rust-Core – hebt die Browser-Grenzen auf (direkter LAN-Upload an Drucker/Moonraker, lokale Projektordner).

---

## 7. Geplante Workspace-Struktur

```text
ArcWeave/
├── LICENSE-MIT
├── LICENSE-APACHE
├── README.md
├── Cargo.toml                  # Workspace-Manifest (ab Phase 1)
├── schemas/                    # Versionierte JSON-Schemas (Phase 0)
│   ├── machine-profile.schema.json
│   ├── material-profile.schema.json
│   ├── project-spec.schema.json
│   └── toolpath-ir.schema.json
├── crates/
│   ├── core/                   # ToolpathIR, Generatoren, Extrusion, Slowdown, Kollision, Safety
│   ├── formats/                # Universal-Importer, Dialekt-Writer, 3MF-Packer, STL/GLB-Mesh
│   ├── adapter-cli/            # Standalone-CLI, Post-Processing, optionaler Upload
│   ├── adapter-solidcraft/     # SolidCraft WIT-Component (craft:plugin@0.2.0)
│   ├── adapter-wasm/           # Browser-WASM-API (Phase 2)
│   ├── adapter-ffi/            # C-ABI-Bibliothek für C++-Slicer (Phase 3)
│   └── adapter-py/             # Python-Bindings via PyO3 (Phase 3)
├── ui/                         # Offline Three.js Diagnose- & Parameter-UI (Phase 2)
└── docs/
    └── ARCHITECTURE.md         # Dieses Dokument
```

---

## 8. Architektur-Entscheidungen (ADRs)

### ADR-001: Rust-Core mit Hexagonaler Adapter-Architektur
- **Entscheidung:** Der Rechen- und Formatkern entsteht in reinem, I/O-freiem Rust (`crates/core`, `crates/formats`).
- **Begründung:** Ein einziges Codebase-Fundament bedient Browser (WASM), SolidCraft (`craft-plugin-wasm` WIT), CLI/Klipper (native Binary), C++-Slicer (`C-ABI`) und Python (`PyO3`). Alternativen wie reines TypeScript würden bei nativer Slicer-/SolidCraft-Integration entweder eine JS-Runtime erzwingen oder später einen kompletten Neuaufbau erfordern.
- **Konsequenz:** Strenge Trennung von reiner Logik (Bytes/Structs) und Host-I/O; etwas höheres Initial-Setup für WIT/WASM-Tooling.

### ADR-002: Dual-License `MIT OR Apache-2.0` & Clean-Room-Richtlinie
- **Entscheidung:** ArcWeave wird unter `MIT OR Apache-2.0` entwickelt, strikt als Clean-Room-Implementierung.
- **Begründung:** Ermöglicht spätere offene Veröffentlichung, Einbindung in AGPL/GPL-Projekte (OrcaSlicer, Klipper) *und* optionale kommerzielle Nutzung ohne Copyleft-Konflikt.
- **Konsequenz:** Kein Code, keine Konfigurations-Dumps und keine Slicer-G-Code-Templates aus AGPL-/GPL-Repos übernehmen.

### ADR-003: Bring-Your-Own-Profile statt gebündelter Slicer-Vorlagen
- **Entscheidung:** ArcWeave enthält keine herstellerspezifischen Start-/Endcodes aus fremden Slicern, sondern importiert diese lokal aus vom Nutzer exportierten `.gcode`/`.gcode.3mf`-Dateien (ergänzt um eigene minimale Standard-Templates).
- **Begründung:** Vermeidet sowohl Lizenzkonflikte als auch die Wartungslast dutzender herstellerspezifischer Druckerprofile und funktioniert automatisch mit jedem neuen Druckermodell, Mehrfach-Extrudern und Custom-Klipper-Makros.
- **Konsequenz:** Der Nutzer durchläuft einmalig einen kurzen Profil-Import aus seinem Slicer.

### ADR-004: SolidCraft WIT Component als erster nativer CAD-Host
- **Entscheidung:** Die CAD-Anbindung erfolgt primär über SolidCrafts `craft:plugin@0.2.0`-WASM-Component-Modell statt über ein eigenes CAD-Zeichenwerkzeug.
- **Begründung:** SolidCraft deckt Skizzen, Constraints, Baugruppen und Undo/Redo bereits unter `MIT OR Apache-2.0` ab. ArcWeave konzentriert sich dadurch vollständig auf non-planare Bahnalgorithmen, Physik und Drucker-Dialekte.
- **Konsequenz:** Striktes Einhalten der Sandbox-Grenzen (kein WASI/Netzwerk, kompaktes IR, Chunk-fähige Storage-Nutzung).

---

## 9. Phasenplan & Akzeptanzkriterien

### Phase 0 – Architektur & Datenverträge *(abgeschlossen)*
- Projektstruktur, Lizenzen (`MIT OR Apache-2.0`), Architektur-Dokument und die 4 JSON-Schemas (`MachineProfile`, `MaterialProfile`, `ProjectSpec`, `ToolpathIR`) stehen versioniert im Git.

### Phase 1 – Core-Fundament, Importer & CLI-MVP *(umgesetzt)*
- **Umfang:** Rust-Workspace mit `core`, `formats`, `adapter-cli`;
  - Implementierung der 4 Datenmodelle & Preflight-Validierung;
  - Universal-Profil-Importer für `.gcode` und `.gcode.3mf`;
  - 2 erste Generatoren (`nonplanar-vase` + generische Strang-Kalibrierung `strand-calib`);
  - Extrusionsphysik inkl. Volumenfluss-Cap, Layer-Time-Slowdown und Basis-Kopf-Kollisionscheck (Kegel & geschichtetes Polygon);
  - Writer für `marlin`, `klipper`, `rrf` und `.gcode.3mf` sowie Binär-STL-Strangexport.
- **Akzeptanzkriterium:** Aus einer importierten Referenz-`.gcode`/`.gcode.3mf` wird per CLI deterministisch eine gültige, kollisionsgeprüfte non-planare Druckdatei erzeugt und durch Unit-Tests sowie `wasm32-unknown-unknown`-Check verifiziert.

### Phase 2 – SolidCraft-Plugins (`adapter-solidcraft` & `adapter-solidcraft-export`) *(umgesetzt)*
- **Umfang:**
  - Zwei eigenständige, WASI-freie WebAssembly-Component-Plugins nach SolidCraft `craft:plugin@0.2.0` plus gemeinsames Crate (`crates/adapter-solidcraft-common`) und `crates/xtask` (`build-solidcraft` mit `wit-component`):
    - `arcweave` (`crates/adapter-solidcraft`, `command-plugin`): `commands@0.2`, `.sc`-Projektspeicher (`storage@0.1`, `data_format: 1`), nutzerweite Druckerprofile (`user-storage@0.1`), optionales Auslesen offener Körpermaße über `inspect.measure` (`configure`, `diagnostics`, `save-machine-profile`);
    - `arcweave-export` (`crates/adapter-solidcraft-export`, `exporter-plugin`): `formats@0.2`-Export-Slots für `.gcode`, `.gcode3mf` und Strang-Vorschau-STL (`.awstl`).
  - Optionale Ergänzung in Phase 2b/3: `adapter-wasm` + offline `ui/` (Three.js-Diagnose-Vorschau mit Heatmaps) als eigenständiger Web-Viewer.
- **Akzeptanzkriterium:** Beide Pakete (`plugins/arcweave`, `plugins/arcweave-export` sowie ihre `.zip`-Bundles) bestehen `solidcraft-cli plugin check` und `solidcraft-cli plugin test --require-cases` gegen die installierte SolidCraft-Host-Runtime (3/3 bzw. 3/3 Testfälle).

### Phase 3 – Erweiterte Non-Planar-Modi & Slicer-/Drucker-Ökosystem *(umgesetzt)*
- **Umfang:**
  - Freie Strangwände (`strand-wall`) inkl. Zickzack-Reihen, Mehrfach-Runden (`rounds`), Erstarrungszeit-Pacing, Lüfter-Boost und Freistrang-Spannweiten-Warnung;
  - Multi-Extruder-Jobs (`tool_id > 0`) mit `generic-dual-corexy` und asymmetrischer `LayeredPolygon`-Kopf-Hüllkontur;
  - SVG-Pfad-Konturimport (`parse_svg_path_d` inkl. Kubischer/Quadratischer Bézier-Kurven);
  - Binärer glTF-2.0-Export (`GlbMeshExporter` mit Volumenfluss-Heatmap-Vertex-Farben `COLOR_0`);
  - Slicer-Post-Processing (`postprocess_gcode` & `arcweave post-process`), WASI-freie Browser-WASM-Bindings (`crates/adapter-wasm`) sowie C-ABI-Bibliothek + Header (`crates/adapter-ffi`, `include/arcweave.h`).
- **Akzeptanzkriterium:** Alle Unit- und FFI-Tests, `wasm32-unknown-unknown`-Checks (inkl. `adapter-wasm`), CLI-Smoke-Tests und beide SolidCraft-Plugin-Testsuiten (`5/5` bzw. `4/4`) laufen grün; reale Testdrucke am eigenen Drucker bilden den praktischen Abschluss.
