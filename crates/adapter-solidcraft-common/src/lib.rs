pub mod panel;
pub mod preview;

use std::collections::BTreeMap;

use arcweave_core::model::{
    DiagnosticFinding, DiagnosticSummary, GeometryInput, GeometryRole, MachineProfile,
    MaterialProfile, OutputTarget, ProjectSpec, ToolAssignment, SCHEMA_VERSION,
};
use arcweave_core::{find_machine_preset, find_material_preset, run_pipeline};
use arcweave_formats::{
    ContainerPacker, DialectWriter, Gcode3mfPacker, GenericDialectWriter, GlbMeshExporter,
    MeshExportOptions, MeshExporter, StlMeshExporter,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

const MAX_FINDINGS_IN_REPLY: usize = 50;

/// Flat JSON parameters passed from SolidCraft's plugin form or slot options.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PluginParams {
    pub generator: Option<String>,
    pub machine_preset: Option<String>,
    pub material_preset: Option<String>,
    pub secondary_material_preset: Option<String>,
    pub height_mm: Option<f64>,
    pub base_radius_mm: Option<f64>,
    pub top_radius_mm: Option<f64>,
    pub profile_shape: Option<String>,
    pub cross_section: Option<String>,
    pub section_lobes: Option<u32>,
    pub nonplanar_start_z_mm: Option<f64>,
    pub flat_top_rim: Option<bool>,
    pub transition_z_mm: Option<f64>,
    pub top_rim_layers: Option<u32>,
    pub wave_amplitude_mm: Option<f64>,
    pub wave_count: Option<u32>,
    pub twist_deg: Option<f64>,
    pub rounds: Option<u32>,
    pub fields_per_rev: Option<u32>,
    pub layer_height_mm: Option<f64>,
    pub line_width_mm: Option<f64>,
    pub speed_mm_s: Option<f64>,
    pub bottom_layers: Option<u32>,
    pub segments_per_rev: Option<u32>,
    pub svg_outline: Option<String>,
    pub sketch_name: Option<String>,
    pub use_design_dimensions: Option<bool>,
    pub use_saved_config: Option<bool>,
    pub custom_machine_json: Option<String>,
    pub mesh_body_pick: Option<Vec<Value>>,
    pub mesh_body: Option<String>,
    pub mesh_tolerance_mm: Option<f64>,
    pub point_spacing_mm: Option<f64>,
    pub wall_count: Option<u32>,
    pub top_layers: Option<u32>,
    pub infill_percent: Option<u32>,
    pub max_top_slope_deg: Option<f64>,
    pub brim_width_mm: Option<f64>,
    pub dome_shape: Option<String>,
    pub top_hole_radius_mm: Option<f64>,
    pub ripple_amplitude_mm: Option<f64>,
    pub ripple_count: Option<u32>,
    pub wall_layers: Option<u32>,
    pub top_pattern: Option<String>,
}

impl PluginParams {
    pub fn from_json_str(raw: &str) -> Result<Self, String> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Ok(Self::default());
        }
        serde_json::from_str::<Self>(trimmed).map_err(|e| format!("invalid params JSON: {e}"))
    }
}

/// Overall bounding box dimensions `[dx, dy, dz]` in mm derived from SolidCraft's `inspect.measure`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DesignBounds {
    pub size_mm: [f64; 3],
}

/// Parses SolidCraft's `inspect.measure` JSON response and returns combined `[dx, dy, dz]` in mm,
/// or `None` when the open design has no measured bodies.
pub fn parse_design_bounds(measure_json: &str) -> Option<DesignBounds> {
    let val: Value = serde_json::from_str(measure_json).ok()?;
    let bodies = val.get("bodies")?.as_array()?;
    if bodies.is_empty() {
        return None;
    }

    let mut min_pt = [f64::INFINITY; 3];
    let mut max_pt = [f64::NEG_INFINITY; 3];
    let mut found_any = false;

    for body in bodies {
        let Some(bbox) = body.get("bbox") else {
            continue;
        };
        if let Some((bmin, bmax)) = extract_bbox_pair(bbox) {
            for i in 0..3 {
                min_pt[i] = min_pt[i].min(bmin[i]);
                max_pt[i] = max_pt[i].max(bmax[i]);
            }
            found_any = true;
        }
    }

    if !found_any {
        return None;
    }

    let size_mm = [
        (max_pt[0] - min_pt[0]).max(0.0),
        (max_pt[1] - min_pt[1]).max(0.0),
        (max_pt[2] - min_pt[2]).max(0.0),
    ];
    if size_mm[0] > 0.5 && size_mm[1] > 0.5 && size_mm[2] > 0.5 {
        Some(DesignBounds { size_mm })
    } else {
        None
    }
}

