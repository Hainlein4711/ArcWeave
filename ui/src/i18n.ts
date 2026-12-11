export type Lang = "de" | "en";

const STORAGE_KEY = "arcweave.lang";

const MESSAGES = {
  de: {
    pageTitle: "ArcWeave Studio — Nicht-planare 3D-Werkzeugbahnen",
    localPill: "100 % lokal im Browser",
    safetyPrefix: "Nutzung auf eigene Gefahr:",
    safetyText:
      "3D-X/Y/Z-Bahnen: G-Code vor dem Druck in einer Vorschau prüfen und Profil, Z-Offset & Kollisionsabstände abgleichen (AS IS).",
    setupTitle: "Setup & Profile",
    generatorLabel: "Generator",
    machineLabel: "Druckerprofil",
    dropzoneHint:
      "Eigenes .gcode oder .gcode.3mf hier ablegen oder auswählen, um Bauraum & Start-/End-G-Code lokal zu importieren",
    materialLabel: "Primärmaterial (T0)",
    secondaryMaterialLabel: "Sekundärmaterial (T1)",
    paramsTitle: "Generator-Parameter",
    meshTitle: "Körper (STL)",
    meshHint: "Geschlossenen Körper als .stl hier ablegen oder auswählen",
    tipMesh:
      "Für die Mesh-Generatoren: Der Körper wird lokal gelesen, zentriert auf die Druckplatte gestellt und nicht hochgeladen.",
    meshLoadedMsg: "Geladen",
    meshTriangles: "Dreiecke",
    meshFailedMsg: "STL-Import fehlgeschlagen",
    meshMissingMsg: "Dieser Generator braucht einen Körper: oben eine .stl-Datei laden.",
    contourTitle: "Kontur / SVG-Umriss (Optional)",
    svgLabel: "SVG-Pfaddaten (XY in mm um Ursprung)",
    exportTitle: "Export",
    exportSpecBtn: "ProjectSpec .json herunterladen",
    projectsTitle: "Weitere Projekte & Links",
    disclaimerFooter:
      "Dual-Lizenziert unter MIT OR Apache-2.0. Clean-Room-Engine lokal in WebAssembly — keine Uploads, keine Telemetrie. Bereitstellung „AS IS“ ohne Gewährleistung.",
    heatmapLabel: "Heatmap:",
    heatmapFlow: "Volumenfluss (mm³/s)",
    heatmapSpeed: "Geschwindigkeit (mm/s)",
    heatmapOverhang: "Überhangwinkel (°)",
    heatmapCollision: "Kollisionsabstand (mm)",
    heatmapRole: "Segment-Typ",
    travelMoves: "Leerfahrten",
    resetView: "Ansicht zurücksetzen",
    play: "Play",
    pause: "Pause",
    speedLabel: "Tempo:",
    speedSlowest: "0.1× (Sehr langsam)",
    speedSlow: "0.3× (Langsam)",
    speedNormal: "1× (Normal)",
    speedFast: "3× (Schnell)",
    speedLayer: "Schichtweise",
    prevLayerTitle: "Vorherige Schicht (Pfeil links)",
    nextLayerTitle: "Nächste Schicht (Pfeil rechts)",
    playbackHint: "Klick ins 3D-Bild oder Leertaste: Start/Pause · ← / →: Schicht vor/zurück",
    kpiSegments: "Segmente:",
    kpiTime: "Druckzeit:",
    kpiFilament: "Filament:",
    kpiFlow: "Max. Fluss:",
    loadingWasm: "WASM wird geladen…",
    preflightOk: "Preflight OK",
    preflightFailed: "Preflight-Fehler",
    preflightError: "Fehler",
    initFailed: "Initialisierung fehlgeschlagen",
    layerWord: "Schicht",
    segWord: "Seg.",
    rolesLegend: "Segment-Typen",
    moreFindings: "weitere Meldungen",
    importedMsg: "Importiert",
    warningWord: "Warnung(en)",
    importFailedMsg: "Profil-Import fehlgeschlagen",
    tipGenerator: "Wählt die erzeugte Struktur: Wellen-Vase, offene Freistrang-Gitterwand oder Kalibrierturm.",
    tipMachine: "Bestimmt Bauraum, Kinematik, Druckkopf-Hüllkurve (Kollisionsschutz) und G-Code-Dialekt (Marlin/Klipper/RRF).",
    tipMaterial: "Steuert Düsen-/Betttemperatur, maximalen Volumenfluss und Mindest-Schichtzeit für Tool 0.",
    tipSecondaryMaterial: "Material für den zweiten Extruder (T1) bei Dual-Extruder-Druckerprofilen.",
    tipSvgOutline: "Optionaler 2D-SVG-Pfad als Grundriss (in mm um den Ursprung) statt rundem Querschnitt.",
    tipHeatmap: "Färbt jeden Druckstrang nach Volumenfluss, Tempo, Überhang, Kollisionsabstand oder Segment-Typ.",
    tipTravel: "Blendet schnelle Leerfahrten ohne Extrusion als dezente graue Linien ein oder aus.",
    tipPlaySpeed: "Regelt die Abspielgeschwindigkeit oder schaltet auf schichtweisen Vorschub (je 0,55 s).",
    tipScrubber: "Fährt die Werkzeugbahn exakt Segment für Segment ab; eine gelbe Spitze zeigt die aktuelle Düsenposition.",
    tipExportGcode: "Lädt den fertigen, nicht-planaren G-Code direkt herunter (erst nach bestandenem Preflight aktiv).",
    tipExport3mf: "Erzeugt einen .gcode.3mf-Container inkl. Metadaten, Prüfsummen (MD5) und Druckvorschaudaten.",
    tipExportStl: "Exportiert die räumlich extrudierten Stränge als 3D-Vorschau-Mesh (.stl).",
    tipExportGlb: "Exportiert die farbige Fluss-Heatmap als interaktives glTF-2.0-3D-Modell (.glb).",
    tipExportSpec: "Speichert deine aktuelle Konfiguration als ProjectSpec-JSON für CLI oder Reproduzierbarkeit.",
    supportBtn: "Buy me a coffee",
    tipSupport: "Entwicklung freiwillig unterstützen (öffnet externen Link zu Buy Me a Coffee).",
  },
  en: {
    pageTitle: "ArcWeave Studio — Non-Planar 3D Toolpath Engine",
    localPill: "100 % Local in Browser",
    safetyPrefix: "Use at Your Own Risk:",
    safetyText:
      "3D X/Y/Z toolpaths: verify G-code in a previewer & match printer profile, Z-offset, and clearance before printing (AS IS).",
    setupTitle: "Setup & Profiles",
    generatorLabel: "Generator",
    machineLabel: "Machine Profile",
    dropzoneHint:
      "Drop or choose your own .gcode / .gcode.3mf export to import printer bounds & templates locally",
    materialLabel: "Primary Material (T0)",
    secondaryMaterialLabel: "Secondary Material (T1)",
    paramsTitle: "Generator Parameters",
    meshTitle: "Body (STL)",
    meshHint: "Drop or choose a closed .stl body",
    tipMesh:
      "For the mesh generators: the body is read locally, centred on the build plate and never uploaded.",
    meshLoadedMsg: "Loaded",
    meshTriangles: "triangles",
    meshFailedMsg: "STL import failed",
    meshMissingMsg: "This generator needs a body: load an .stl file above.",
    contourTitle: "Contour / SVG Outline (Optional)",
    svgLabel: "SVG Path Data (XY mm around origin)",
    exportTitle: "Export",
    exportSpecBtn: "Download ProjectSpec .json",
    projectsTitle: "More Projects & Links",
    disclaimerFooter:
      "Dual-licensed MIT OR Apache-2.0. Clean-room engine running offline in WebAssembly — no uploads, no telemetry. Provided AS IS without warranty.",
    heatmapLabel: "Heatmap:",
    heatmapFlow: "Volumetric Flow (mm³/s)",
    heatmapSpeed: "Print Speed (mm/s)",
    heatmapOverhang: "Overhang Angle (°)",
    heatmapCollision: "Collision Margin (mm)",
    heatmapRole: "Segment Role",
    travelMoves: "Travel Moves",
    resetView: "Reset View",
    play: "Play",
    pause: "Pause",
    speedLabel: "Speed:",
    speedSlowest: "0.1× (Very Slow)",
    speedSlow: "0.3× (Slow)",
    speedNormal: "1× (Normal)",
    speedFast: "3× (Fast)",
    speedLayer: "Layer-by-Layer",
    prevLayerTitle: "Previous Layer (Left Arrow)",
    nextLayerTitle: "Next Layer (Right Arrow)",
    playbackHint: "Click anywhere on 3D view or press Space: Play/Pause · ← / →: Step layer",
    kpiSegments: "Segments:",
    kpiTime: "Est. Time:",
    kpiFilament: "Filament:",
    kpiFlow: "Max Flow:",
    loadingWasm: "Loading WASM…",
    preflightOk: "Preflight OK",
    preflightFailed: "Preflight Failed",
    preflightError: "Error",
    initFailed: "Init Failed",
    layerWord: "Layer",
    segWord: "seg",
    rolesLegend: "Roles",
    moreFindings: "more findings",
    importedMsg: "Imported",
    warningWord: "warning(s)",
    importFailedMsg: "Profile import failed",
    tipGenerator: "Selects the 3D toolpath generator: wave vase, open woven free-strand wall, or calibration tower.",
    tipMachine: "Sets build volume, kinematics, print-head collision envelope, and firmware G-code dialect (Marlin/Klipper/RRF).",
    tipMaterial: "Controls nozzle/bed temperatures, volumetric flow cap, and minimum layer cooling time for Tool 0.",
    tipSecondaryMaterial: "Material assigned to the second extruder (T1) when using a dual-extruder machine profile.",
    tipSvgOutline: "Optional closed 2D SVG path (in mm around origin) used instead of a circular cross-section.",
    tipHeatmap: "Colors extruded segments by volumetric flow, print speed, overhang angle, collision margin, or role.",
    tipTravel: "Shows or hides non-extruding rapid travel moves as faint gray lines.",
    tipPlaySpeed: "Controls playback speed or switches to layer-by-layer stepping (0.55 s per layer).",
    tipScrubber: "Scrubs through the print segment by segment; a yellow cone marks the active nozzle position.",
    tipExportGcode: "Downloads raw non-planar G-code (enabled only when preflight checks pass).",
    tipExport3mf: "Builds a portable .gcode.3mf container with metadata and MD5 checksum.",
    tipExportStl: "Exports the extruded 3D strands as a binary STL mesh for external inspection.",
    tipExportGlb: "Exports the flow-colored 3D strands as a binary glTF 2.0 (.glb) mesh.",
    tipExportSpec: "Saves the current parameters as a ProjectSpec JSON file for the CLI or automation.",
    supportBtn: "Buy me a coffee",
    tipSupport: "Optionally support development (opens external Buy Me a Coffee link).",
  },
} as const;

