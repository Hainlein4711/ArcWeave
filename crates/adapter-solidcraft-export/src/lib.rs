wit_bindgen::generate!({
    path: "../adapter-solidcraft-common/wit",
    world: "exporter-plugin",
});

use arcweave_core::ProjectSpec;
use arcweave_solidcraft_common::{
    ExportFailure, is_mesh_generator, PluginParams, attach_body_mesh, build_spec_and_profiles,
    export_bytes, mesh_body_name, mesh_request, parse_design_bounds, parse_sketch_outline,
    parse_spec_from_notes_json,
};
use craft::plugin::types::{FieldFailure, PluginError};
use craft::plugin::{commands, control, log};
use exports::craft::plugin::formats_provider::Guest;
use serde_json::json;

struct ArcWeaveExporterPlugin;

impl Guest for ArcWeaveExporterPlugin {
    fn export_file(slot: String, options: String) -> Result<Vec<u8>, PluginError> {
        if control::cancelled() {
            return Err(PluginError::Cancelled);
        }
        control::progress(0.1, "Parsing ArcWeave export options");

        let params =
            PluginParams::from_json_str(&options).map_err(|e| invalid_input("options", e))?;

        let saved_spec = if params.use_saved_config.unwrap_or(true) {
            read_saved_arcweave_spec()
        } else {
            None
        };

        let design_bounds = if params.use_design_dimensions.unwrap_or(false) {
            control::progress(0.25, "Measuring open SolidCraft design");
            commands::run("inspect.measure", "{}")
                .ok()
                .and_then(|raw| parse_design_bounds(&raw))
        } else {
            None
        };

        let sketch_outline = read_sketch_outline(params.sketch_name.as_deref());

        let (mut spec, machine, materials, _) = build_spec_and_profiles(
            &params,
            design_bounds,
            saved_spec.as_ref(),
            None,
            sketch_outline,
        )
        .map_err(|e| invalid_input("options", e))?;
        load_body_mesh(&mut spec, &params)?;

        if control::cancelled() {
            return Err(PluginError::Cancelled);
        }
        control::progress(0.55, "Generating non-planar toolpath");

        let bytes = export_bytes(&slot, &spec, &machine, &materials).map_err(|err| match err {
            ExportFailure::InvalidInput(msg) => invalid_input("options", msg),
            ExportFailure::UnsupportedSlot(msg) => PluginError::Unsupported(msg),
        })?;

        log::log(
            log::Level::Info,
            &format!("ArcWeave exported slot '{}' ({} bytes)", slot, bytes.len()),
        );
        control::progress(1.0, "Done");

        Ok(bytes)
    }
}

/// For mesh generators: reads the body's mesh via `model.mesh` and puts it into the spec.
fn load_body_mesh(spec: &mut ProjectSpec, params: &PluginParams) -> Result<(), PluginError> {
    if !is_mesh_generator(&spec.generator_id) {
        return Ok(());
    }
    let body = mesh_body_name(params, Some(spec)).ok_or_else(|| {
        invalid_input(
            "mesh_body",
            "the Mesh Spiral Vase needs the name of the body to print (e.g. Body1)",
        )
    })?;
    let bounds = commands::run("inspect.measure", &json!({ "body": body }).to_string())
        .ok()
        .and_then(|raw| parse_design_bounds(&raw));
    let Some((body, tolerance)) = mesh_request(spec, params, bounds) else {
        return Ok(());
    };
    control::progress(0.3, "Reading body mesh");
    let raw = commands::run(
        "model.mesh",
        &json!({ "body": body, "tolerance": tolerance }).to_string(),
    )?;
    attach_body_mesh(spec, &raw).map_err(|e| invalid_input("mesh_body", e))
}

fn read_saved_arcweave_spec() -> Option<ProjectSpec> {
    let raw = commands::run("note.list", "{}").ok()?;
    parse_spec_from_notes_json(&raw).map(|(_, spec)| spec)
}

fn read_sketch_outline(sketch_name: Option<&str>) -> Option<Vec<[f64; 3]>> {
    let name = sketch_name.map(str::trim).filter(|s| !s.is_empty())?;
    let raw = commands::run("sketch.inspect", &json!({ "sketch": name }).to_string()).ok()?;
    parse_sketch_outline(&raw)
}

fn invalid_input(field: &str, reason: impl ToString) -> PluginError {
    PluginError::InvalidInput(FieldFailure {
        field: field.to_string(),
        reason: reason.to_string(),
    })
}

export!(ArcWeaveExporterPlugin);
