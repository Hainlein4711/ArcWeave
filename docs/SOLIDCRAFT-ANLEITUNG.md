# ArcWeave in SolidCraft — Benutzeranleitung

Diese Anleitung beschreibt Installation, Workflow, Parameter, eigene Druckerprofile, den Export sowie Tipps für die Nutzung mit dem eingebauten KI-Chat in **SolidCraft**.

> [!WARNING]
> **Sicherheitshinweis & Haftungsausschluss (Nutzung auf eigene Gefahr):** Nicht-planare und freitragende 3D-Werkzeugbahnen bewegen X-, Y- und Z-Achse gleichzeitig und können bei unpassendem Druckerprofil, fehlerhafter Druckkopf-Hüllkurve, falschem Z-Offset oder ungeeignetem Start-/End-G-Code zu Düsen-, Druckbett- oder Portalkollisionen führen. Die integrierten Preflight-Prüfungen sind rein unterstützende Kontrollen ohne Sicherheitsgarantie. Prüfe erzeugten G-Code vor dem Druck immer im G-Code-Viewer, überwache erste Läufe/Trockentests direkt am Drucker und lasse keinen Druck unbeaufsichtigt. Software und erzeugte Ausgaben werden **„wie besehen“ („AS IS“)** ohne Gewährleistung gemäß `MIT OR Apache-2.0` bereitgestellt.

---

## 1. Die beiden Plugins im Überblick

ArcWeave besteht in SolidCraft aus zwei getrennten WebAssembly-Plugins (`craft:plugin@0.2.0`):

| Plugin-ID | Anzeigename | Paket in `dist/` | Aufgabe |
| --- | --- | --- | --- |
| `arcweave` | **ArcWeave** | `dist/arcweave.zip` | Command-Plugin: Parameter im Design speichern (`configure`), Vorabprüfung ausführen (`diagnostics`) und eigene Druckerprofile sichern (`save-machine-profile`). |
| `arcweave-export` | **ArcWeave Exporter** | `dist/arcweave-export.zip` | Exporter-Plugin: Erzeugt druckbaren G-Code, `.gcode.3mf`-Container, Strang-Vorschau-STLs und Flow-Heatmap-GLBs. |

Alle registrierten Einträge:

- **ArcWeave (`arcweave`)**
  - `arcweave.configure` *(edit)* — Konfiguration & Speicherung der `ProjectSpec` im geöffneten `.sc`-Dokument (`storage@0.1`).
  - `arcweave.diagnostics` *(read)* — Schreibgeschützte Preflight-Prüfung (Kollision, Volumenfluss, Layer-Zeit, Überhänge).
  - `arcweave.preview` *(edit)* — Zeichnet die Druckbahnen als farbige 3D-Skizze **ArcWeave Preview** ins Design (siehe Abschnitt 3, Schritt 4).
  - `arcweave.save-machine-profile` *(edit)* — Speichert ein eigenes `MachineProfile`-JSON dauerhaft im SolidCraft-Benutzerspeicher (`user-storage@0.1`, max. 48 KiB).
- **ArcWeave Exporter (`arcweave-export`)**
  - `arcweave-export.gcode` (`.gcode`) — *ArcWeave Non-Planar G-code*
  - `arcweave-export.gcode3mf` (`.gcode3mf`) — *ArcWeave Non-Planar 3MF*
  - `arcweave-export.strand-stl` (`.awstl`) — *ArcWeave Strand Preview STL*
  - `arcweave-export.strand-glb` (`.awglb`) — *ArcWeave Strand Flow Heatmap GLB*

