wit_bindgen::generate!({
    path: "../adapter-solidcraft-common/wit",
    world: "command-plugin",
});

use arcweave_core::{MachineProfile, ProjectSpec, find_machine_preset};
use arcweave_solidcraft_common::{
    PluginParams, build_spec_and_profiles, encode_spec_note, parse_design_bounds,
    parse_sketch_outline, parse_spec_from_notes_json, run_diagnostics,
};
use craft::plugin::types::{FieldFailure, PluginError};
use craft::plugin::{clock, commands, control, log, user_storage};
use exports::craft::plugin::entry::Guest;
use serde_json::{Value, json};

const MAX_USER_PROFILE_BYTES: usize = 48 * 1024;

struct ArcWeaveCommandPlugin;

impl Guest for ArcWeaveCommandPlugin {
    fn execute(entry: String, params: String) -> Result<String, PluginError> {
        match entry.as_str() {
            "configure" => handle_configure(&params),
            "diagnostics" => handle_diagnostics(&params),
            "save-machine-profile" => handle_save_machine_profile(&params),
            "mesh-probe" => handle_mesh_probe(&params),
            other => Err(invalid_input("entry", format!("unknown entry '{other}'"))),
        }
    }
}

fn handle_configure(raw_params: &str) -> Result<String, PluginError> {
    let params = PluginParams::from_json_str(raw_params).map_err(|e| invalid_input("params", e))?;
    if control::cancelled() {
        return Err(PluginError::Cancelled);
    }
    control::progress(0.15, "Reading SolidCraft design state");

    let saved_spec = read_saved_spec();
    let design_bounds = if params.use_design_dimensions.unwrap_or(false) {
        read_design_bounds()
    } else {
        None
    };
    let sketch_outline = read_sketch_outline(params.sketch_name.as_deref());

    let custom_machine = load_custom_machine(params.machine_preset.as_deref())?;
    control::progress(0.45, "Generating non-planar toolpath & diagnostics");

    let (spec, machine, materials, derived) = build_spec_and_profiles(
        &params,
        design_bounds,
        saved_spec.as_ref(),
        custom_machine,
        sketch_outline,
    )
    .map_err(|e| invalid_input("params", e))?;

    let payload = run_diagnostics(&spec, &machine, &materials, derived)
        .map_err(|e| invalid_input("params", e))?;

    control::progress(0.85, "Saving ArcWeave specification in design");
    let storage_args = json!({ "document": payload.spec }).to_string();
    commands::run("storage.set", &storage_args)?;
    let note_text = encode_spec_note(&payload.spec).map_err(|e| invalid_input("note", e))?;
    let existing_note_id = commands::run("note.list", "{}")
        .ok()
        .and_then(|raw| parse_spec_from_notes_json(&raw))
        .map(|(id, _)| id)
        .filter(|id| !id.is_null());
    if let Some(note_id) = existing_note_id {
        let update_args = json!({
            "note": note_id,
            "text": note_text,
            "hidden": true,
        })
        .to_string();
        commands::run("note.update", &update_args)?;
    } else {
        let add_args = json!({
            "anchor": [0.0, 0.0, 0.0],
            "text": note_text,
            "hidden": true,
        })
        .to_string();
        commands::run("note.add", &add_args)?;
    }

    log::log(
        log::Level::Info,
        &format!(
            "ArcWeave configured '{}' ({} segments, ok={})",
            payload.generator_id, payload.summary.segment_count, payload.ok
        ),
    );
    control::progress(1.0, "Done");

    serde_json::to_string(&payload).map_err(|e| invalid_input("reply", e))
}

fn handle_diagnostics(raw_params: &str) -> Result<String, PluginError> {
    let params = PluginParams::from_json_str(raw_params).map_err(|e| invalid_input("params", e))?;
    if control::cancelled() {
        return Err(PluginError::Cancelled);
    }

    let saved_spec = read_saved_spec();
    let design_bounds = if params.use_design_dimensions.unwrap_or(false) {
        read_design_bounds()
    } else {
        None
    };
    let sketch_outline = read_sketch_outline(params.sketch_name.as_deref());

    let custom_machine = load_custom_machine(
        params
            .machine_preset
            .as_deref()
            .or_else(|| saved_spec.as_ref().map(|s| s.machine_profile_id.as_str())),
    )?;

    let (spec, machine, materials, derived) = build_spec_and_profiles(
        &params,
        design_bounds,
        saved_spec.as_ref(),
        custom_machine,
        sketch_outline,
    )
    .map_err(|e| invalid_input("params", e))?;

    let payload = run_diagnostics(&spec, &machine, &materials, derived)
        .map_err(|e| invalid_input("params", e))?;

    serde_json::to_string(&payload).map_err(|e| invalid_input("reply", e))
}

