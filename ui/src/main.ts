import "./styles.css";
import init, {
  arcweave_version,
  export_gcode3mf_bytes,
  export_gcode_bytes,
  export_glb_bytes,
  export_stl_bytes,
  generate_ir_json,
  import_profile_json,
  import_stl_mesh_json,
  list_generators_json,
  list_presets_json,
} from "./wasm/arcweave_wasm.js";
import {
  detectInitialLang,
  saveLang,
  t,
  translateEnumOption,
  translateGeneratorName,
  translateGroup,
  translateParamDescription,
  translateParamLabel,
  type Lang,
  type UiKey,
} from "./i18n";
import { RELATED_PROJECTS } from "./projects";
import type {
  GeneratorEntry,
  HeatmapMode,
  ImportedMesh,
  ImportedProfileResponse,
  MachineProfile,
  MaterialProfile,
  ParameterField,
  PresetCatalog,
  ProjectSpec,
  ToolAssignment,
  ToolpathIR,
} from "./types";
import { ToolpathViewer } from "./viewer";

const $ = <T extends HTMLElement>(id: string): T => {
  const el = document.getElementById(id);
  if (!el) {
    throw new Error(`Missing required element #${id}`);
  }
  return el as T;
};

type PlaySpeedMode = "slowest" | "slow" | "normal" | "fast" | "layer";

const CONTINUOUS_SEGMENTS_PER_SEC: Record<Exclude<PlaySpeedMode, "layer">, number> = {
  slowest: 12,
  slow: 45,
  normal: 140,
  fast: 450,
};

const LAYER_STEP_INTERVAL_MS = 550;

interface StudioState {
  lang: Lang;
  generators: GeneratorEntry[];
  machines: MachineProfile[];
  materials: MaterialProfile[];
  selectedGeneratorId: string;
  selectedMachineId: string;
  selectedMaterialId: string;
  secondaryMaterialId: string;
  paramsByGenerator: Record<string, Record<string, number | boolean | string>>;
  svgOutline: string;
  mesh: (ImportedMesh & { name: string }) | null;
  heatmapMode: HeatmapMode;
  playSpeed: PlaySpeedMode;
  lastIr: ToolpathIR | null;
  lastSpecJson: string;
  lastMachineJson: string;
  lastMaterialsJson: string;
  lastLegendLabel: string;
  preflightStatus: "loading" | "ok" | "failed" | "error";
}

const DEFAULT_DEMO_OVERRIDES: Record<string, Record<string, number | boolean | string>> = {
  "nonplanar-vase": {
    height_mm: 28,
    base_radius_mm: 20,
    top_radius_mm: 24,
    wave_amplitude_mm: 1.4,
    wave_count: 4,
    twist_deg: 60,
    segments_per_rev: 36,
    layer_height_mm: 0.55,
    line_width_mm: 0.7,
    speed_mm_s: 35,
    bottom_layers: 1,
  },
  "strand-wall": {
    height_mm: 18,
    base_radius_mm: 22,
    top_radius_mm: 22,
    rounds: 2,
    fields_per_rev: 8,
    twist_deg: 30,
    line_width_mm: 0.7,
    speed_mm_s: 28,
    bottom_layers: 1,
  },
  "hybrid-vessel": {
    height_mm: 36,
    base_radius_mm: 20,
    top_radius_mm: 23,
    cross_section: "squircle",
    transition_z_mm: 15,
    wave_amplitude_mm: 0.8,
    wave_count: 4,
    row_height_mm: 1.6,
    fields_per_rev: 12,
    rounds: 2,
    top_rim_layers: 2,
    twist_deg: 35,
    layer_height_mm: 0.4,
    line_width_mm: 0.65,
    speed_mm_s: 30,
    bottom_layers: 1,
  },
};

function buildDefaultParams(entry: GeneratorEntry): Record<string, number | boolean | string> {
  const out: Record<string, number | boolean | string> = {};
  for (const field of entry.schema.fields) {
    out[field.key] = field.param_type.default;
  }
  const overrides = DEFAULT_DEMO_OVERRIDES[entry.metadata.id];
  if (overrides) {
    Object.assign(out, overrides);
  }
  return out;
}

function formatDuration(seconds: number): string {
  if (!Number.isFinite(seconds) || seconds <= 0) return "0 s";
  const m = Math.floor(seconds / 60);
  const s = Math.round(seconds % 60);
  return m > 0 ? `${m}m ${s}s` : `${s}s`;
}

function downloadBlob(bytes: Uint8Array | string, filename: string, mime: string): void {
  const blobPart: BlobPart = typeof bytes === "string" ? bytes : new Uint8Array(bytes);
  const blob = new Blob([blobPart], { type: mime });
  const url = URL.createObjectURL(blob);
  const a = document.createElement("a");
  a.href = url;
  a.download = filename;
  document.body.appendChild(a);
  a.click();
  a.remove();
  URL.revokeObjectURL(url);
}

