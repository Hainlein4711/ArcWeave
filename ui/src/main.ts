import "./styles.css";
import init, {
  arcweave_version,
  export_gcode3mf_bytes,
  export_gcode_bytes,
  export_glb_bytes,
  export_stl_bytes,
  generate_ir_json,
  import_profile_json,
  list_generators_json,
  list_presets_json,
} from "./wasm/arcweave_wasm.js";
import { RELATED_PROJECTS } from "./projects";
import type {
  GeneratorEntry,
  HeatmapMode,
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

interface StudioState {
  generators: GeneratorEntry[];
  machines: MachineProfile[];
  materials: MaterialProfile[];
  selectedGeneratorId: string;
  selectedMachineId: string;
  selectedMaterialId: string;
  secondaryMaterialId: string;
  paramsByGenerator: Record<string, Record<string, number | boolean | string>>;
  svgOutline: string;
  heatmapMode: HeatmapMode;
  lastIr: ToolpathIR | null;
  lastSpecJson: string;
  lastMachineJson: string;
  lastMaterialsJson: string;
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
  const blobPart: BlobPart =
    typeof bytes === "string" ? bytes : new Uint8Array(bytes);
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
  const profileStatus = $<HTMLDivElement>("profile-status");
  const heatmapSelect = $<HTMLSelectElement>("heatmap-select");
  const legendRange = $<HTMLSpanElement>("legend-range");
  const toggleTravel = $<HTMLInputElement>("toggle-travel");
  const resetViewBtn = $<HTMLButtonElement>("reset-view-btn");
  const playBtn = $<HTMLButtonElement>("play-btn");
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

  renderRelatedProjects(relatedProjects);

  const viewer = new ToolpathViewer($<HTMLDivElement>("canvas-host"));

  await init();
  versionBadge.textContent = `v${arcweave_version()} WASM`;

  const generators = JSON.parse(list_generators_json()) as GeneratorEntry[];
  const presets = JSON.parse(list_presets_json()) as PresetCatalog;

  const paramsByGenerator: Record<string, Record<string, number | boolean | string>> = {};
  for (const gen of generators) {
    paramsByGenerator[gen.metadata.id] = buildDefaultParams(gen);
  }

  const state: StudioState = {
    generators,
    machines: presets.machines,
    materials: presets.materials,
    selectedGeneratorId: generators[0]?.metadata.id ?? "nonplanar-vase",
    selectedMachineId: presets.machines[0]?.id ?? "generic-klipper",
    selectedMaterialId: presets.materials[0]?.id ?? "pla",
    secondaryMaterialId: presets.materials[1]?.id ?? presets.materials[0]?.id ?? "pla",
    paramsByGenerator,
    svgOutline: "",
    heatmapMode: "flow",
    lastIr: null,
    lastSpecJson: "",
    lastMachineJson: "",
    lastMaterialsJson: "",
  };

  function populateSelectors(): void {
    generatorSelect.innerHTML = "";
    for (const g of state.generators) {
      const opt = document.createElement("option");
      opt.value = g.metadata.id;
      opt.textContent = `${g.metadata.name} (${g.metadata.id})`;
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
    return (
      state.machines.find((m) => m.id === state.selectedMachineId) ?? state.machines[0]
    );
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
      heading.textContent = groupName;
      groupEl.appendChild(heading);

      for (const field of fields) {
        const wrapper = document.createElement("div");
        wrapper.className = "field";
        wrapper.title = field.description;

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
          label.appendChild(document.createTextNode(field.label));
          wrapper.appendChild(label);
        } else if (pt.kind === "enum") {
          const label = document.createElement("label");
          label.textContent = field.label;
          const sel = document.createElement("select");
          for (const option of pt.options) {
            const o = document.createElement("option");
            o.value = option;
            o.textContent = option;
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
          label.textContent = field.label;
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
    const spec: ProjectSpec = {
      schema_version: "1.0.0",
      project_name: `ArcWeave Studio (${state.selectedGeneratorId})`,
      generator_id: state.selectedGeneratorId,
      params: { ...state.paramsByGenerator[state.selectedGeneratorId] },
      geometry_inputs: trimmedSvg
        ? [{ kind: "svg_path", role: "outline", svg_path_d: trimmedSvg }]
        : null,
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

  function runGenerate(refitCamera: boolean): void {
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
      legendRange.textContent = range.label;

      const s = ir.diagnostics.summary;
      kpiSegments.textContent = s.segment_count.toLocaleString();
      kpiTime.textContent = formatDuration(s.estimated_time_s);
      kpiFilament.textContent = `${s.total_filament_g.toFixed(2)} g`;
      kpiFlow.textContent = `${s.max_volumetric_flow_mm3_s.toFixed(2)} mm³/s`;

      scrubber.value = "100";
      viewer.setVisibleFraction(1);
      scrubberLabel.textContent = `${s.segment_count} / ${s.segment_count} seg`;

      if (ir.diagnostics.ok) {
        preflightBadge.className = "status-badge status-ok";
        preflightBadge.textContent = "Preflight OK";
        exportGcodeBtn.disabled = false;
        export3mfBtn.disabled = false;
      } else {
        preflightBadge.className = "status-badge status-err";
        preflightBadge.textContent = "Preflight Failed";
        exportGcodeBtn.disabled = true;
        export3mfBtn.disabled = true;
      }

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
        more.textContent = `… and ${ir.diagnostics.findings.length - 25} more findings`;
        findingsList.appendChild(more);
      }
      exportStlBtn.disabled = false;
      exportGlbBtn.disabled = false;
    } catch (err) {
      preflightBadge.className = "status-badge status-err";
      preflightBadge.textContent = "Error";
      exportGcodeBtn.disabled = true;
      export3mfBtn.disabled = true;
      findingsList.innerHTML = "";
      const div = document.createElement("div");
      div.className = "finding finding-error";
      div.textContent = err instanceof Error ? err.message : String(err);
      findingsList.appendChild(div);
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
      profileStatus.textContent = `Imported '${res.profile.name}' (${res.profile.dialect}${
        res.warnings.length ? `, ${res.warnings.length} warning(s)` : ""
      })`;
      runGenerate(true);
    } catch (err) {
      profileStatus.hidden = false;
      profileStatus.className = "finding finding-error";
      profileStatus.textContent = `Profile import failed: ${
        err instanceof Error ? err.message : String(err)
      }`;
    }
  }

  generatorSelect.addEventListener("change", () => {
    state.selectedGeneratorId = generatorSelect.value;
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
    legendRange.textContent = viewer.setHeatmapMode(state.heatmapMode).label;
  });

  toggleTravel.addEventListener("change", () => {
    viewer.setShowTravel(toggleTravel.checked);
  });

  resetViewBtn.addEventListener("click", () => viewer.resetCamera());

  scrubber.addEventListener("input", () => {
    const frac = Number(scrubber.value) / 100;
    viewer.setVisibleFraction(frac);
    const total = state.lastIr?.diagnostics.summary.segment_count ?? 0;
    scrubberLabel.textContent = `${Math.round(total * frac)} / ${total} seg`;
  });

  let playing = false;
  let playRaf = 0;
  const stepPlayback = (): void => {
    if (!playing) return;
    let next = Number(scrubber.value) + 0.65;
    if (next > 100) next = 1;
    scrubber.value = String(next);
    const frac = next / 100;
    viewer.setVisibleFraction(frac);
    const total = state.lastIr?.diagnostics.summary.segment_count ?? 0;
    scrubberLabel.textContent = `${Math.round(total * frac)} / ${total} seg`;
    playRaf = requestAnimationFrame(stepPlayback);
  };

  playBtn.addEventListener("click", () => {
    playing = !playing;
    playBtn.textContent = playing ? "Pause" : "Play";
    if (playing) {
      if (Number(scrubber.value) >= 100) scrubber.value = "1";
      playRaf = requestAnimationFrame(stepPlayback);
    } else {
      cancelAnimationFrame(playRaf);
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
  renderParamForm();
  runGenerate(true);
}

function renderRelatedProjects(container: HTMLElement): void {
  container.innerHTML = "";
  for (const item of RELATED_PROJECTS) {
    const a = document.createElement("a");
    a.className = "project-link";
    a.href = item.url;
    a.target = "_blank";
    a.rel = "noopener noreferrer";

    const left = document.createElement("div");
    const title = document.createElement("strong");
    title.textContent = item.title;
    const sub = document.createElement("small");
    sub.textContent = item.subtitle;
    left.appendChild(title);
    left.appendChild(sub);
    a.appendChild(left);

    if (item.badge) {
      const badge = document.createElement("span");
      badge.className = "pill";
      badge.textContent = item.badge;
      a.appendChild(badge);
    }

    container.appendChild(a);
  }
}

void bootstrap().catch((err) => {
  const badge = document.getElementById("preflight-badge");
  if (badge) {
    badge.className = "status-badge status-err";
    badge.textContent = "Init Failed";
  }
  const list = document.getElementById("findings-list");
  if (list) {
    const div = document.createElement("div");
    div.className = "finding finding-error";
    div.textContent = err instanceof Error ? err.message : String(err);
    list.appendChild(div);
  }
});