fn extract_bbox_pair(bbox: &Value) -> Option<([f64; 3], [f64; 3])> {
    if let (Some(min_arr), Some(max_arr)) = (bbox.get("min"), bbox.get("max")) {
        return Some((parse_vec3(min_arr)?, parse_vec3(max_arr)?));
    }
    if let Some(arr) = bbox.as_array()
        && arr.len() == 2
    {
        return Some((parse_vec3(&arr[0])?, parse_vec3(&arr[1])?));
    }
    None
}

fn parse_vec3(v: &Value) -> Option<[f64; 3]> {
    let arr = v.as_array()?;
    if arr.len() != 3 {
        return None;
    }
    Some([arr[0].as_f64()?, arr[1].as_f64()?, arr[2].as_f64()?])
}

/// Parses SolidCraft's `sketch.inspect` JSON response into an ordered XY-plane outline (`[x, y, 0.0]`).
/// Prefers `profiles_3d[0]` when present and falls back to `points` (skipping the fixed `"origin"` anchor).
pub fn parse_sketch_outline(sketch_json: &str) -> Option<Vec<[f64; 3]>> {
    let val: Value = serde_json::from_str(sketch_json).ok()?;

    if let Some(profiles) = val.get("profiles_3d").and_then(|v| v.as_array())
        && let Some(first_loop) = profiles.first().and_then(|v| v.as_array())
    {
        let pts: Vec<[f64; 3]> = first_loop.iter().filter_map(parse_point_any).collect();
        if pts.len() >= 3 {
            return Some(pts);
        }
    }

    if let Some(points) = val.get("points").and_then(|v| v.as_array()) {
        let mut pts: Vec<[f64; 3]> = Vec::new();
        for p in points {
            if p.get("id").and_then(|v| v.as_str()) == Some("origin") {
                continue;
            }
            let coord = p
                .get("world")
                .and_then(parse_point_any)
                .or_else(|| p.get("at").and_then(parse_point_any))
                .or_else(|| parse_point_any(p));
            if let Some(pt) = coord {
                let duplicate = pts.last().is_some_and(|prev| {
                    (prev[0] - pt[0]).abs() < 1e-6 && (prev[1] - pt[1]).abs() < 1e-6
                });
                if !duplicate {
                    pts.push(pt);
                }
            }
        }
        if pts.len() >= 3 {
            return Some(pts);
        }
    }

    None
}

fn parse_point_any(v: &Value) -> Option<[f64; 3]> {
    if let Some(arr) = v.as_array() {
        if arr.len() >= 3 {
            return Some([arr[0].as_f64()?, arr[1].as_f64()?, arr[2].as_f64()?]);
        }
        if arr.len() == 2 {
            return Some([arr[0].as_f64()?, arr[1].as_f64()?, 0.0]);
        }
    }
    if let Some(obj) = v.as_object() {
        let x = obj.get("x")?.as_f64()?;
        let y = obj.get("y")?.as_f64()?;
        let z = obj.get("z").and_then(|v| v.as_f64()).unwrap_or(0.0);
        return Some([x, y, z]);
    }
    None
}

/// Compact diagnostic reply well below SolidCraft's 1 MiB command response limit.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiagnosticsPayload {
    pub ok: bool,
    pub generator_id: String,
    pub machine_id: String,
    pub material_id: String,
    pub derived_from_design: bool,
    pub summary: DiagnosticSummary,
    pub findings: Vec<DiagnosticFinding>,
    pub findings_truncated: bool,
    pub spec: ProjectSpec,
}