async function bootstrap(): Promise<void> {
  const versionBadge = $<HTMLSpanElement>("version-badge");
  const langDeBtn = $<HTMLButtonElement>("lang-de-btn");
  const langEnBtn = $<HTMLButtonElement>("lang-en-btn");
  const preflightBadge = $<HTMLSpanElement>("preflight-badge");
  const generatorSelect = $<HTMLSelectElement>("generator-select");
  const machineSelect = $<HTMLSelectElement>("machine-select");
  const materialSelect = $<HTMLSelectElement>("material-select");
  const secondaryField = $<HTMLDivElement>("secondary-material-field");
  const secondarySelect = $<HTMLSelectElement>("secondary-material-select");
  const paramsContainer = $<HTMLDivElement>("params-container");
  const svgInput = $<HTMLTextAreaElement>("svg-outline-input");
  const dropzone = $<HTMLLabelElement>("profile-dropzone");
  const profileInput = $<HTMLInputElement>("profile-file-input");
  const meshCard = $<HTMLElement>("mesh-card");
  const meshInput = $<HTMLInputElement>("mesh-file-input");
  const meshDropzone = $<HTMLLabelElement>("mesh-dropzone");
  const meshStatus = $<HTMLDivElement>("mesh-status");
  const profileStatus = $<HTMLDivElement>("profile-status");
  const heatmapSelect = $<HTMLSelectElement>("heatmap-select");
  const legendRange = $<HTMLSpanElement>("legend-range");
  const toggleTravel = $<HTMLInputElement>("toggle-travel");
  const resetViewBtn = $<HTMLButtonElement>("reset-view-btn");
  const playBtn = $<HTMLButtonElement>("play-btn");
  const prevLayerBtn = $<HTMLButtonElement>("prev-layer-btn");
  const nextLayerBtn = $<HTMLButtonElement>("next-layer-btn");
  const playSpeedSelect = $<HTMLSelectElement>("play-speed");
  const scrubber = $<HTMLInputElement>("scrubber");
  const scrubberLabel = $<HTMLSpanElement>("scrubber-label");
  const kpiSegments = $<HTMLElement>("kpi-segments");
  const kpiTime = $<HTMLElement>("kpi-time");
  const kpiFilament = $<HTMLElement>("kpi-filament");
  const kpiFlow = $<HTMLElement>("kpi-flow");
  const findingsList = $<HTMLDivElement>("findings-list");
  const relatedProjects = $<HTMLDivElement>("related-projects");
  const exportGcodeBtn = $<HTMLButtonElement>("export-gcode-btn");
  const export3mfBtn = $<HTMLButtonElement>("export-3mf-btn");
  const exportStlBtn = $<HTMLButtonElement>("export-stl-btn");
  const exportGlbBtn = $<HTMLButtonElement>("export-glb-btn");
  const exportSpecBtn = $<HTMLButtonElement>("export-spec-btn");

  const viewer = new ToolpathViewer($<HTMLDivElement>("canvas-host"));

  const state: StudioState = {
    lang: detectInitialLang(),
    generators: [],
    machines: [],
    materials: [],
    selectedGeneratorId: "nonplanar-vase",
    selectedMachineId: "generic-klipper",
    selectedMaterialId: "pla",
    secondaryMaterialId: "pla",
    paramsByGenerator: {},
    svgOutline: "",
    mesh: null,
    heatmapMode: "flow",
    playSpeed: "normal",
    lastIr: null,
    lastSpecJson: "",
    lastMachineJson: "",
    lastMaterialsJson: "",
    lastLegendLabel: "—",
    preflightStatus: "loading",
  };

  let playing = false;
  let playRaf = 0;
  let playCursor = 0;
  let lastFrameTs = 0;
  let layerAccumMs = 0;

  function updateScrubberReadout(visibleCount: number): void {
    const total = viewer.getTotalExtrudeSegments();
    const stops = viewer.getLayerStops();
    const locale = state.lang === "de" ? "de-DE" : "en-US";
    const layerCount = Math.max(stops.length, 1);
    let activeLayer = 1;
    if (stops.length > 0) {
      const idx = stops.findIndex((stop) => visibleCount <= stop);
      activeLayer = idx >= 0 ? idx + 1 : stops.length;
    }
    scrubberLabel.textContent = `${t(state.lang, "layerWord")} ${activeLayer}/${layerCount} · ${visibleCount.toLocaleString(locale)} / ${total.toLocaleString(locale)} ${t(state.lang, "segWord")}`;
  }

  function setVisibleSegmentCount(count: number): void {
    const total = viewer.getTotalExtrudeSegments();
    const clamped = Math.max(0, Math.min(total, Math.round(count)));
    playCursor = clamped;
    scrubber.value = String(clamped);
    viewer.setVisibleSegments(clamped);
    updateScrubberReadout(clamped);
  }

  function updatePlayButtonLabel(): void {
    playBtn.textContent = t(state.lang, playing ? "pause" : "play");
  }

  function stopPlayback(): void {
    if (!playing) return;
    playing = false;
    cancelAnimationFrame(playRaf);
    updatePlayButtonLabel();
  }

  function currentLayerIndex(visibleCount: number): number {
    const stops = viewer.getLayerStops();
    if (stops.length === 0) return -1;
    const idx = stops.findIndex((s) => visibleCount <= s);
    return idx >= 0 ? idx : stops.length - 1;
  }

  function stepLayer(delta: -1 | 1): void {
    stopPlayback();
    const stops = viewer.getLayerStops();
    const total = viewer.getTotalExtrudeSegments();
    if (stops.length === 0 || total === 0) return;

    const cur = Math.round(Number(scrubber.value));
    if (delta > 0) {
      const nextStop = stops.find((s) => s > cur);
      setVisibleSegmentCount(nextStop ?? total);
    } else {
      const curIdx = currentLayerIndex(cur);
      if (curIdx <= 0) {
        setVisibleSegmentCount(0);
      } else {
        setVisibleSegmentCount(stops[curIdx - 1]);
      }
    }
  }

  function startPlayback(): void {
    const total = viewer.getTotalExtrudeSegments();
    if (total === 0) return;
    if (Number(scrubber.value) >= total) {
      setVisibleSegmentCount(0);
    } else {
      playCursor = Number(scrubber.value);
    }
    playing = true;
    lastFrameTs = performance.now();
    layerAccumMs = 0;
    updatePlayButtonLabel();

    const tick = (now: number): void => {
      if (!playing) return;
      const dtMs = Math.min(Math.max(now - lastFrameTs, 0), 100);
      lastFrameTs = now;
      const maxSegs = viewer.getTotalExtrudeSegments();
      if (maxSegs === 0) {
        stopPlayback();
        return;
      }

      if (state.playSpeed === "layer") {
        layerAccumMs += dtMs;
        if (layerAccumMs >= LAYER_STEP_INTERVAL_MS) {
          layerAccumMs = 0;
          const stops = viewer.getLayerStops();
          const cur = Math.round(playCursor);
          const nextStop = stops.find((s) => s > cur);
          if (nextStop !== undefined) {
            setVisibleSegmentCount(nextStop);
          } else {
            setVisibleSegmentCount(stops[0] ?? maxSegs);
          }
        }
      } else {
        const rate = CONTINUOUS_SEGMENTS_PER_SEC[state.playSpeed];
        playCursor += (rate * dtMs) / 1000;
        if (playCursor > maxSegs) {
          playCursor = 1;
        }
        const whole = Math.min(maxSegs, Math.max(1, Math.round(playCursor)));
        scrubber.value = String(whole);
        viewer.setVisibleSegments(whole);
        updateScrubberReadout(whole);
      }

      playRaf = requestAnimationFrame(tick);
    };

    playRaf = requestAnimationFrame(tick);
  }

  function togglePlayback(): void {
    if (playing) {
      stopPlayback();
    } else {
      startPlayback();
    }
  }

  function renderFindings(): void {
    const ir = state.lastIr;
    if (!ir) return;
    findingsList.innerHTML = "";
    for (const f of ir.diagnostics.findings.slice(0, 25)) {
      const div = document.createElement("div");
      div.className = `finding finding-${f.severity}`;
      div.textContent = `[${f.code}] ${f.message}`;
      findingsList.appendChild(div);
    }
    if (ir.diagnostics.findings.length > 25) {
      const more = document.createElement("div");
      more.className = "finding finding-info";
      more.textContent = `… +${ir.diagnostics.findings.length - 25} ${t(state.lang, "moreFindings")}`;
      findingsList.appendChild(more);
    }
  }

  function updatePreflightBadge(): void {
    if (state.preflightStatus === "loading") {
      preflightBadge.className = "status-badge status-ok";
      preflightBadge.textContent = t(state.lang, "loadingWasm");
    } else if (state.preflightStatus === "ok") {
      preflightBadge.className = "status-badge status-ok";
      preflightBadge.textContent = t(state.lang, "preflightOk");
    } else if (state.preflightStatus === "failed") {
      preflightBadge.className = "status-badge status-err";
      preflightBadge.textContent = t(state.lang, "preflightFailed");
    } else {
      preflightBadge.className = "status-badge status-err";
      preflightBadge.textContent = t(state.lang, "preflightError");
    }
  }

  function applyStaticTranslations(): void {
    document.documentElement.lang = state.lang;
    document.title = t(state.lang, "pageTitle");
    langDeBtn.classList.toggle("active", state.lang === "de");
    langEnBtn.classList.toggle("active", state.lang === "en");

    for (const el of document.querySelectorAll<HTMLElement>("[data-i18n]")) {
      const key = el.dataset.i18n as UiKey | undefined;
      if (key) {
        el.textContent = t(state.lang, key);
      }
    }
    for (const el of document.querySelectorAll<HTMLElement>("[data-tooltip-i18n]")) {
      const key = el.dataset.tooltipI18n as UiKey | undefined;
      if (key) {
        el.dataset.tooltip = t(state.lang, key);
      }
    }

    prevLayerBtn.title = t(state.lang, "prevLayerTitle");
    nextLayerBtn.title = t(state.lang, "nextLayerTitle");
    svgInput.placeholder =
      state.lang === "de"
        ? "z. B. M -22 -22 L 22 -22 L 22 22 L -22 22 Z"
        : "e.g. M -22 -22 L 22 -22 L 22 22 L -22 22 Z";

    legendRange.textContent =
      state.heatmapMode === "role" ? t(state.lang, "rolesLegend") : state.lastLegendLabel;
    updatePlayButtonLabel();
    updatePreflightBadge();
    updateScrubberReadout(Number(scrubber.value) || 0);
  }

  function populateSelectors(): void {
    generatorSelect.innerHTML = "";
    for (const g of state.generators) {
      const opt = document.createElement("option");
      opt.value = g.metadata.id;
      opt.textContent = `${translateGeneratorName(state.lang, g.metadata.id, g.metadata.name)} (${g.metadata.id})`;
      generatorSelect.appendChild(opt);
    }
    generatorSelect.value = state.selectedGeneratorId;

    machineSelect.innerHTML = "";
    for (const m of state.machines) {
      const opt = document.createElement("option");
      opt.value = m.id;
      opt.textContent = `${m.name} (${m.dialect})`;
      machineSelect.appendChild(opt);
    }
    machineSelect.value = state.selectedMachineId;

    materialSelect.innerHTML = "";
    secondarySelect.innerHTML = "";
    for (const mat of state.materials) {
      const opt1 = document.createElement("option");
      opt1.value = mat.id;
      opt1.textContent = `${mat.name} (${mat.nozzle_temp_c}°C)`;
      materialSelect.appendChild(opt1);

      const opt2 = opt1.cloneNode(true) as HTMLOptionElement;
      secondarySelect.appendChild(opt2);
    }
    materialSelect.value = state.selectedMaterialId;
    secondarySelect.value = state.secondaryMaterialId;
  }

  function currentMachine(): MachineProfile {
    return state.machines.find((m) => m.id === state.selectedMachineId) ?? state.machines[0];
  }

  function syncSecondaryVisibility(): void {
    const machine = currentMachine();
    const isDual = (machine?.extruders?.length ?? 1) > 1;
    secondaryField.hidden = !isDual;
  }

  let debounceTimer = 0;
  function scheduleGenerate(refitCamera = false): void {
    window.clearTimeout(debounceTimer);
    debounceTimer = window.setTimeout(() => runGenerate(refitCamera), 110);
  }

  function renderParamForm(): void {
    const entry = state.generators.find((g) => g.metadata.id === state.selectedGeneratorId);
    if (!entry) return;
    const values = state.paramsByGenerator[entry.metadata.id];
    paramsContainer.innerHTML = "";

    const grouped = new Map<string, ParameterField[]>();
    for (const field of entry.schema.fields) {
      const list = grouped.get(field.group) ?? [];
      list.push(field);
      grouped.set(field.group, list);
    }

    for (const [groupName, fields] of grouped) {
      const groupEl = document.createElement("div");
      groupEl.className = "param-group";
      const heading = document.createElement("div");
      heading.className = "param-group-title";
      heading.textContent = translateGroup(state.lang, groupName);
      groupEl.appendChild(heading);

      for (const field of fields) {
        const wrapper = document.createElement("div");
        wrapper.className = "field";
        wrapper.dataset.tooltip = translateParamDescription(
          state.lang,
          field.key,
          field.description
        );

        const labelText = translateParamLabel(state.lang, field.key, field.label);
        const makeHelpDot = (): HTMLSpanElement => {
          const dot = document.createElement("span");
          dot.className = "help-dot";
          dot.textContent = "?";
          dot.setAttribute("aria-hidden", "true");
          return dot;
        };

        const pt = field.param_type;
        if (pt.kind === "boolean") {
          const label = document.createElement("label");
          label.className = "checkbox-row";
          const cb = document.createElement("input");
          cb.type = "checkbox";
          cb.checked = Boolean(values[field.key]);
          cb.addEventListener("change", () => {
            values[field.key] = cb.checked;
            scheduleGenerate(false);
          });
          label.appendChild(cb);
          label.appendChild(document.createTextNode(labelText));
          label.appendChild(makeHelpDot());
          wrapper.appendChild(label);
        } else if (pt.kind === "enum") {
          const label = document.createElement("label");
          const left = document.createElement("span");
          left.className = "field-label-left";
          left.appendChild(document.createTextNode(labelText));
          left.appendChild(makeHelpDot());
          label.appendChild(left);
          const sel = document.createElement("select");
          for (const option of pt.options) {
            const o = document.createElement("option");
            o.value = option;
            o.textContent = translateEnumOption(state.lang, option);
            sel.appendChild(o);
          }
          sel.value = String(values[field.key] ?? pt.default);
          sel.addEventListener("change", () => {
            values[field.key] = sel.value;
            scheduleGenerate(false);
          });
          wrapper.appendChild(label);
          wrapper.appendChild(sel);
        } else {
          const label = document.createElement("label");
          const left = document.createElement("span");
          left.className = "field-label-left";
          left.appendChild(document.createTextNode(labelText));
          left.appendChild(makeHelpDot());
          label.appendChild(left);
          if (field.unit) {
            const u = document.createElement("span");
            u.className = "field-unit";
            u.textContent = field.unit;
            label.appendChild(u);
          }

          const row = document.createElement("div");
          row.className = "range-row";
          const slider = document.createElement("input");
          slider.type = "range";
          slider.min = String(pt.min);
          slider.max = String(pt.max);
          slider.step = pt.kind === "float" ? String(pt.step) : "1";

          const num = document.createElement("input");
          num.type = "number";
          num.min = String(pt.min);
          num.max = String(pt.max);
          num.step = slider.step;

          const curVal = Number(values[field.key] ?? pt.default);
          slider.value = String(curVal);
          num.value = String(curVal);

          const commit = (raw: string): void => {
            const parsed = Number(raw);
            if (!Number.isFinite(parsed)) return;
            const clamped = Math.max(pt.min, Math.min(pt.max, parsed));
            const finalVal = pt.kind === "integer" ? Math.round(clamped) : clamped;
            values[field.key] = finalVal;
            slider.value = String(finalVal);
            num.value = String(finalVal);
            scheduleGenerate(false);
          };

          slider.addEventListener("input", () => commit(slider.value));
          num.addEventListener("change", () => commit(num.value));

          row.appendChild(slider);
          row.appendChild(num);
          wrapper.appendChild(label);
          wrapper.appendChild(row);
        }

        groupEl.appendChild(wrapper);
      }

      paramsContainer.appendChild(groupEl);
    }
  }

  function buildInputs(): { specJson: string; machineJson: string; materialsJson: string } {
    const machine = currentMachine();
    const matPrimary =
      state.materials.find((m) => m.id === state.selectedMaterialId) ?? state.materials[0];
    const matSecondary =
      state.materials.find((m) => m.id === state.secondaryMaterialId) ?? matPrimary;

    const toolAssignments: ToolAssignment[] = [
      {
        tool_id: 0,
        material_profile_id: matPrimary.id,
        temp_offset_c: 0,
        flow_multiplier: 1,
      },
    ];
    const mats: MaterialProfile[] = [matPrimary];

    if ((machine.extruders?.length ?? 1) > 1) {
      toolAssignments.push({
        tool_id: 1,
        material_profile_id: matSecondary.id,
        temp_offset_c: 0,
        flow_multiplier: 1,
      });
      if (matSecondary.id !== matPrimary.id) {
        mats.push(matSecondary);
      }
    }

    const trimmedSvg = state.svgOutline.trim();
    let geometryInputs: ProjectSpec["geometry_inputs"] = trimmedSvg
      ? [{ kind: "svg_path", role: "outline", svg_path_d: trimmedSvg }]
      : null;
    if (isMeshGenerator(state.selectedGeneratorId) && state.mesh) {
      geometryInputs = [
        {
          kind: "mesh",
          role: "body",
          body: state.mesh.name,
          positions_mm: state.mesh.positions_mm,
          triangles: state.mesh.triangles,
        },
      ];
    }
    const spec: ProjectSpec = {
      schema_version: "1.0.0",
      project_name: `ArcWeave Studio (${state.selectedGeneratorId})`,
      generator_id: state.selectedGeneratorId,
      params: { ...state.paramsByGenerator[state.selectedGeneratorId] },
      geometry_inputs: geometryInputs,
      machine_profile_id: machine.id,
      plate_type: null,
      tool_assignments: toolAssignments,
      output_target: "gcode3mf",
      safety: {
        collision_check: true,
        auto_layer_time_slowdown: true,
        auto_flow_throttle: true,
        max_segments_limit: 250_000,
      },
    };

    return {
      specJson: JSON.stringify(spec),
      machineJson: JSON.stringify(machine),
      materialsJson: JSON.stringify(mats),
    };
  }

  function isMeshGenerator(id: string): boolean {
    return id.startsWith("mesh-");
  }

  function syncMeshVisibility(): void {
    meshCard.hidden = !isMeshGenerator(state.selectedGeneratorId);
  }

  function showMeshStatus(): void {
    if (!state.mesh) {
      meshStatus.hidden = true;
      return;
    }
    const { min, max } = state.mesh.bounds_mm;
    const size = [0, 1, 2].map((i) => (max[i] - min[i]).toFixed(1)).join(" × ");
    const locale = state.lang === "de" ? "de-DE" : "en-US";
    meshStatus.hidden = false;
    meshStatus.className = "finding finding-info";
    meshStatus.textContent = `${t(state.lang, "meshLoadedMsg")} '${state.mesh.name}': ${size} mm, ${state.mesh.triangles.length.toLocaleString(locale)} ${t(state.lang, "meshTriangles")}`;
  }

  async function handleMeshImport(file: File): Promise<void> {
    try {
      const buf = new Uint8Array(await file.arrayBuffer());
      const mesh = JSON.parse(import_stl_mesh_json(buf)) as ImportedMesh;
      state.mesh = { ...mesh, name: file.name.replace(/\.stl$/i, "") };
      showMeshStatus();
      runGenerate(true);
    } catch (err) {
      meshStatus.hidden = false;
      meshStatus.className = "finding finding-error";
      meshStatus.textContent = `${t(state.lang, "meshFailedMsg")}: ${
        err instanceof Error ? err.message : String(err)
      }`;
    }
  }

  function runGenerate(refitCamera: boolean): void {
    stopPlayback();
    if (isMeshGenerator(state.selectedGeneratorId) && !state.mesh) {
      state.lastIr = null;
      state.preflightStatus = "error";
      updatePreflightBadge();
      for (const btn of [exportGcodeBtn, export3mfBtn, exportStlBtn, exportGlbBtn]) {
        btn.disabled = true;
      }
      findingsList.innerHTML = "";
      const div = document.createElement("div");
      div.className = "finding finding-info";
      div.textContent = t(state.lang, "meshMissingMsg");
      findingsList.appendChild(div);
      return;
    }
    const { specJson, machineJson, materialsJson } = buildInputs();
    state.lastSpecJson = specJson;
    state.lastMachineJson = machineJson;
    state.lastMaterialsJson = materialsJson;

    try {
      const ir = JSON.parse(
        generate_ir_json(specJson, machineJson, materialsJson)
      ) as ToolpathIR;
      state.lastIr = ir;

      const range = viewer.setToolpath(ir, state.heatmapMode, refitCamera);
      state.lastLegendLabel = range.label;
      legendRange.textContent =
        state.heatmapMode === "role" ? t(state.lang, "rolesLegend") : range.label;

      const totalExt = viewer.getTotalExtrudeSegments();
      scrubber.min = "0";
      scrubber.max = String(Math.max(totalExt, 1));
      setVisibleSegmentCount(totalExt);

      const s = ir.diagnostics.summary;
      const locale = state.lang === "de" ? "de-DE" : "en-US";
      kpiSegments.textContent = s.segment_count.toLocaleString(locale);
      kpiTime.textContent = formatDuration(s.estimated_time_s);
      kpiFilament.textContent = `${s.total_filament_g.toFixed(2)} g`;
      kpiFlow.textContent = `${s.max_volumetric_flow_mm3_s.toFixed(2)} mm³/s`;

      if (ir.diagnostics.ok) {
        state.preflightStatus = "ok";
        exportGcodeBtn.disabled = false;
        export3mfBtn.disabled = false;
      } else {
        state.preflightStatus = "failed";
        exportGcodeBtn.disabled = true;
        export3mfBtn.disabled = true;
      }
      updatePreflightBadge();
      renderFindings();

      exportStlBtn.disabled = false;
      exportGlbBtn.disabled = false;
    } catch (err) {
      state.preflightStatus = "error";
      updatePreflightBadge();
      exportGcodeBtn.disabled = true;
      export3mfBtn.disabled = true;
      findingsList.innerHTML = "";
      const div = document.createElement("div");
      div.className = "finding finding-error";
      div.textContent = err instanceof Error ? err.message : String(err);
      findingsList.appendChild(div);
    }
  }

  function applyLanguage(nextLang: Lang): void {
    state.lang = nextLang;
    saveLang(nextLang);
    applyStaticTranslations();
    populateSelectors();
    renderParamForm();
    renderRelatedProjects(relatedProjects, state.lang);
    renderFindings();
    showMeshStatus();
    if (state.lastIr) {
      const s = state.lastIr.diagnostics.summary;
      const locale = state.lang === "de" ? "de-DE" : "en-US";
      kpiSegments.textContent = s.segment_count.toLocaleString(locale);
    }
  }

  async function handleProfileImport(file: File): Promise<void> {
    try {
      const buf = new Uint8Array(await file.arrayBuffer());
      const res = JSON.parse(import_profile_json(buf)) as ImportedProfileResponse;
      const existingIdx = state.machines.findIndex((m) => m.id === res.profile.id);
      if (existingIdx >= 0) {
        state.machines[existingIdx] = res.profile;
      } else {
        state.machines.unshift(res.profile);
      }
      state.selectedMachineId = res.profile.id;
      populateSelectors();
      syncSecondaryVisibility();

      profileStatus.hidden = false;
      profileStatus.className = "finding finding-info";
      profileStatus.textContent = `${t(state.lang, "importedMsg")} '${res.profile.name}' (${res.profile.dialect}${
        res.warnings.length ? `, ${res.warnings.length} ${t(state.lang, "warningWord")}` : ""
      })`;
      runGenerate(true);
    } catch (err) {
      profileStatus.hidden = false;
      profileStatus.className = "finding finding-error";
      profileStatus.textContent = `${t(state.lang, "importFailedMsg")}: ${
        err instanceof Error ? err.message : String(err)
      }`;
    }
  }

  applyStaticTranslations();
  renderRelatedProjects(relatedProjects, state.lang);
  attachTooltipSystem();

  await init();
  versionBadge.textContent = `v${arcweave_version()} WASM`;

  state.generators = JSON.parse(list_generators_json()) as GeneratorEntry[];
  const presets = JSON.parse(list_presets_json()) as PresetCatalog;
  state.machines = presets.machines;
  state.materials = presets.materials;
  state.selectedGeneratorId = state.generators[0]?.metadata.id ?? "nonplanar-vase";
  state.selectedMachineId = state.machines[0]?.id ?? "generic-klipper";
  state.selectedMaterialId = state.materials[0]?.id ?? "pla";
  state.secondaryMaterialId = state.materials[1]?.id ?? state.materials[0]?.id ?? "pla";

  for (const gen of state.generators) {
    state.paramsByGenerator[gen.metadata.id] = buildDefaultParams(gen);
  }

  langDeBtn.addEventListener("click", () => applyLanguage("de"));
  langEnBtn.addEventListener("click", () => applyLanguage("en"));

  generatorSelect.addEventListener("change", () => {
    state.selectedGeneratorId = generatorSelect.value;
    syncMeshVisibility();
    renderParamForm();
    runGenerate(true);
  });

  machineSelect.addEventListener("change", () => {
    state.selectedMachineId = machineSelect.value;
    syncSecondaryVisibility();
    runGenerate(false);
  });

  materialSelect.addEventListener("change", () => {
    state.selectedMaterialId = materialSelect.value;
    runGenerate(false);
  });

  secondarySelect.addEventListener("change", () => {
    state.secondaryMaterialId = secondarySelect.value;
    runGenerate(false);
  });

  svgInput.addEventListener("input", () => {
    state.svgOutline = svgInput.value;
    scheduleGenerate(false);
  });

  meshInput.addEventListener("change", () => {
    const file = meshInput.files?.[0];
    if (file) {
      void handleMeshImport(file);
    }
  });
  meshDropzone.addEventListener("dragover", (ev) => {
    ev.preventDefault();
    meshDropzone.classList.add("drag-over");
  });
  meshDropzone.addEventListener("dragleave", () => meshDropzone.classList.remove("drag-over"));
  meshDropzone.addEventListener("drop", (ev) => {
    ev.preventDefault();
    meshDropzone.classList.remove("drag-over");
    const file = ev.dataTransfer?.files?.[0];
    if (file) {
      void handleMeshImport(file);
    }
  });

  profileInput.addEventListener("change", () => {
    const file = profileInput.files?.[0];
    if (file) {
      void handleProfileImport(file);
    }
  });

  dropzone.addEventListener("dragover", (ev) => {
    ev.preventDefault();
    dropzone.classList.add("drag-over");
  });
  dropzone.addEventListener("dragleave", () => dropzone.classList.remove("drag-over"));
  dropzone.addEventListener("drop", (ev) => {
    ev.preventDefault();
    dropzone.classList.remove("drag-over");
    const file = ev.dataTransfer?.files?.[0];
    if (file) {
      void handleProfileImport(file);
    }
  });

  heatmapSelect.addEventListener("change", () => {
    state.heatmapMode = heatmapSelect.value as HeatmapMode;
    const range = viewer.setHeatmapMode(state.heatmapMode);
    state.lastLegendLabel = range.label;
    legendRange.textContent =
      state.heatmapMode === "role" ? t(state.lang, "rolesLegend") : range.label;
  });

  toggleTravel.addEventListener("change", () => {
    viewer.setShowTravel(toggleTravel.checked);
  });

  resetViewBtn.addEventListener("click", () => viewer.resetCamera());

  playSpeedSelect.addEventListener("change", () => {
    state.playSpeed = playSpeedSelect.value as PlaySpeedMode;
    layerAccumMs = 0;
  });

  scrubber.addEventListener("input", () => {
    stopPlayback();
    setVisibleSegmentCount(Number(scrubber.value));
  });

  playBtn.addEventListener("click", () => togglePlayback());
  prevLayerBtn.addEventListener("click", () => stepLayer(-1));
  nextLayerBtn.addEventListener("click", () => stepLayer(1));
  viewer.setOnCanvasClick(() => togglePlayback());

  window.addEventListener("keydown", (ev) => {
    const active = document.activeElement?.tagName;
    if (active === "INPUT" || active === "TEXTAREA" || active === "SELECT") {
      return;
    }
    if (ev.code === "Space") {
      ev.preventDefault();
      togglePlayback();
    } else if (ev.code === "ArrowLeft") {
      ev.preventDefault();
      stepLayer(-1);
    } else if (ev.code === "ArrowRight") {
      ev.preventDefault();
      stepLayer(1);
    }
  });

  exportGcodeBtn.addEventListener("click", () => {
    const bytes = export_gcode_bytes(
      state.lastSpecJson,
      state.lastMachineJson,
      state.lastMaterialsJson
    );
    downloadBlob(bytes, `arcweave-${state.selectedGeneratorId}.gcode`, "text/plain");
  });

  export3mfBtn.addEventListener("click", () => {
    const bytes = export_gcode3mf_bytes(
      state.lastSpecJson,
      state.lastMachineJson,
      state.lastMaterialsJson
    );
    downloadBlob(
      bytes,
      `arcweave-${state.selectedGeneratorId}.gcode.3mf`,
      "application/vnd.ms-package.3dmanufacturing-3dmodel+xml"
    );
  });

  exportStlBtn.addEventListener("click", () => {
    const bytes = export_stl_bytes(
      state.lastSpecJson,
      state.lastMachineJson,
      state.lastMaterialsJson
    );
    downloadBlob(bytes, `arcweave-${state.selectedGeneratorId}.stl`, "model/stl");
  });

  exportGlbBtn.addEventListener("click", () => {
    const bytes = export_glb_bytes(
      state.lastSpecJson,
      state.lastMachineJson,
      state.lastMaterialsJson
    );
    downloadBlob(bytes, `arcweave-${state.selectedGeneratorId}.glb`, "model/gltf-binary");
  });

  exportSpecBtn.addEventListener("click", () => {
    downloadBlob(
      JSON.stringify(JSON.parse(state.lastSpecJson), null, 2),
      `arcweave-${state.selectedGeneratorId}-spec.json`,
      "application/json"
    );
  });

  populateSelectors();
  syncSecondaryVisibility();
  syncMeshVisibility();
  renderParamForm();
  runGenerate(true);
}