> **Warum `.awstl` und `.awglb`?**  
> Damit sich die Strang-Vorschau und die Heatmap nicht mit den eingebauten `.stl`-/.glb`-Teile-Exportern von SolidCraft überschneiden, melden die beiden Vorschau-Exporter eigene Dateiendungen an. Der Dateiinhalt selbst ist standardkonformes binäres STL bzw. binäres glTF 2.0 (`.glb`).

---

## 2. Bauen, Installieren und Aktualisieren

### Pakete neu bauen (optional nach Code-/Manifest-Änderungen)

```sh
cargo run -p arcweave-xtask -- build-solidcraft
```

Dieser Befehl kompiliert beide Rust-Adapter nach `wasm32-unknown-unknown` (`--release`), kodiert sie als WebAssembly Components und schreibt zwei fertige ZIP-Archive (inkl. `plugin.json`, `.wasm` und `icons/*.svg`):

- `dist/arcweave.zip`
- `dist/arcweave-export.zip`

### In SolidCraft installieren oder aktualisieren

#### Option A — Direkt über **Install from URL…** (empfohlen)

1. In SolidCraft **Preferences › Plugins › Install from URL…** öffnen.
2. Nacheinander beide Plugin-Repositories einfügen, prüfen lassen und bestätigen:
   - **ArcWeave (`arcweave`):** `Hainlein4711/arcweave-solidcraft` *(oder `https://github.com/Hainlein4711/arcweave-solidcraft`)*
   - **ArcWeave Exporter (`arcweave-export`):** `Hainlein4711/arcweave-export-solidcraft` *(oder `https://github.com/Hainlein4711/arcweave-export-solidcraft`)*
3. Beide Manifeste verweisen über `updates.github` auf diese Single-ZIP-Mirror-Repos, sodass SolidCraft (ab v0.49) künftige Updates automatisch direkt auf den Plugin-Karten anbietet.

#### Option B — Manuell per `.zip`-Datei

1. Lade `arcweave-<version>.zip` und `arcweave-export-<version>.zip` (z. B. `arcweave-0.1.0.zip` und `arcweave-export-0.1.0.zip`) aus den [GitHub Releases](https://github.com/Hainlein4711/ArcWeave/releases) herunter (oder baue sie wie oben lokal als `dist/arcweave.zip` und `dist/arcweave-export.zip`).
2. In SolidCraft **Preferences › Plugins › Install plugin…** öffnen.
3. Nacheinander beide ZIP-Pakete auswählen und die angezeigten Berechtigungen bestätigen.
4. Nach einem Update überschreibt SolidCraft das Paket unter `%LOCALAPPDATA%\SolidCraft\plugins\` (Windows) und aktualisiert die zugehörige Freigabe unter `.grants\`.

---

## 3. Schritt-für-Schritt-Workflow in der SolidCraft-UI

### A) Über die Oberfläche (Ribbon & Export-Dialog)

1. **Optionales CAD-Modell vorbereiten:**  
   Wenn du im geöffneten SolidCraft-Design bereits einen Körper (z. B. einen Zylinder oder eine Gefäß-Hüllform) modelliert hast, aktiviere im Formular **Derive dimensions from SolidCraft bodies** (`use_design_dimensions`).  
   ArcWeave liest dann über `inspect.measure` die kombinierte Bounding-Box aller Körper aus und übernimmt:
   - `height_mm` aus der Z-Ausdehnung (geclampt auf `4..400 mm`)
   - `base_radius_mm` und `top_radius_mm` aus der halben kleineren XY-Ausdehnung (geclampt auf `5..200 mm`)  
   *(Sind keine Körper vorhanden, gelten automatisch die eingegebenen Formularwerte.)*

2. **Parameter konfigurieren (`ArcWeave` › `configure`):**  
   Im Ribbon findest du die Gruppe **ArcWeave** (sowie die Einträge unter **Model** / **Inspect**).  
   Die Formularfelder sind in einklappbare Abschnitte gegliedert und zeigen nur die zum gewählten Generator passenden Felder:
   - **Setup:** Generator, Maschinenprofil, Primär- & Sekundärmaterial
   - **Geometry:** Maße vom SolidCraft-Körper übernehmen (`use_design_dimensions`), benannte Skizzenkontur über `sketch.inspect` einlesen (`sketch_name`), vertikale Kontur (`profile_shape`), optionale SVG-Kontur (`svg_outline`)
   - **Wave & Twist:** Wellenamplitude, Wellen pro Umdrehung, Gesamtdrehung (`twist_deg`), Segmente pro Umdrehung *(für `nonplanar-vase`)*
   - **Strand Weave:** Strang-Durchgänge (`rounds`), Felder pro Umdrehung (`fields_per_rev`) *(für `strand-wall`)*
   - **Extrusion & Speed:** Schichthöhe, Linienbreite, Druckgeschwindigkeit, planare Bodenschichten  
   Beim Speichern hinterlegt `arcweave.configure` die Konfiguration im Dokument-Speicher (`storage@0.1`) sowie zusätzlich als unsichtbare Design-Notiz (`ARCWEAVE_SPEC_V1`), damit `arcweave-export` die Werte beim Export direkt übernehmen kann (`use_saved_config`).

3. **Preflight prüfen (`ArcWeave` › `diagnostics`):**  
   Prüft das Toolpath-Modell vor dem Druck ohne Änderungen am Dokument und meldet mögliche Kollisionen mit dem Druckkopf, überschrittene Volumenflüsse oder zu kurze Layer-Zeiten.

4. **Bahnen ansehen (`ArcWeave` › `preview`, ab Version 0.3.0):**  
   Zeichnet die erzeugten Druckbahnen als farbige 3D-Striche in eine 3D-Skizze **ArcWeave Preview**, direkt auf den Körper. Ein erneuter Aufruf ersetzt die alte Vorschau; **Remove Preview Only** löscht sie nur. Zum Ansehen den Körper im Browser ausblenden.

   ![Gesamte Vorschau einer gewölbten Kuppel (mesh-nonplanar-top), Körper ausgeblendet](images/vorschau-gesamt.jpg)

   | Farbe | Bahn |
   | --- | --- |
   | Orange | Boden- und Vollschichten |
   | Blau | Wände |
   | Grau | Füllung |
   | Pink | Non-planare Deckschichten |
   | Grün | Non-planare Wände (Vasen) |
   | Türkis | Freistränge und Brücken |
   | Rot (dünn) | Fahrwege, nur mit **Show Travel Moves** |

   SolidCraft erlaubt einem Plugin-Lauf 256 Aufrufe und 500 Punkte je Strich. Deshalb vereinfacht die Vorschau die Bahnen (bis 0,1 mm Abweichung) und zeigt bei großen Teilen nur jede n-te Schicht. Schichten mit non-planaren Bahnen bekommen Vorrang. Mit **From Height** / **To Height** (Druckhöhe in mm) siehst du einen Ausschnitt vollständig, etwa nur die Deckschichten:

   ![Nur die oberen Schichten ab 20 mm: pink die gewölbte Deckfläche, blau der planare Rand an den steilen Kanten](images/vorschau-deckflaeche.jpg)

   Die Antwort nennt `layer_stride` (jede n-te normale Schicht) und `non_planar_layer_stride`. Ein Lauf dauert einige Sekunden. Die Vorschau ist eine Skizze, sie gehört nicht zum Körper und nicht zum STL-Export. Gemessen an 0.59.0: Kuppel 80 × 60 × 25 mm mit 63 000 Segmenten in 3–6 s.

5. **Exportieren (`ArcWeave Export`):**  
   Wähle das gewünschte Zielformat:
   - **`.gcode`** für den direkten Druck (Klipper, Marlin, RepRapFirmware oder Dual-CoreXY)
   - **`.gcode3mf`** für ein komplettes 3MF-G-Code-Paket
   - **`.awstl`** für eine 3D-Strangvorschau
   - **`.awglb`** für die 3D-Fluss-/Geschwindigkeits-Heatmap  

   > **Hinweis:** Erkennt ArcWeave beim Export einen kritischen Preflight-Fehler (z. B. eine Kollision zwischen Düse/Schlitten und bereits gedruckten Wellen), bricht der Export mit `preflight validation failed` ab und nennt den genauen Finding-Code. Reduziere in diesem Fall z. B. `wave_amplitude_mm` oder erhöhe `wave_count` bzw. prüfe die Druckkopf-Hüllkurve im `MachineProfile`. Alle Finding-Codes mit Abhilfe stehen in [Abschnitt 8](#8-prüfbefunde-finding-codes-verstehen).

---

## 3b. Schnellstart mit Beispielobjekten (`examples/solidcraft/`)

Im Ordner [`examples/`](../examples/README.md) liegen fertige Test- und Anschauungsdateien bereit:

- **[`examples/solidcraft/demo-wave-vase.sc`](../examples/solidcraft/demo-wave-vase.sc):** Abgerundeter CAD-Körper (`VaseEnvelope`), XY-Skizze `Outline` und vorkonfigurierte `nonplanar-vase`-Spezifikation (`ARCWEAVE_SPEC_V1`).
- **[`examples/solidcraft/demo-strand-wall.sc`](../examples/solidcraft/demo-strand-wall.sc):** Achteck-Hüllkörper (`StrandWallEnvelope`) mit `Outline`-Skizze und hinterlegtem `strand-wall`-Rezept.
- **[`examples/solidcraft/demo-strand-wall-preview.sc`](../examples/solidcraft/demo-strand-wall-preview.sc):** Enthält direkt die generierte 3D-Stranggeometrie (`ArcWeaveStrandWall`) zum unmittelbaren Inspizieren und Drehen in SolidCraft.

Zusätzlich liegen unter `examples/preview/` kompakte `.stl`- und Flow-Heatmap-`.glb`-Meshes sowie unter `examples/specs/` die passenden CLI-JSON-Specs. Alle Beispiele lassen sich jederzeit reproduzierbar neu erzeugen über:

```sh
cargo run -p arcweave-xtask -- build-examples
```

---

## 4. Generatoren und Eingebaute Presets

### Generatoren

| ID | Beschreibung | Typische Parameter |
| --- | --- | --- |
| `nonplanar-vase` | Spiral-Vase mit sinusförmiger Z-Wellenmodulation und kontinuierlicher Extrusion | `height_mm`, `base_radius_mm`, `top_radius_mm`, `profile_shape`, `wave_amplitude_mm`, `wave_count`, `twist_deg`, `segments_per_rev`, `layer_height_mm`, `line_width_mm`, `speed_mm_s`, `bottom_layers`, `svg_outline` |
| `strand-wall` | Offenes, räumlich verwobenes Freistrang-Gitter | `height_mm`, `base_radius_mm`, `top_radius_mm`, `profile_shape`, `rounds` (1–3), `fields_per_rev` (4–48), `twist_deg`, `line_width_mm`, `speed_mm_s`, `bottom_layers`, `svg_outline`, optional `secondary_material_preset` |
| `strand-calib` | Kalibrierstruktur zum Testen freitragender Stränge und Geschwindigkeitsbereiche | `layer_height_mm`, `line_width_mm` |
| `mesh-vase` | Spirale entlang der Außenhaut eines beliebigen geschlossenen SolidCraft-Körpers, optional mit Boden und Z-Welle | `mesh_body`, `mesh_tolerance_mm`, `point_spacing_mm`, `layer_height_mm`, `line_width_mm`, `bottom_layers`, `wave_amplitude_mm`, `brim_width_mm` |
| `mesh-nonplanar-top` | Massiver Druck eines beliebigen geschlossenen Körpers: planare Wände und Füllung, die obersten Schichten folgen der gewölbten Oberseite | `mesh_body`, `mesh_tolerance_mm`, `wall_count`, `infill_percent`, `top_layers`, `max_top_slope_deg`, `bottom_layers`, `layer_height_mm`, `line_width_mm`, `point_spacing_mm`, `brim_width_mm` |

### Eigene Körper drucken (`mesh-vase`, `mesh-nonplanar-top`)

1. Generator wählen und unter **Body to Print** den Körpernamen eintragen (z. B. `Body1`). Das Plugin liest das Netz mit `model.mesh`; gespeichert werden nur Name und Parameter.
2. **Mesh Tolerance** auf 0 lassen: Bis 120 mm Kantenlänge wird mit 0,05 mm gelesen, darüber gröber. SolidCraft nimmt höchstens 16 384 Dreiecke an und bricht sonst den ganzen Aufruf ab; dann die Toleranz erhöhen.
3. Bei `mesh-nonplanar-top` bestimmt **Max. Non-Planar Slope** die steilste Oberseite, die gewölbt gedruckt wird. Das Kopfprofil senkt die Grenze oft weiter: Mit einer flachen Düsenspitze von 1,5 mm Radius (Profil generic-klipper) sind nur etwa 10–12° möglich. Steilere Bereiche bekommen planare Deckschichten. Der Befund `mesh_nonplanar_share` nennt den Anteil.
4. Die Oberseite wird zuletzt gedruckt, nach allen planaren Schichten. Fahrten zwischen gewölbten Bahnen heben 0,8 mm über das nahe Material an.
5. **Brim Width** (`brim_width_mm`, Standard 0 = aus) legt Ringe um die erste Schicht, gedruckt von außen nach innen mit halber Geschwindigkeit. Für dünne Vasenwände und kleine Standflächen sind 3–5 mm ein guter Start. Der Brim liegt in der ersten Schicht; ragt er über das Druckbett hinaus, meldet die Prüfung `OUT_OF_BUILD_VOLUME`. Löcher in der Standfläche bekommen keinen Brim.

Vollschichten entstehen überall dort, wo der Körper innerhalb von `bottom_layers` Schichten darunter oder `top_layers` Schichten darüber endet, also auch über Überhängen und unter Absätzen.

Grenzen: Stützmaterial gibt es nicht; Überhänge werden ohne Prüfung frei gedruckt.

### Eingebaute Maschinen- und Material-Presets

- **Maschinen (`machine_preset`):**
  - `generic-klipper` (Klipper-Dialekt)
  - `generic-marlin` (Marlin-Dialekt)
  - `generic-rrf` (RepRapFirmware-Dialekt)
  - `generic-dual-corexy` (Dual-Extruder CoreXY mit Tool 0 + Tool 1)
- **Materialien (`material_preset` / `secondary_material_preset`):**
  - `pla`, `petg`, `tpu`, `abs`, `asa`

---

## 5. Eigenes Druckerprofil importieren & in SolidCraft speichern

ArcWeave verzichtet bewusst auf fest verdrahtete Markenprofile. So übernimmst du deine eigenen Start-/End-G-Codes und Bauraumgrenzen aus einem bestehenden Slicer-Export:

1. **Profil lokal mit der CLI extrahieren:**
   ```sh
   cargo run -p arcweave-cli -- import-profile --in mein_slicer_export.gcode.3mf --out machine.json
   ```
   *(Funktioniert sowohl mit `.gcode` als auch mit `.gcode.3mf`.)*
2. **In SolidCraft speichern:**  
   Öffne im Model-Tab das Drop-down **ArcWeave › Save machine profile** (`arcweave.save-machine-profile`) und füge den vollständigen JSON-Inhalt aus `machine.json` in das Feld `profile_json` ein. Das Profil wird dauerhaft im SolidCraft-Benutzerspeicher gesichert.
3. **Verwenden:**  
   Trage in `arcweave.configure` bei `machine_preset` exakt die `id` aus deiner `machine.json` ein. *(Hinweis: `arcweave-export` nutzt aktuell die vier eingebauten Presets im Dropdown; für individuelle Profile empfiehlt sich der Export über `arcweave-cli generate` mit `--machine machine.json`.)*

---

## 6. Nutzung im eingebauten SolidCraft-KI-Chat

Wenn du die Plugins über den eingebauten SolidCraft-Chat prüfen oder ansprechen möchtest, beachte zwei Eigenheiten dieser Umgebung:

1. **Gezielte Werkzeug-Namen angeben:**  
   Ein allgemeines `plugin.tools` ohne Filter liefert alle installierten Plugins samt vollständiger JSON-Schemas und kann dadurch die direkte Chat-Antwortgröße überschreiten. Nenne dem Assistenten bei Bedarf direkt die exakten Namen:
   - `arcweave.configure`
   - `arcweave.diagnostics`
   - `arcweave.save-machine-profile`
   - `arcweave-export.gcode`
   - `arcweave-export.gcode3mf`
   - `arcweave-export.strand-stl`
   - `arcweave-export.strand-glb`
2. **Mögliches `unreadable` bei `plugin.grants` im Chat:**  
   Der MCP-Server des eingebauten Chats darf aus Sicherheitsgründen standardmäßig nur auf `recovery` und einen temporären MCP-Ordner zugreifen, nicht direkt auf `%LOCALAPPDATA%\SolidCraft\plugins`. Dadurch meldet `plugin.grants` im Chat oft für **alle** installierten Plugins (auch für mitgelieferte Dritt-Plugins) den Status `unreadable`, obwohl die Plugins in SolidCraft einwandfrei installiert und aktiv sind.

---

## 7. Prüfung & Fehlerbehebung über `solidcraft-cli`

Den echten Installations- und Prüfstatus kannst du jederzeit lokal im Terminal verifizieren:

```sh
# 1. Manifest, Icons, Limits, Berechtigungen und WIT-Schnittstelle prüfen
solidcraft-cli plugin check plugins/arcweave
solidcraft-cli plugin check plugins/arcweave-export
solidcraft-cli plugin check dist/arcweave.zip
solidcraft-cli plugin check dist/arcweave-export.zip

# 2. Alle Testfälle auf dem echten SolidCraft-Host ausführen
solidcraft-cli plugin test plugins/arcweave --require-cases --json
solidcraft-cli plugin test plugins/arcweave-export --require-cases --json

# 3. Echten Grant-Status der installierten Plugins abfragen
echo '[{"command":"plugin.grants"}]' | solidcraft-cli run - --results --keep-plugin-approvals
```

Die CI führt diese Prüfungen automatisch gegen SolidCraft 0.58.0 und 0.59.0 aus.

Bei einem gesunden Setup melden alle `check`-Aufrufe `no problems`, alle `test`-Läufe `failed: 0` (6 Tests für `arcweave`, 4 Tests für `arcweave-export`) und `plugin.grants` für beide Plugins `"status": "current"`.

---

## 8. Prüfbefunde (Finding-Codes) verstehen

`arcweave.diagnostics`, der Export und `arcweave generate --report` liefern dieselben Befunde. **Fehler** (`error`) brechen den Export ab, **Warnungen** (`warning`) nicht. Beide sind unterstützende Kontrollen ohne Sicherheitsgarantie: Prüfe den G-Code trotzdem im Viewer.

| Code | Stufe | Bedeutung | Abhilfe |
| --- | --- | --- | --- |
| `HEAD_COLLISION` | Fehler | Die Druckkopf-Hüllkurve (Düsenkegel, Schlitten bzw. Polygon-Schichten) taucht an einem Segment-Endpunkt oder entlang einer Fahrbewegung in bereits gedrucktes Material ein. Grundlage ist ein Höhenfeld im 1-mm-Raster. | `wave_amplitude_mm` verringern, `wave_count` erhöhen, Teil niedriger machen oder die Hüllkurve im Druckerprofil an den echten Kopf anpassen. |
| `NOZZLE_FLANK_SLOPE` | Warnung | Strangabschnitte sind steiler, als die Düsenflanke erlaubt. Bei einem Kegel mit halbem Öffnungswinkel *w* liegt die Grenze bei 90° − *w* (Standard 45°). Bei Polygon-Hüllkurven zählt die unterste Schicht in Bewegungsrichtung. Die Düse kann dann durch den gerade gedruckten Strang bzw. die geneigte Schicht darunter streifen. Die Meldung fasst alle betroffenen Segmente zusammen und nennt den steilsten Wert. | Neigung reduzieren (Amplitude, Übergangshöhe), eine spitzere Düse verwenden oder `cone_half_angle_deg` an die reale Düsengeometrie anpassen. |
| `OUT_OF_BUILD_VOLUME` | Fehler | Ein Punkt liegt außerhalb des Bauraums aus dem Druckerprofil. | Teil verkleinern oder `build_volume` bzw. Ursprung im Profil prüfen. |
| `NON_FINITE_VALUE` | Fehler | Koordinate oder Geschwindigkeit ist NaN/unendlich (meist durch extreme Parameter). | Parameter auf sinnvolle Werte zurücksetzen. |
| `TEMP_ABOVE_EXTRUDER_MAX` | Fehler | Die angeforderte Düsentemperatur übersteigt `max_temp_c` des Extruders. | Material-Preset oder Temperatur-Offset anpassen. |
| `TEMP_OUTSIDE_MATERIAL_RANGE` | Warnung | Die Düsentemperatur liegt außerhalb des Bereichs des Materialprofils. | Temperatur-Offset prüfen. |
| `UNSUPPORTED_SPAN_WARNING` | Warnung | Freie Strangabschnitte (strand-wall/hybrid-vessel) sind länger als für Kühlung und Brücken realistisch. Zusammengefasst mit Anzahl und Maximalwert. | Bauteilkühlung erhöhen oder `fields_per_rev` vergrößern. |
| `mesh_nonplanar_share` | Info | Anteil der Draufsicht, der gewölbte Deckschichten bekommt (`mesh-nonplanar-top`). | Bei kleinem Anteil `max_top_slope_deg` prüfen oder die Kopf-Hüllkurve im Druckerprofil an die echte Düse anpassen. |
| `mesh_no_nonplanar_top` | Warnung | Keine Stelle der Oberseite ist flach genug für gewölbte Schichten; die Oberseite wird planar gedruckt. | Wie oben. |

**Was die Prüfungen nicht abdecken:** Fahrbewegungen werden alle 2 mm entlang der Strecke geprüft, Extrusionen nur an ihren Endpunkten. Das Höhenfeld speichert je Rasterzelle nur das höchste Z und kennt daher keine Hinterschnitte. Start- und End-G-Code aus dem Druckerprofil werden nicht simuliert.

### Beispielbilder

Die Strangvorschauen aus `examples/preview/` zeigen, wie ein gültiger Export aussieht (erzeugt mit den Standard-Presets, ohne Befunde):

| Non-planare Wellenvase (`nonplanar-vase`) | Freistrang-Gitterwand (`strand-wall`) |
| --- | --- |
| ![Wellenvase](../examples/preview/demo-wave-vase.png) | ![Gitterwand](../examples/preview/demo-strand-wall.png) |

Dieselbe Ansicht erhältst du für dein eigenes Design über den Export **`.awstl`** (Strang-STL) oder **`.awglb`** (Heatmap für Volumenfluss bzw. Geschwindigkeit), etwa zur Kontrolle in SolidCraft oder in ArcWeave Studio.