fn handle_save_machine_profile(raw_params: &str) -> Result<String, PluginError> {
    let args: Value = serde_json::from_str(raw_params).map_err(|e| invalid_input("params", e))?;
    let profile_raw = args
        .get("profile_json")
        .and_then(|v| v.as_str())
        .ok_or_else(|| invalid_input("profile_json", "expected JSON string of MachineProfile"))?;

    let profile: MachineProfile =
        serde_json::from_str(profile_raw).map_err(|e| invalid_input("profile_json", e))?;

    let compact = serde_json::to_string(&profile).map_err(|e| invalid_input("profile_json", e))?;
    if compact.len() > MAX_USER_PROFILE_BYTES {
        return Err(PluginError::LimitExceeded(
            "machine profile exceeds 48 KiB user-storage budget".to_string(),
        ));
    }

    let key = format!("machine:{}", profile.id);
    user_storage::set(&key, &compact)?;

    log::log(
        log::Level::Info,
        &format!("ArcWeave saved user machine profile '{}'", profile.id),
    );

    Ok(json!({
        "saved_id": profile.id,
        "name": profile.name,
        "dialect": profile.dialect,
    })
    .to_string())
}

/// Etappe-0-Spike: reads a body's mesh via `model.mesh`, slices it planar and reports
/// sizes and timings. Coarsens the tolerance (x2, at most 4 times) while the host refuses
/// the mesh for exceeding its transfer budget.
fn handle_mesh_probe(raw_params: &str) -> Result<String, PluginError> {
    let args: Value = serde_json::from_str(if raw_params.trim().is_empty() {
        "{}"
    } else {
        raw_params
    })
    .map_err(|e| invalid_input("params", e))?;
    let body = args
        .get("body")
        .and_then(Value::as_str)
        .ok_or_else(|| invalid_input("body", "expected body name"))?;
    let mut tolerance = args
        .get("tolerance")
        .and_then(Value::as_f64)
        .unwrap_or(0.05);
    let layer_h = args
        .get("layer_height_mm")
        .and_then(Value::as_f64)
        .unwrap_or(0.2);

    let t0 = clock::now();
    let mut refusals = Vec::new();
    let mut raw = None;
    for _ in 0..5 {
        match commands::run(
            "model.mesh",
            &json!({ "body": body, "tolerance": tolerance }).to_string(),
        ) {
            Ok(r) => {
                raw = Some(r);
                break;
            }
            Err(e) => {
                refusals.push(json!({ "tolerance": tolerance, "error": format!("{e:?}") }));
                tolerance *= 2.0;
            }
        }
    }
    let Some(raw) = raw else {
        return Ok(json!({ "ok": false, "refusals": refusals }).to_string());
    };
    let t1 = clock::now();
    control::progress(0.4, "Slicing mesh");
    let mesh = arcweave_core::mesh::TriMesh::from_model_mesh_json(&raw)
        .map_err(|e| invalid_input("mesh", e.to_string()))?;
    let t2 = clock::now();
    let (min, max) = mesh.bounds();
    let stack = mesh
        .section_stack(min[2] + layer_h * 0.5, layer_h)
        .map_err(|e| invalid_input("mesh", e.to_string()))?;
    let t3 = clock::now();
    let points: usize = stack
        .iter()
        .flat_map(|s| &s.contours)
        .map(|c| c.points_mm.len())
        .sum();
    let max_contours = stack.iter().map(|s| s.contours.len()).max().unwrap_or(0);

    Ok(json!({
        "ok": true,
        "body": body,
        "tolerance_used": tolerance,
        "refusals": refusals,
        "json_bytes": raw.len(),
        "vertices": mesh.positions.len(),
        "triangles": mesh.triangles.len(),
        "bounds_min": min,
        "bounds_max": max,
        "layers": stack.len(),
        "max_contours_per_layer": max_contours,
        "contour_points": points,
        "clock_raw": { "fetch": t1.wrapping_sub(t0), "parse": t2.wrapping_sub(t1), "slice": t3.wrapping_sub(t2) },
    })
    .to_string())
}

fn read_saved_spec() -> Option<ProjectSpec> {
    let raw = commands::run("storage.get", "{}").ok()?;
    let val: Value = serde_json::from_str(&raw).ok()?;
    let doc = val.get("document")?;
    if doc.is_null() {
        return None;
    }
    serde_json::from_value::<ProjectSpec>(doc.clone()).ok()
}

fn read_design_bounds() -> Option<arcweave_solidcraft_common::DesignBounds> {
    let raw = commands::run("inspect.measure", "{}").ok()?;
    parse_design_bounds(&raw)
}

fn read_sketch_outline(sketch_name: Option<&str>) -> Option<Vec<[f64; 3]>> {
    let name = sketch_name.map(str::trim).filter(|s| !s.is_empty())?;
    let raw = commands::run("sketch.inspect", &json!({ "sketch": name }).to_string()).ok()?;
    parse_sketch_outline(&raw)
}

fn load_custom_machine(machine_id: Option<&str>) -> Result<Option<MachineProfile>, PluginError> {
    let Some(id) = machine_id else {
        return Ok(None);
    };
    if find_machine_preset(id).is_some() {
        return Ok(None);
    }
    let key = format!("machine:{id}");
    if let Some(raw) = user_storage::get(&key)? {
        let profile = serde_json::from_str::<MachineProfile>(&raw)
            .map_err(|e| invalid_input("machine_preset", format!("corrupt saved profile: {e}")))?;
        return Ok(Some(profile));
    }
    Ok(None)
}

fn invalid_input(field: &str, reason: impl ToString) -> PluginError {
    PluginError::InvalidInput(FieldFailure {
        field: field.to_string(),
        reason: reason.to_string(),
    })
}

export!(ArcWeaveCommandPlugin);