/// Builds a validated `ProjectSpec`, `MachineProfile`, and `MaterialProfile` list from optional
/// saved design storage, SolidCraft dialog parameters, and optional measured CAD bounds.
pub fn build_spec_and_profiles(
    params: &PluginParams,
    design_bounds: Option<DesignBounds>,
    saved_spec: Option<&ProjectSpec>,
    custom_machine: Option<MachineProfile>,
    sketch_outline: Option<Vec<[f64; 3]>>,
) -> Result<(ProjectSpec, MachineProfile, Vec<MaterialProfile>, bool), String> {
    let generator_id = params
        .generator
        .clone()
        .or_else(|| saved_spec.map(|s| s.generator_id.clone()))
        .unwrap_or_else(|| "nonplanar-vase".to_string());

    let machine = if let Some(raw_custom) = params
        .custom_machine_json
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        serde_json::from_str::<MachineProfile>(raw_custom)
            .map_err(|e| format!("invalid custom_machine_json: {e}"))?
    } else if let Some(stored_machine) = custom_machine {
        stored_machine
    } else {
        let machine_id = params
            .machine_preset
            .as_deref()
            .or_else(|| saved_spec.map(|s| s.machine_profile_id.as_str()))
            .unwrap_or("generic-klipper");
        find_machine_preset(machine_id)
            .ok_or_else(|| format!("unknown machine preset '{machine_id}'"))?
    };

    let material_id = params
        .material_preset
        .as_deref()
        .or_else(|| {
            saved_spec
                .and_then(|s| s.tool_assignments.first())
                .map(|t| t.material_profile_id.as_str())
        })
        .unwrap_or("pla")
        .to_string();
    let material = find_material_preset(&material_id)
        .ok_or_else(|| format!("unknown material preset '{material_id}'"))?;

    let mut map: BTreeMap<String, Value> = saved_spec
        .map(|s| s.params.clone())
        .unwrap_or_default();

    let mut derived_from_design = false;
    if params.use_design_dimensions.unwrap_or(false)
        && let Some(bounds) = design_bounds
    {
        let radius = (bounds.size_mm[0].min(bounds.size_mm[1]) * 0.5).clamp(5.0, 200.0);
        let height = bounds.size_mm[2].clamp(4.0, 400.0);
        map.insert("height_mm".into(), json!(height));
        map.insert("base_radius_mm".into(), json!(radius));
        map.insert("top_radius_mm".into(), json!(radius));
        derived_from_design = true;
    }

    if !derived_from_design {
        if let Some(v) = params.height_mm {
            map.insert("height_mm".into(), json!(v));
        }
        if let Some(v) = params.base_radius_mm {
            map.insert("base_radius_mm".into(), json!(v));
        }
        if let Some(v) = params.top_radius_mm {
            map.insert("top_radius_mm".into(), json!(v));
        }
    }
    if let Some(v) = &params.profile_shape {
        map.insert("profile_shape".into(), json!(v));
    }
    if let Some(v) = &params.cross_section {
        map.insert("cross_section".into(), json!(v));
    }
    if let Some(v) = params.section_lobes {
        map.insert("section_lobes".into(), json!(v));
    }
    if let Some(v) = params.nonplanar_start_z_mm {
        map.insert("nonplanar_start_z_mm".into(), json!(v));
    }
    if let Some(v) = params.flat_top_rim {
        map.insert("flat_top_rim".into(), json!(v));
    }
    if let Some(v) = params.transition_z_mm {
        map.insert("transition_z_mm".into(), json!(v));
    }
    if let Some(v) = params.top_rim_layers {
        map.insert("top_rim_layers".into(), json!(v));
    }
    if let Some(v) = params.wave_amplitude_mm {
        map.insert("wave_amplitude_mm".into(), json!(v));
    }
    if let Some(v) = params.wave_count {
        map.insert("wave_count".into(), json!(v));
    }
    if let Some(v) = params.twist_deg {
        map.insert("twist_deg".into(), json!(v));
    }
    if let Some(v) = params.rounds {
        map.insert("rounds".into(), json!(v));
    }
    if let Some(v) = params.fields_per_rev {
        map.insert("fields_per_rev".into(), json!(v));
    }
    if let Some(v) = params.layer_height_mm {
        map.insert("layer_height_mm".into(), json!(v));
    }
    if let Some(v) = params.line_width_mm {
        map.insert("line_width_mm".into(), json!(v));
    }
    if let Some(v) = params.speed_mm_s {
        map.insert("speed_mm_s".into(), json!(v));
    }
    if let Some(v) = params.bottom_layers {
        map.insert("bottom_layers".into(), json!(v));
    }
    if let Some(v) = params.segments_per_rev {
        map.insert("segments_per_rev".into(), json!(v));
    }
    if let Some(v) = params.point_spacing_mm {
        map.insert("point_spacing_mm".into(), json!(v));
    }
    if let Some(v) = params.wall_count {
        map.insert("wall_count".into(), json!(v));
    }
    if let Some(v) = params.top_layers {
        map.insert("top_layers".into(), json!(v));
    }
    if let Some(v) = params.infill_percent {
        map.insert("infill_percent".into(), json!(v));
    }
    if let Some(v) = params.max_top_slope_deg {
        map.insert("max_top_slope_deg".into(), json!(v));
    }
    if let Some(v) = params.brim_width_mm {
        map.insert("brim_width_mm".into(), json!(v));
    }
    if let Some(v) = &params.dome_shape {
        map.insert("dome_shape".into(), json!(v));
    }
    if let Some(v) = params.top_hole_radius_mm {
        map.insert("top_hole_radius_mm".into(), json!(v));
    }
    if let Some(v) = params.ripple_amplitude_mm {
        map.insert("ripple_amplitude_mm".into(), json!(v));
    }
    if let Some(v) = params.ripple_count {
        map.insert("ripple_count".into(), json!(v));
    }
    if let Some(v) = params.wall_layers {
        map.insert("wall_layers".into(), json!(v));
    }
    if let Some(v) = &params.top_pattern {
        map.insert("top_pattern".into(), json!(v));
    }

    let geometry_inputs = if is_mesh_generator(&generator_id) {
        // The mesh itself is attached by the host adapter (`attach_body_mesh`).
        mesh_body_name(params, saved_spec).map(|body| {
            vec![GeometryInput::Mesh {
                role: GeometryRole::Body,
                body: Some(body),
                positions_mm: Vec::new(),
                triangles: Vec::new(),
            }]
        })
    } else if let Some(svg) = params
        .svg_outline
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(vec![GeometryInput::SvgPath {
            role: GeometryRole::Outline,
            svg_path_d: svg.to_string(),
            scale_mm_per_unit: 1.0,
        }])
    } else if let Some(points_mm) = sketch_outline.filter(|pts| pts.len() >= 3) {
        Some(vec![GeometryInput::Polyline3d {
            role: GeometryRole::Outline,
            closed: true,
            points_mm,
        }])
    } else {
        saved_spec.and_then(|s| s.geometry_inputs.clone())
    };

    let mut tool_assignments = vec![ToolAssignment {
        tool_id: 0,
        material_profile_id: material.id.clone(),
        temp_offset_c: 0.0,
        flow_multiplier: 1.0,
    }];
    let mut materials = vec![material];

    if let Some(sec_id) = params
        .secondary_material_preset
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        && machine.extruders.iter().any(|e| e.tool_id == 1)
    {
        let sec_mat = find_material_preset(sec_id)
            .ok_or_else(|| format!("unknown secondary material preset '{sec_id}'"))?;
        tool_assignments.push(ToolAssignment {
            tool_id: 1,
            material_profile_id: sec_mat.id.clone(),
            temp_offset_c: 0.0,
            flow_multiplier: 1.0,
        });
        if !materials.iter().any(|m| m.id == sec_mat.id) {
            materials.push(sec_mat);
        }
    }

    let spec = ProjectSpec {
        schema_version: SCHEMA_VERSION.to_string(),
        project_name: saved_spec
            .and_then(|s| s.project_name.clone())
            .or_else(|| Some("SolidCraft ArcWeave Design".to_string())),
        generator_id,
        params: map,
        geometry_inputs,
        machine_profile_id: machine.id.clone(),
        plate_type: saved_spec.and_then(|s| s.plate_type.clone()),
        tool_assignments,
        output_target: saved_spec
            .map(|s| s.output_target)
            .unwrap_or(OutputTarget::Gcode3mf),
        safety: saved_spec.map(|s| s.safety.clone()).unwrap_or_default(),
    };

    Ok((spec, machine, materials, derived_from_design))
}