export type UiKey = keyof (typeof MESSAGES)["en"];

export function detectInitialLang(): Lang {
  try {
    const saved = window.localStorage.getItem(STORAGE_KEY);
    if (saved === "de" || saved === "en") {
      return saved;
    }
  } catch {
    // Ignore storage errors (private mode, etc.).
  }
  return navigator.language.toLowerCase().startsWith("de") ? "de" : "en";
}

export function saveLang(lang: Lang): void {
  try {
    window.localStorage.setItem(STORAGE_KEY, lang);
  } catch {
    // Ignore storage errors.
  }
}

export function t(lang: Lang, key: UiKey): string {
  return MESSAGES[lang][key];
}

const DE_GENERATORS: Record<string, string> = {
  "nonplanar-vase": "Non-Planar-Vase (Spiral-Sinuswelle)",
  "strand-wall": "Freistrang-Gitterwand (Gewebte Luftstränge)",
  "hybrid-vessel": "Hybrid-Gefäß (Geschlossener Sockel → Freistrang-Krone)",
  "strand-calib": "Freistrang-Kalibrierung (Brücken- & Tempo-Turm)",
  "mesh-vase": "Mesh-Spiralvase (folgt einem CAD-Körper)",
  "mesh-nonplanar-top": "Mesh mit non-planarer Deckfläche (voller CAD-Körper)",
};

