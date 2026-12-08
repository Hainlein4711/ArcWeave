export type Lang = "de" | "en";

const STORAGE_KEY = "arcweave.lang";

const MESSAGES = {
  de: {
    pageTitle: "ArcWeave Studio — Nicht-planare 3D-Werkzeugbahnen",
    localPill: "100 % lokal im Browser",
    safetyPrefix: "Nutzung auf eigene Gefahr:",
    safetyText:
      "Nicht-planare X/Y/Z-Bahnen bewegen sich gleichzeitig im Raum — G-Code vor dem Druck immer in einer Vorschau prüfen und Druckerprofil, Z-Offset & Kollisionsabstände abgleichen (AS IS).",
    setupTitle: "Setup & Profile",
    generatorLabel: "Generator",
    machineLabel: "Druckerprofil",
    dropzoneHint:
      "Eigenes .gcode oder .gcode.3mf hier ablegen oder auswählen, um Bauraum & Start-/End-G-Code lokal zu importieren",
    materialLabel: "Primärmaterial (T0)",
    secondaryMaterialLabel: "Sekundärmaterial (T1)",
    paramsTitle: "Generator-Parameter",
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
  },
  en: {
    pageTitle: "ArcWeave Studio — Non-Planar 3D Toolpath Engine",
    localPill: "100 % Local in Browser",
    safetyPrefix: "Use at Your Own Risk:",
    safetyText:
      "Non-planar X/Y/Z toolpaths move simultaneously — always verify G-code in a previewer & match your printer profile, Z-offset, and head clearance before printing (AS IS).",
    setupTitle: "Setup & Profiles",
    generatorLabel: "Generator",
    machineLabel: "Machine Profile",
    dropzoneHint:
      "Drop or choose your own .gcode / .gcode.3mf export to import printer bounds & templates locally",
    materialLabel: "Primary Material (T0)",
    secondaryMaterialLabel: "Secondary Material (T1)",
    paramsTitle: "Generator Parameters",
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
  "strand-calib": "Freistrang-Kalibrierung (Brücken- & Tempo-Turm)",
};

const DE_GROUPS: Record<string, string> = {
  Dimensions: "Abmessungen",
  Extrusion: "Extrusion",
  Motion: "Bewegung & Tempo",
  Base: "Boden",
  "Non-Planar": "Non-Planar-Wellen",
  Quality: "Qualität",
  Bands: "Kalibrierbänder",
  "Free-Strand": "Freistrang-Gitter",
};

const DE_PARAM_LABELS: Record<string, string> = {
  height_mm: "Höhe",
  base_radius_mm: "Basisradius",
  top_radius_mm: "Oberer Radius",
  profile_shape: "Seitenprofil",
  layer_height_mm: "Schichthöhe",
  line_width_mm: "Linienbreite / Strangbreite",
  speed_mm_s: "Druckgeschwindigkeit",
  bottom_layers: "Feste Bodenschichten",
  wave_amplitude_mm: "Wellenamplitude (Non-Planar)",
  wave_count: "Wellen pro Umdrehung",
  twist_deg: "Gesamtdrehung",
  segments_per_rev: "Segmente pro Umdrehung",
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
};

const DE_ENUM_OPTIONS: Record<string, string> = {
  cylinder: "Zylinder",
  taper: "Konisch",
  bulge: "Bauchig",
  hourglass: "Sanduhr",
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
