use std::collections::BTreeMap;

use arcweave_core::model::{
    DiagnosticFinding, DiagnosticSummary, GeometryInput, GeometryRole, MachineProfile,
    MaterialProfile, OutputTarget, ProjectSpec, SafetyOptions, ToolAssignment, SCHEMA_VERSION,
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
    pub use_design_dimensions: Option<bool>,
    pub custom_machine_json: Option<String>,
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

    if let Some(v) = params.height_mm {
        map.insert("height_mm".into(), json!(v));
    }
    if let Some(v) = params.base_radius_mm {
        map.insert("base_radius_mm".into(), json!(v));
    }
    if let Some(v) = params.top_radius_mm {
        map.insert("top_radius_mm".into(), json!(v));
    }
    if let Some(v) = &params.profile_shape {
        map.insert("profile_shape".into(), json!(v));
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

    let geometry_inputs = if let Some(svg) = params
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
        safety: saved_spec
            .map(|s| s.safety.clone())
            .unwrap_or_else(SafetyOptions::default),
    };

    Ok((spec, machine, materials, derived_from_design))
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
        spec: spec.clone(),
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExportFailure {
    InvalidInput(String),
    UnsupportedSlot(String),
}

#[cfg(test)]
mod tests {
    use super::*;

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
            build_spec_and_profiles(&params, bounds, None, None).unwrap();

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
            build_spec_and_profiles(&params, None, None, None).unwrap();
        assert_eq!(spec.tool_assignments.len(), 2);
        let diag = run_diagnostics(&spec, &machine, &materials, false).unwrap();
        assert!(diag.ok, "unexpected findings: {:?}", diag.findings);
    }
}