function renderRelatedProjects(container: HTMLElement, lang: Lang): void {
  container.innerHTML = "";
  for (const item of RELATED_PROJECTS) {
    const a = document.createElement("a");
    a.className = "project-link";
    a.href = item.url;
    a.target = "_blank";
    a.rel = "noopener noreferrer";

    const left = document.createElement("div");
    const title = document.createElement("strong");
    title.textContent = item.title[lang];
    const sub = document.createElement("small");
    sub.textContent = item.subtitle[lang];
    left.appendChild(title);
    left.appendChild(sub);
    a.appendChild(left);

    if (item.badge) {
      const badge = document.createElement("span");
      badge.className = "pill";
      badge.textContent = item.badge[lang];
      a.appendChild(badge);
    }

    container.appendChild(a);
  }
}

function attachTooltipSystem(): void {
  const tooltip = $<HTMLDivElement>("studio-tooltip");
  let activeTarget: HTMLElement | null = null;
  let showTimer = 0;

  const hide = (): void => {
    window.clearTimeout(showTimer);
    activeTarget = null;
    tooltip.hidden = true;
  };

  const positionTooltip = (target: HTMLElement): void => {
    const rect = target.getBoundingClientRect();
    const tipRect = tooltip.getBoundingClientRect();
    const margin = 10;

    let left: number;
    let top: number;

    if (target.closest(".sidebar") && rect.right + tipRect.width + 20 < window.innerWidth) {
      left = rect.right + 10;
      top = rect.top + 0.5 * (rect.height - tipRect.height);
    } else if (target.closest(".bottom-bar")) {
      left = rect.left + 0.5 * (rect.width - tipRect.width);
      top = rect.top - tipRect.height - 8;
    } else {
      left = rect.left + 0.5 * (rect.width - tipRect.width);
      top = rect.bottom + 8;
    }

    left = Math.max(margin, Math.min(window.innerWidth - tipRect.width - margin, left));
    top = Math.max(margin, Math.min(window.innerHeight - tipRect.height - margin, top));

    tooltip.style.left = `${Math.round(left)}px`;
    tooltip.style.top = `${Math.round(top)}px`;
  };

  const show = (target: HTMLElement, delayMs: number): void => {
    const text = target.dataset.tooltip?.trim();
    if (!text) return;
    window.clearTimeout(showTimer);
    activeTarget = target;
    showTimer = window.setTimeout(() => {
      if (activeTarget !== target) return;
      tooltip.textContent = text;
      tooltip.hidden = false;
      positionTooltip(target);
    }, delayMs);
  };

  document.addEventListener("pointerover", (ev) => {
    const raw = ev.target as Element | null;
    const target = raw?.closest<HTMLElement>("[data-tooltip]") ?? null;
    if (!target) {
      hide();
      return;
    }
    if (target === activeTarget && !tooltip.hidden) {
      return;
    }
    const immediate = Boolean(raw?.closest(".help-dot"));
    show(target, immediate ? 20 : 90);
  });

  document.addEventListener("pointerout", (ev) => {
    const related = (ev.relatedTarget as Element | null)?.closest<HTMLElement>("[data-tooltip]") ?? null;
    if (related === activeTarget) return;
    hide();
  });

  document.addEventListener("focusin", (ev) => {
    const target = (ev.target as Element | null)?.closest<HTMLElement>("[data-tooltip]") ?? null;
    if (target) {
      show(target, 60);
    }
  });

  document.addEventListener("focusout", (ev) => {
    const related = (ev.relatedTarget as Element | null)?.closest<HTMLElement>("[data-tooltip]") ?? null;
    if (related === activeTarget) return;
    hide();
  });

  window.addEventListener("scroll", hide, true);
}

void bootstrap().catch((err) => {
  const badge = document.getElementById("preflight-badge");
  if (badge) {
    badge.className = "status-badge status-err";
    badge.textContent = t(detectInitialLang(), "initFailed");
  }
  const list = document.getElementById("findings-list");
  if (list) {
    const div = document.createElement("div");
    div.className = "finding finding-error";
    div.textContent = err instanceof Error ? err.message : String(err);
    list.appendChild(div);
  }
});