/// The companion plugin that writes G-code and 3MF from what ArcWeave configures.
pub const EXPORTER_PLUGIN: &str = "arcweave-export";
pub const EXPORTER_URL: &str = "https://workshop.solidcraft.io/plugin/hainlein/arcweave-export";
/// Shown in the log and given to scripts and agents in each reply's `next_step`.
pub const EXPORTER_HINT: &str = "Next: File › Export › ArcWeave Non-Planar G-code / 3MF. This needs the companion plugin ArcWeave Exporter from the SolidCraft Workshop.";

/// Adds `next_step` to a reply object, so a script or an agent that never sees the log still
/// learns that G-code export needs ArcWeave Exporter. Anything but an object is left as it is.
pub fn with_next_step(mut reply: Value) -> Value {
    if let Some(object) = reply.as_object_mut() {
        object.insert(
            "next_step".into(),
            json!({ "plugin": EXPORTER_PLUGIN, "url": EXPORTER_URL, "message": EXPORTER_HINT }),
        );
    }
    reply
}

/// Runs the ArcWeave pipeline and produces a compact diagnostic summary payload.
pub fn run_diagnostics(
    spec: &ProjectSpec,
    machine: &MachineProfile,
    materials: &[MaterialProfile],
    derived_from_design: bool,
) -> Result<DiagnosticsPayload, String> {
    let ir = run_pipeline(spec, machine, materials).map_err(|e| e.to_string())?;
    let total_findings = ir.diagnostics.findings.len();
    let findings = ir
        .diagnostics
        .findings
        .into_iter()
        .take(MAX_FINDINGS_IN_REPLY)
        .collect();

    Ok(DiagnosticsPayload {
        ok: ir.diagnostics.ok,
        generator_id: spec.generator_id.clone(),
        machine_id: machine.id.clone(),
        material_id: materials
            .first()
            .map(|m| m.id.clone())
            .unwrap_or_default(),
        derived_from_design,
        summary: ir.diagnostics.summary,
        findings,
        findings_truncated: total_findings > MAX_FINDINGS_IN_REPLY,
        spec: spec_without_mesh_data(spec),
    })
}

