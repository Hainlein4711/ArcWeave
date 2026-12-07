wit_bindgen::generate!({
    path: "../adapter-solidcraft-common/wit",
    world: "exporter-plugin",
});

use arcweave_solidcraft_common::{
    ExportFailure, PluginParams, build_spec_and_profiles, export_bytes, parse_design_bounds,
};
use craft::plugin::types::{FieldFailure, PluginError};
use craft::plugin::{commands, control, log};
use exports::craft::plugin::formats_provider::Guest;

struct ArcWeaveExporterPlugin;

impl Guest for ArcWeaveExporterPlugin {
    fn export_file(slot: String, options: String) -> Result<Vec<u8>, PluginError> {
        if control::cancelled() {
            return Err(PluginError::Cancelled);
        }
        control::progress(0.1, "Parsing ArcWeave export options");

        let params =
            PluginParams::from_json_str(&options).map_err(|e| invalid_input("options", e))?;

        let design_bounds = if params.use_design_dimensions.unwrap_or(false) {
            control::progress(0.25, "Measuring open SolidCraft design");
            commands::run("inspect.measure", "{}")
                .ok()
                .and_then(|raw| parse_design_bounds(&raw))
        } else {
            None
        };

        let (spec, machine, materials, _) =
            build_spec_and_profiles(&params, design_bounds, None, None)
                .map_err(|e| invalid_input("options", e))?;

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

fn invalid_input(field: &str, reason: impl ToString) -> PluginError {
    PluginError::InvalidInput(FieldFailure {
        field: field.to_string(),
        reason: reason.to_string(),
    })
}

export!(ArcWeaveExporterPlugin);