const DE_GROUPS: Record<string, string> = {
  Dimensions: "Abmessungen & Form",
  Hybrid: "Hybrid-Übergang",
  Extrusion: "Extrusion",
  Motion: "Bewegung & Tempo",
  Base: "Boden",
  "Non-Planar": "Non-Planar-Wellen",
  Quality: "Qualität",
  Bands: "Kalibrierbänder",
  "Free-Strand": "Freistrang-Gitter",
  Shell: "Hülle & Füllung",
  Adhesion: "Haftung",
};

const DE_PARAM_LABELS: Record<string, string> = {
  height_mm: "Höhe",
  base_radius_mm: "Basisradius",
  top_radius_mm: "Oberer Radius",
  profile_shape: "Seitenprofil",
  cross_section: "Grundriss-Form",
  section_lobes: "Ecken / Blütenblätter",
  layer_height_mm: "Schichthöhe",
  line_width_mm: "Linienbreite / Strangbreite",
  speed_mm_s: "Druckgeschwindigkeit",
  bottom_layers: "Feste Bodenschichten",
  nonplanar_start_z_mm: "Non-Planar ab Höhe Z",
  wave_amplitude_mm: "Wellenamplitude (Non-Planar)",
  wave_count: "Wellen pro Umdrehung",
  twist_deg: "Gesamtdrehung",
  flat_top_rim: "Flacher oberer Abschluss",
  segments_per_rev: "Segmente pro Umdrehung",
  transition_z_mm: "Gitter-Übergang ab Z",
  top_rim_layers: "Obere Abschlussringe",
  width_mm: "Turmbreite X",
  depth_mm: "Turmtiefe Y",
  band_height_mm: "Bandhöhe",
  band_count: "Anzahl Testbänder",
  sweep_param: "Variierter Parameter",
  sweep_start: "Startwert",
  sweep_step: "Schrittweite pro Band",
  row_height_mm: "Zeilenhöhe",
  fields_per_rev: "Gitterfelder pro Umdrehung",
  rounds: "Durchläufe pro Zeile",
  wall_count: "Wände",
  top_layers: "Deckschichten",
  infill_percent: "Füllung",
  max_top_slope_deg: "Max. Neigung non-planar",
  point_spacing_mm: "Punktabstand",
  brim_width_mm: "Brim-Breite",
};