/// Generates serialized bytes for the requested SolidCraft export slot (`gcode`, `gcode3mf`, `strand-stl`).
pub fn export_bytes(
    slot: &str,
    spec: &ProjectSpec,
    machine: &MachineProfile,
    materials: &[MaterialProfile],
) -> Result<Vec<u8>, ExportFailure> {
    let ir = run_pipeline(spec, machine, materials)
        .map_err(|e| ExportFailure::InvalidInput(e.to_string()))?;
    if !ir.diagnostics.ok {
        let first_err = ir
            .diagnostics
            .findings
            .iter()
            .map(|f| format!("{}: {}", f.code, f.message))
            .collect::<Vec<_>>()
            .join("; ");
        return Err(ExportFailure::InvalidInput(format!(
            "preflight validation failed: {first_err}"
        )));
    }

    match slot {
        "gcode" => GenericDialectWriter::for_machine(machine)
            .write_gcode(&ir, machine, materials)
            .map_err(|e| ExportFailure::InvalidInput(e.to_string())),
        "gcode3mf" => {
            let gcode = GenericDialectWriter::for_machine(machine)
                .write_gcode(&ir, machine, materials)
                .map_err(|e| ExportFailure::InvalidInput(e.to_string()))?;
            Gcode3mfPacker
                .pack(&gcode, &ir, machine)
                .map_err(|e| ExportFailure::InvalidInput(e.to_string()))
        }
        "strand-stl" => StlMeshExporter
            .export_mesh(&ir, &MeshExportOptions::default())
            .map_err(|e| ExportFailure::InvalidInput(e.to_string())),
        "strand-glb" => GlbMeshExporter
            .export_mesh(&ir, &MeshExportOptions::default())
            .map_err(|e| ExportFailure::InvalidInput(e.to_string())),
        other => Err(ExportFailure::UnsupportedSlot(format!(
            "unsupported export slot '{other}'"
        ))),
    }
}

pub const SAVED_SPEC_NOTE_PREFIX: &str = "ARCWEAVE_SPEC_V1\n";

/// Encodes a [`ProjectSpec`] for storage in a hidden SolidCraft design note.
pub fn encode_spec_note(spec: &ProjectSpec) -> Result<String, String> {
    let json = serde_json::to_string(&spec_without_mesh_data(spec))
        .map_err(|e| format!("failed to serialize ArcWeave spec note: {e}"))?;
    Ok(format!("{SAVED_SPEC_NOTE_PREFIX}{json}"))
}

/// Extracts the most recently created ArcWeave spec note `(note_id, ProjectSpec)` from `note.list` JSON.
pub fn parse_spec_from_notes_json(notes_json: &str) -> Option<(Value, ProjectSpec)> {
    let val: Value = serde_json::from_str(notes_json).ok()?;
    let notes = val.get("notes")?.as_array()?;
    for note in notes.iter().rev() {
        let Some(text) = note.get("text").and_then(|v| v.as_str()) else {
            continue;
        };
        let Some(payload) = text.strip_prefix(SAVED_SPEC_NOTE_PREFIX) else {
            continue;
        };
        if let Ok(spec) = serde_json::from_str::<ProjectSpec>(payload.trim()) {
            let id = note.get("id").cloned().unwrap_or(Value::Null);
            return Some((id, spec));
        }
    }
    None
}

/// Generator id of the CAD-body spiral vase.
pub const MESH_VASE_ID: &str = "mesh-vase";
/// Generator id of the CAD-body solid print with non-planar top layers.
pub const MESH_TOP_ID: &str = "mesh-nonplanar-top";

/// True for generators that read a CAD body mesh via `model.mesh`.
pub fn is_mesh_generator(id: &str) -> bool {
    id == MESH_VASE_ID || id == MESH_TOP_ID
}

/// The body to read for a mesh generator: from the form, else from the saved spec.
pub fn mesh_body_name(params: &PluginParams, saved_spec: Option<&ProjectSpec>) -> Option<String> {
    params
        .mesh_body_pick
        .as_deref()
        .and_then(|picks| picks.first())
        .and_then(|pick| pick.get("name").and_then(Value::as_str))
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or_else(|| {
            params
                .mesh_body
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
        })
        .or_else(|| {
            saved_spec?.geometry_inputs.iter().flatten().find_map(|g| match g {
                GeometryInput::Mesh { body, .. } => body.clone(),
                _ => None,
            })
        })
}

