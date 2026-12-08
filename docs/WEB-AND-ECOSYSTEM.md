# ArcWeave – Website-, Domain- & Verlinkungsstrategie

Stand: 2026-12-07 · Begleitdokument zu [ARCHITECTURE.md](ARCHITECTURE.md)

Dieses Dokument beschreibt, wie ArcWeave bei einer späteren Veröffentlichung sauber als **Website, Schema-Registry, Plugin-Download und Open-Source-Ökosystem** aufgestellt und verlinkt wird – ohne laufende Serverkosten und ohne Datenschutz-/Lizenzballast.

---

## 1. Domain- & Hosting-Strategie (2 Stufen)

### Stufe A – Kostenlos zum Public-Start (GitHub Pages)
- **URL:** `https://hainlein4711.github.io/ArcWeave/` (automatisch per GitHub Actions aus dem Repo deploybar).
- **Vorteile:** 0 € Hosting, automatisches HTTPS, direkt mit Releases, Doku und Repository gekoppelt, kein Backend zu warten.

### Stufe B – Eigene Projekt-Domain (sobald das Projekt wächst)
- **Passende Domain:** `arcweave.dev` (oder `arcweave.org`), direkt passend zu den bereits vergebenen `$id`-URLs in `schemas/*.schema.json` (`https://arcweave.dev/schemas/...`).
- **Setup:** Weiterhin **100 % statisches Hosting** (GitHub Pages mit Custom Domain oder Cloudflare Pages), kein eigener App-Server nötig.
- **Canonical-Regel:** GitHub-Repo-Description, README, `Cargo.toml` (`homepage`/`documentation`) und SolidCraft-Plugin-Manifest verweisen einheitlich auf dieselbe Haupt-URL.

---

## 2. Aufbau der Projekt-Website (100 % statisch, Privacy-First)

Da der Core in reinem Rust (`wasm32-unknown-unknown`) vorliegt, braucht die Website **keinen Server für Berechnungen**:

| Bereich / Pfad | Inhalt & Zweck | Technik |
| --- | --- | --- |
| `/` (Landing Page) | Klares 1-Screen-Value-Proposition („Non-planar toolpaths for any printer“), visuelle Vorher/Nachher-Beispiele, direkte Einstiege für **SolidCraft-Nutzer**, **Klipper/Orca-Nutzer** und **Rust-Entwickler**. | Schlankes statisches HTML/CSS (z. B. Vite/Astro oder pures HTML) |
| `/docs/` | Benutzer- und Entwicklerdokumentation: Schnellstart, *Bring-Your-Own-Profile*-Anleitung, SolidCraft-Setup, Klipper-/Orca-Guides, Parameter-Referenz. | `mdBook` (Rust-Standard, direkt per GitHub Action gebaut) |
| `/schemas/*.schema.json` | Öffentliche Auslieferung der 4 JSON-Schemas aus `schemas/` – damit erhalten VS Code, JetBrains und CI-Pipelines über `$schema` sofort Autocomplete und Validierung. | Direktes Kopieren von `schemas/` ins Pages-Artifact |
| `/app/` *(ab Phase 2b/3)* | Optionaler **100 % lokaler Browser-Playground (`adapter-wasm` + Three.js)**: Nutzer testen Non-Planar-Bahnen und Diagnose-Heatmaps direkt im Browser – **alle Daten bleiben lokal**, kein Upload auf fremde Server. | `wasm-pack` / `esbuild` + lokal gebündeltes `Three.js` (ohne externes CDN) |

**Datenschutz-Pluspunkt:** Da keine Benutzerdateien hochgeladen werden und alle Assets lokal liegen, braucht die Seite weder Tracking-Cookies noch einen eigenen Server-Datenschutz-Overhead.

---

## 3. Verlinkungs- & Distributionskanäle

Um Nutzer aus den verschiedenen 3D-Druck-Ökosystemen sauber abzuholen, werden die Kanäle gezielt verknüpft:

1. **GitHub Releases (Single Source of Truth für Artefakte):**
   - Automatisierter Release-Workflow (`.github/workflows/release.yml`, sobald Public):
     - Vorkompilierte `arcweave`-CLI-Binaries (`Windows x64`, `Linux x64/ARM64`, `macOS`),
     - Fertige SolidCraft-Plugin-Pakete (`arcweave.zip` und `arcweave-export.zip` gemäß SolidCraft-`<id>.zip`-Konvention für Auto-Updates),
     - `SHA256SUMS.txt` zur Verifikation.
2. **SolidCraft-Ökosystem:**
   - GitHub-Topic `solidcraft-plugin` + `plugin.json` + `<id>-<version>.zip`-Release-Assets im Hauptrepo (`Hainlein4711/ArcWeave`) für automatische Indexierung im Community-Verzeichnis (`tharje.github.io/solidcraft-plugins`) sowie Einreichung im **SolidCraft Workshop** (`workshop.solidcraft.io`).
   - Zwei dedizierte Single-ZIP-Mirror-Repos für **Preferences › Plugins › Install from URL…** und `updates.github`:
     - `Hainlein4711/arcweave-solidcraft` (`arcweave`)
     - `Hainlein4711/arcweave-export-solidcraft` (`arcweave-export`)
3. **Rust-Ökosystem (`crates.io` + `docs.rs`):**
   - Veröffentlichung von `arcweave-core` und `arcweave-formats` auf `crates.io` → automatische API-Doku auf `docs.rs/arcweave-core` für andere Slicer- und Toolpath-Entwickler.
4. **Slicer- & Firmware-Communitys (Guides + Verlinkung):**
   - Eigene Integrations-Seite für **Klipper / Moonraker** (`PRINT_START`/`PRINT_END` + ARM-CLI),
   - Eigene Integrations-Seite für **OrcaSlicer / PrusaSlicer / Cura** (*Bring-Your-Own-Profile* + Post-Processing-Hook + spätere `C-ABI`/`PyO3`-Anbindung).

---

## 4. Checkliste vor dem Wechsel von `Private` → `Public`

- [ ] **Lizenz- & Clean-Room-Audit:** Keine fremden Slicer-Startcodes, keine Markennamen im Core-Code, `LICENSE-MIT` + `LICENSE-APACHE` in jedem Crate konsistent gepflegt.
- [ ] **GitHub-Metadaten:** Repository-Topics gesetzt (`3d-printing`, `non-planar`, `toolpath`, `gcode`, `rust`, `webassembly`, `klipper`, `slicer`, `solidcraft`, `3mf`), Website-URL im GitHub-Header eingetragen.
- [ ] **CI grün:** `cargo test --workspace`, `cargo check --target wasm32-unknown-unknown`, `cargo clippy` und Schema-Validierung laufen per GitHub Action auf jedem PR.
- [ ] **Englische Doku-Parität:** `README.md` und öffentliche `/docs/`-Einstiegsseiten vollständig auf Englisch, echte Beispielfotos physischer Testdrucke vorhanden.
- [ ] **Keine sensiblen Daten:** Git-Historie frei von lokalen IP-Adressen, Drucker-Zugangscodes oder persönlichen Slicer-Exports.