const DE_ENUM_OPTIONS: Record<string, string> = {
  cylinder: "Zylinder",
  taper: "Konisch",
  bulge: "Bauchig",
  hourglass: "Sanduhr",
  circle: "Kreis",
  squircle: "Abgerundetes Quadrat",
  polygon: "Vieleck (Polygon)",
  flower: "Blüte / Stern",
  oval: "Oval",
  speed: "Geschwindigkeit",
  temp: "Temperatur",
  fan: "Bauteillüfter",
};

export function translateGeneratorName(lang: Lang, id: string, fallback: string): string {
  if (lang === "de") {
    return DE_GENERATORS[id] ?? fallback;
  }
  return fallback;
}

export function translateGroup(lang: Lang, group: string): string {
  if (lang === "de") {
    return DE_GROUPS[group] ?? group;
  }
  return group;
}

export function translateParamLabel(lang: Lang, key: string, fallback: string): string {
  if (lang === "de") {
    return DE_PARAM_LABELS[key] ?? fallback;
  }
  return fallback;
}

export function translateEnumOption(lang: Lang, option: string): string {
  if (lang === "de") {
    return DE_ENUM_OPTIONS[option] ?? option;
  }
  return option;
}

const PARAM_DESCRIPTIONS: Record<string, { de: string; en: string }> = {
  wall_count: {
    de: "Anzahl der Außenwände pro Schicht.",
    en: "Perimeters per layer.",
  },
  top_layers: {
    de: "Volle Schichten unter der Oberseite. Wo die Oberfläche flach genug für den Druckkopf ist, folgen sie ihr non-planar.",
    en: "Solid skin layers below the top surface; non-planar where the surface allows.",
  },
  infill_percent: {
    de: "Dichte der Stützfüllung im Inneren (0 = hohl).",
    en: "Sparse infill density in percent (0 = hollow).",
  },
  max_top_slope_deg: {
    de: "Steilste Oberseite, die non-planar gedruckt wird (0 = planar). Die Kopfform kann den Wert weiter senken; steilere Bereiche bekommen planare Deckschichten.",
    en: "Steepest top surface printed non-planar. The head shape may lower it further; steeper areas get planar top layers.",
  },
  point_spacing_mm: {
    de: "Abstand der Bahnpunkte entlang non-planarer Bahnen. Kleinere Werte folgen der Oberfläche genauer, erzeugen aber mehr G-Code.",
    en: "Sampling distance along non-planar paths. Smaller values follow the surface more closely but produce more G-code.",
  },
  brim_width_mm: {
    de: "Ringe um die erste Schicht für bessere Haftung am Druckbett (0 = kein Brim).",
    en: "Rings around the first layer for bed adhesion (0 = no brim).",
  },
  height_mm: {
    de: "Gesamthöhe des Bauteils in Z. Höhere Werte verlängern Druckzeit und Bauhöhe innerhalb des Bauraums.",
    en: "Total part height along Z. Increasing it raises build height and print duration within your build volume.",
  },
  base_radius_mm: {
    de: "Radius der Grundfläche am Druckbett (Z = 0). Bestimmt die Standfläche und den minimalen Wellendurchmesser.",
    en: "Base radius at the print bed (Z = 0). Controls footprint size and base stability.",
  },
  top_radius_mm: {
    de: "Radius am oberen Rand des Bauteils. Zusammen mit dem Basisradius entstehen Öffnungen oder Verjüngungen.",
    en: "Radius at the top rim. Works with base radius to flare outward or taper inward.",
  },
  profile_shape: {
    de: "Vertikale Seitenkontur zwischen Basis- und Top-Radius: zylindrisch, konisch, bauchig oder Sanduhrform.",
    en: "Vertical silhouette curve between base and top radius: cylinder, taper, bulge, or hourglass.",
  },
  layer_height_mm: {
    de: "Vertikaler Steigungsabstand pro Spiralumdrehung. Kleinere Werte liefern feinere Oberflächen, größere drucken schneller.",
    en: "Nominal vertical pitch per spiral turn. Smaller values give finer Z detail; larger values print faster.",
  },
  line_width_mm: {
    de: "Extrudierte Raupenbreite. Beeinflusst Wandstabilität sowie direkt den Volumenfluss (bei Bedarf automatische Temporeduktion).",
    en: "Extruded bead width. Controls wall strength and volumetric flow (triggers auto-slowdown if flow caps are hit).",
  },
  speed_mm_s: {
    de: "Soll-Verfahrgeschwindigkeit entlang der Bahn. Wird automatisch gedrosselt, falls Material-Flussgrenze oder Mindest-Schichtzeit greifen.",
    en: "Target feedrate along the path. Automatically throttled if material max flow or minimum layer time requires cooling.",
  },
  bottom_layers: {
    de: "Anzahl geschlossener planarer Bodenringe am Druckbett vor Beginn der 3D-Struktur (0 = unten offen).",
    en: "Number of flat planar base rings on the bed before non-planar waves or lattices start (0 = open bottom).",
  },
  wave_amplitude_mm: {
    de: "Stärke der vertikalen Z-Wellenbewegung (0 = klassische flache Spirale). Zu große Werte bei schmalen Wellen erhöhen das Düsen-Kollisionsrisiko.",
    en: "Peak vertical Z-wave height (0 = flat spiral). Very steep waves can collide with the print-head envelope.",
  },
  wave_count: {
    de: "Anzahl vollständiger Auf- und Ab-Wellen pro Umdrehung. Mehr Wellen erzeugen kürzere, steilere Wellenkämme.",
    en: "Number of full up/down wave cycles per revolution. Higher counts create tighter, steeper ripples.",
  },
  twist_deg: {
    de: "Verdreht die Wellen- oder Gitterphase spiralförmig von unten nach oben um die Z-Achse (auch negativ für Gegendrehung).",
    en: "Twists the wave or lattice columns helically around Z from bottom to top (negative reverses direction).",
  },
  segments_per_rev: {
    de: "Anzahl der G-Code-Segmente pro 360°-Umdrehung. Höhere Werte ergeben rundere Bögen, erzeugen aber deutlich größere G-Code-Dateien.",
    en: "Discretization segments per 360° turn. Higher values yield smoother curves at the cost of larger G-code files.",
  },
  width_mm: {
    de: "Breite des Freistrang-Kalibrierturms entlang der X-Achse — bestimmt gleichzeitig die maximale freie Brücken-/Strangspanne.",
    en: "Calibration tower X width — also sets the free airborne span length for bridging tests.",
  },
  depth_mm: {
    de: "Tiefe des Kalibrierturms entlang der Y-Achse.",
    en: "Calibration tower depth along the Y axis.",
  },
  band_height_mm: {
    de: "Höhe jedes einzelnen Testbands mit konstanter Einstellung innerhalb des Kalibrierturms.",
    en: "Vertical height of each parameter test band in the calibration tower.",
  },
  band_count: {
    de: "Anzahl übereinander gestapelter Testbänder mit stufenweise verändertem Prozesswert.",
    en: "Number of stacked vertical test bands with stepped process parameters.",
  },
  sweep_param: {
    de: "Prozessparameter, der von Testband zu Testband automatisch variiert wird (Tempo, Düsentemperatur oder Lüfter).",
    en: "Process variable swept across bands: print speed, nozzle temperature, or part cooling fan.",
  },
  sweep_start: {
    de: "Startwert des variierten Parameters im untersten Testband.",
    en: "Initial value of the swept parameter in the bottom test band.",
  },
  sweep_step: {
    de: "Änderung pro höherem Testband (wird auf den vorherigen Bandwert addiert).",
    en: "Increment added per band moving upward.",
  },
  row_height_mm: {
    de: "Vertikale Z-Zack-Amplitude jeder gewebten Gitterzeile — höhere Werte ergeben größere, offenere Maschen.",
    en: "Vertical zigzag amplitude per woven lattice row — larger values produce taller open mesh cells.",
  },
  fields_per_rev: {
    de: "Anzahl gewebter Gitterfelder pro Umdrehung. Mehr Felder verkürzen die freitragende Spannweite zwischen Kreuzungspunkten.",
    en: "Number of woven zigzag fields around the circumference. More fields shorten unsupported airborne spans.",
  },
  rounds: {
    de: "Anzahl konzentrisch verschränkter Durchläufe pro Gitterzeile (1–3) für stabilere, dickere Gitterwände.",
    en: "Interwoven passes per lattice row (1–3) to increase mesh cross-bracing and stiffness.",
  },
  cross_section: {
    de: "Horizontaler Grundriss (Kreis, abgerundetes Quadrat, Vieleck, Blüte/Stern oder Oval). Wird bei aktiver SVG-Kontur überschrieben.",
    en: "Horizontal footprint shape (Circle, Rounded Square, Polygon, Flower, or Oval). Overridden when an SVG path is supplied.",
  },
  section_lobes: {
    de: "Anzahl der Ecken (bei Vieleck) bzw. Rippen/Blütenblätter (bei Blüte / Stern).",
    en: "Corner count (for polygon) or petal count (for flower cross sections).",
  },
  nonplanar_start_z_mm: {
    de: "Bis zu dieser Höhe (mm) druckt ArcWeave klassisch flach/planar als dichten Sockel; erst darüber blenden die 3D-Wellen weich ein.",
    en: "Prints a flat planar wall up to this Z height before smoothly ramping in non-planar 3D waves.",
  },
  flat_top_rim: {
    de: "Flacht die Wellen zum oberen Rand wieder zu einem ebenen Abschluss ab; deaktivieren für eine wellig geformte Oberkante.",
    en: "Flattens Z-waves smoothly at the top rim; uncheck to keep a sculpted wavy upper edge.",
  },
  transition_z_mm: {
    de: "Schichthöhe (mm), ab der die geschlossene untere Wand nahtlos in das offene Freistrang-Gitter übergeht.",
    en: "Z height (mm) where the closed lower vessel transitions cleanly into the open free-strand lattice.",
  },
  top_rim_layers: {
    de: "Anzahl geschlossener Verstärkungsringe ganz oben auf dem Gitter (0 = direkt mit den Gitterbögen abschließen).",
    en: "Closed reinforcing perimeter rings printed on top of the open lattice (0 = open wave arches).",
  },
};

export function translateParamDescription(
  lang: Lang,
  key: string,
  fallback: string
): string {
  const entry = PARAM_DESCRIPTIONS[key];
  if (entry) {
    return entry[lang];
  }
  return fallback;
}