/// Body name and chord tolerance for SolidCraft's `model.mesh` when `spec` needs a mesh.
///
/// Without a tolerance from the form it is derived from the body's largest dimension: the
/// host refuses meshes above 16384 triangles and aborts the whole plugin call, so the guess
/// errs coarse (0.05 mm up to 120 mm, growing linearly beyond).
pub fn mesh_request(
    spec: &ProjectSpec,
    params: &PluginParams,
    body_bounds: Option<DesignBounds>,
) -> Option<(String, f64)> {
    if !is_mesh_generator(&spec.generator_id) {
        return None;
    }
    let body = spec.geometry_inputs.iter().flatten().find_map(|g| match g {
        GeometryInput::Mesh { body, .. } => body.clone(),
        _ => None,
    })?;
    let tol = params.mesh_tolerance_mm.filter(|t| t.is_finite() && *t > 0.0).unwrap_or_else(|| {
        let max_dim = body_bounds
            .map(|b| b.size_mm.iter().copied().fold(0.0, f64::max))
            .unwrap_or(120.0);
        (0.05 * max_dim / 120.0).max(0.05)
    });
    Some((body, tol))
}

/// Puts the reply of `model.mesh` into the spec's mesh input.
pub fn attach_body_mesh(spec: &mut ProjectSpec, mesh_json: &str) -> Result<(), String> {
    let mesh = arcweave_core::mesh::TriMesh::from_model_mesh_json(mesh_json).map_err(|e| e.to_string())?;
    for g in spec.geometry_inputs.iter_mut().flatten() {
        if let GeometryInput::Mesh { positions_mm, triangles, .. } = g {
            *positions_mm = mesh.positions;
            *triangles = mesh.triangles;
            return Ok(());
        }
    }
    Err("spec has no mesh input to attach to".into())
}

/// A copy of `spec` whose mesh inputs keep only the body name (for storage and replies).
pub fn spec_without_mesh_data(spec: &ProjectSpec) -> ProjectSpec {
    let mut out = spec.clone();
    for g in out.geometry_inputs.iter_mut().flatten() {
        if let GeometryInput::Mesh { positions_mm, triangles, .. } = g {
            positions_mm.clear();
            triangles.clear();
        }
    }
    out
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExportFailure {
    InvalidInput(String),
    UnsupportedSlot(String),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replies_name_the_exporter_as_next_step() {
        let reply = with_next_step(json!({"ok": true}));
        assert_eq!(reply["ok"], json!(true));
        assert_eq!(reply["next_step"]["plugin"], json!("arcweave-export"));
        assert_eq!(
            reply["next_step"]["url"],
            json!("https://workshop.solidcraft.io/plugin/hainlein/arcweave-export")
        );
        assert!(
            reply["next_step"]["message"]
                .as_str()
                .is_some_and(|m| m.contains("ArcWeave Exporter"))
        );
        // A reply that is not an object is left as it is.
        assert_eq!(with_next_step(json!([1])), json!([1]));
    }

    #[test]
    fn parses_empty_and_populated_inspect_measure() {
        assert_eq!(parse_design_bounds(r#"{"bodies":[],"body_count":0}"#), None);

        let sample = r#"{
            "bodies": [
                {"name": "Body1", "bbox": {"min": [-20.0, -15.0, 0.0], "max": [20.0, 15.0, 42.0]}}
            ],
            "body_count": 1
        }"#;
        let bounds = parse_design_bounds(sample).unwrap();
        assert_eq!(bounds.size_mm, [40.0, 30.0, 42.0]);
    }

    #[test]
    fn mesh_vase_attaches_mesh_exports_gcode_and_stores_only_the_body_name() {
        let params = PluginParams {
            generator: Some(MESH_VASE_ID.into()),
            mesh_body: Some("Zyl".into()),
            mesh_tolerance_mm: Some(0.0),
            bottom_layers: Some(1),
            ..Default::default()
        };
        let (mut spec, machine, materials, _) =
            build_spec_and_profiles(&params, None, None, None, None).unwrap();
        // Automatic tolerance: 0.05 mm up to 120 mm, coarser above.
        assert_eq!(mesh_request(&spec, &params, None), Some(("Zyl".into(), 0.05)));
        let big = Some(DesignBounds { size_mm: [240.0, 100.0, 50.0] });
        assert_eq!(mesh_request(&spec, &params, big).unwrap().1, 0.1);

        let raw = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../core/tests/fixtures/solidcraft_zyl_005.json"
        ))
        .unwrap();
        attach_body_mesh(&mut spec, &raw).unwrap();

        let diag = run_diagnostics(&spec, &machine, &materials, false).unwrap();
        assert!(diag.ok, "unexpected findings: {:?}", diag.findings);
        // Reply, storage and note carry the body name but not the triangles.
        let stored = serde_json::to_string(&diag.spec).unwrap();
        assert!(stored.contains("\"body\":\"Zyl\"") && stored.len() < 4096, "{}", stored.len());
        assert!(encode_spec_note(&spec).unwrap().len() < 4096);

        let gcode = export_bytes("gcode", &spec, &machine, &materials).unwrap();
        let text = String::from_utf8_lossy(&gcode);
        assert!(text.contains("Generated by ArcWeave"));
        assert!(text.lines().filter(|l| l.starts_with("G1")).count() > 10_000);

        // A saved spec brings the body back without the form field.
        let again = PluginParams { generator: Some(MESH_VASE_ID.into()), ..Default::default() };
        assert_eq!(mesh_body_name(&again, Some(&diag.spec)).as_deref(), Some("Zyl"));
    }

    #[test]
    fn mesh_nonplanar_top_maps_form_fields_and_exports_all_slots() {
        let params = PluginParams {
            generator: Some(MESH_TOP_ID.into()),
            mesh_body: Some("Kasten".into()),
            wall_count: Some(3),
            top_layers: Some(4),
            infill_percent: Some(20),
            max_top_slope_deg: Some(25.0),
            brim_width_mm: Some(3.0),
            layer_height_mm: Some(0.3),
            line_width_mm: Some(0.5),
            ..Default::default()
        };
        let (mut spec, machine, materials, _) =
            build_spec_and_profiles(&params, None, None, None, None).unwrap();
        for (k, v) in [("wall_count", json!(3)), ("top_layers", json!(4)), ("infill_percent", json!(20)), ("max_top_slope_deg", json!(25.0)), ("brim_width_mm", json!(3.0))] {
            assert_eq!(spec.params.get(k), Some(&v), "{k}");
        }
        assert_eq!(mesh_request(&spec, &params, None).map(|r| r.0).as_deref(), Some("Kasten"));
        let raw = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../core/tests/fixtures/solidcraft_kasten_005.json"
        ))
        .unwrap();
        attach_body_mesh(&mut spec, &raw).unwrap();
        let diag = run_diagnostics(&spec, &machine, &materials, false).unwrap();
        assert!(diag.ok, "unexpected findings: {:?}", diag.findings);
        for slot in ["gcode", "gcode3mf", "strand-stl", "strand-glb"] {
            let bytes = export_bytes(slot, &spec, &machine, &materials).unwrap();
            assert!(bytes.len() > 1000, "{slot}");
        }
    }

    #[test]
    fn builds_spec_with_design_dimensions_and_exports_all_slots() {
        let params = PluginParams {
            height_mm: None,
            use_design_dimensions: Some(true),
            wave_amplitude_mm: Some(1.0),
            wave_count: Some(4),
            segments_per_rev: Some(32),
            bottom_layers: Some(1),
            ..Default::default()
        };
        let bounds = Some(DesignBounds {
            size_mm: [36.0, 44.0, 12.0],
        });
        let (spec, machine, materials, derived) =
            build_spec_and_profiles(&params, bounds, None, None, None).unwrap();

        assert!(derived);
        assert_eq!(spec.params.get("height_mm").unwrap().as_f64().unwrap(), 12.0);
        assert_eq!(spec.params.get("base_radius_mm").unwrap().as_f64().unwrap(), 18.0);

        let diag = run_diagnostics(&spec, &machine, &materials, derived).unwrap();
        assert!(diag.ok, "unexpected findings: {:?}", diag.findings);
        assert!(diag.summary.segment_count > 100);

        let gcode = export_bytes("gcode", &spec, &machine, &materials).unwrap();
        assert!(String::from_utf8_lossy(&gcode).contains("Generated by ArcWeave"));

        let threemf = export_bytes("gcode3mf", &spec, &machine, &materials).unwrap();
        assert!(threemf.starts_with(b"PK\x03\x04"));

        let stl = export_bytes("strand-stl", &spec, &machine, &materials).unwrap();
        assert!(stl.len() > 84);

        let glb = export_bytes("strand-glb", &spec, &machine, &materials).unwrap();
        assert!(glb.starts_with(b"glTF"));

        assert!(matches!(
            export_bytes("unknown", &spec, &machine, &materials),
            Err(ExportFailure::UnsupportedSlot(_))
        ));
    }

    #[test]
    fn builds_strand_wall_dual_extruder_with_svg_outline() {
        let params = PluginParams {
            generator: Some("strand-wall".into()),
            machine_preset: Some("generic-dual-corexy".into()),
            material_preset: Some("petg".into()),
            secondary_material_preset: Some("pla".into()),
            height_mm: Some(12.0),
            fields_per_rev: Some(8),
            rounds: Some(2),
            bottom_layers: Some(1),
            svg_outline: Some("M -22 -22 L 22 -22 L 22 22 L -22 22 Z".into()),
            ..Default::default()
        };
        let (spec, machine, materials, _) =
            build_spec_and_profiles(&params, None, None, None, None).unwrap();
        assert_eq!(spec.tool_assignments.len(), 2);
        let diag = run_diagnostics(&spec, &machine, &materials, false).unwrap();
        assert!(diag.ok, "unexpected findings: {:?}", diag.findings);
    }

    #[test]
    fn derived_design_dimensions_take_precedence_over_form_defaults() {
        let params = PluginParams {
            use_design_dimensions: Some(true),
            height_mm: Some(60.0),
            base_radius_mm: Some(30.0),
            top_radius_mm: Some(38.0),
            ..Default::default()
        };
        let bounds = Some(DesignBounds {
            size_mm: [50.0, 70.0, 95.0],
        });
        let (spec, _, _, derived) =
            build_spec_and_profiles(&params, bounds, None, None, None).unwrap();
        assert!(derived);
        assert_eq!(spec.params.get("height_mm").unwrap().as_f64().unwrap(), 95.0);
        assert_eq!(spec.params.get("base_radius_mm").unwrap().as_f64().unwrap(), 25.0);
        assert_eq!(spec.params.get("top_radius_mm").unwrap().as_f64().unwrap(), 25.0);

        // When no bodies are measured, form defaults still apply.
        let (spec_fallback, _, _, derived_fallback) =
            build_spec_and_profiles(&params, None, None, None, None).unwrap();
        assert!(!derived_fallback);
        assert_eq!(spec_fallback.params.get("height_mm").unwrap().as_f64().unwrap(), 60.0);
        assert_eq!(spec_fallback.params.get("base_radius_mm").unwrap().as_f64().unwrap(), 30.0);
        assert_eq!(spec_fallback.params.get("top_radius_mm").unwrap().as_f64().unwrap(), 38.0);
    }

    #[test]
    fn parses_sketch_inspect_and_merges_saved_spec() {
        let sketch_json = r#"{
            "name": "Outline",
            "points": [
                {"id": "origin", "at": [0.0, 0.0], "world": [0.0, 0.0, 0.0]},
                {"id": "p1", "at": [-20.0, -20.0], "world": [-20.0, -20.0, 0.0]},
                {"id": "p2", "at": [20.0, -20.0], "world": [20.0, -20.0, 0.0]},
                {"id": "p3", "at": [20.0, 20.0], "world": [20.0, 20.0, 0.0]},
                {"id": "p4", "at": [-20.0, 20.0], "world": [-20.0, 20.0, 0.0]}
            ]
        }"#;
        let outline = parse_sketch_outline(sketch_json).unwrap();
        assert_eq!(outline.len(), 4);

        let saved_params = PluginParams {
            generator: Some("strand-wall".into()),
            height_mm: Some(14.0),
            fields_per_rev: Some(8),
            rounds: Some(2),
            bottom_layers: Some(1),
            ..Default::default()
        };
        let (saved_spec, _, _, _) =
            build_spec_and_profiles(&saved_params, None, None, None, Some(outline)).unwrap();

        let export_params = PluginParams::default();
        let (merged, _, _, _) =
            build_spec_and_profiles(&export_params, None, Some(&saved_spec), None, None).unwrap();
        assert_eq!(merged.generator_id, "strand-wall");
        assert!(merged.geometry_inputs.is_some());
        assert_eq!(merged.params.get("height_mm").unwrap().as_f64().unwrap(), 14.0);
    }

    #[test]
    fn roundtrips_hidden_spec_note() {
        let params = PluginParams {
            generator: Some("nonplanar-vase".into()),
            height_mm: Some(55.0),
            ..Default::default()
        };
        let (spec, _, _, _) = build_spec_and_profiles(&params, None, None, None, None).unwrap();
        let encoded = encode_spec_note(&spec).unwrap();
        assert!(encoded.starts_with(SAVED_SPEC_NOTE_PREFIX));

        let notes_reply = serde_json::json!({
            "notes": [
                { "id": 1, "anchor": [0.0, 0.0, 0.0], "hidden": true, "text": encoded }
            ]
        })
        .to_string();

        let (id, decoded) = parse_spec_from_notes_json(&notes_reply).unwrap();
        assert_eq!(id, serde_json::json!(1));
        assert_eq!(decoded.params.get("height_mm").unwrap().as_f64().unwrap(), 55.0);
    }
}
