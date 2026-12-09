use arcweave_core::{
    MachineProfile, MaterialProfile, ProjectSpec, ToolpathIR, builtin_generators,
    builtin_machine_presets, builtin_material_presets, run_pipeline,
};
use arcweave_formats::{
    ContainerPacker, DialectWriter, Gcode3mfPacker, GenericDialectWriter, GlbMeshExporter,
    MeshExportOptions, MeshExporter, ProfileImporter, StlMeshExporter, UniversalProfileImporter,
};
use serde_json::json;
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
pub fn arcweave_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

#[wasm_bindgen]
pub fn list_generators_json() -> Result<String, JsValue> {
    let items: Vec<_> = builtin_generators()
        .into_iter()
        .map(|g| {
            json!({
                "metadata": g.metadata(),
                "schema": g.parameter_schema(),
            })
        })
        .collect();
    serde_json::to_string(&items).map_err(js_err)
}

#[wasm_bindgen]
pub fn list_presets_json() -> Result<String, JsValue> {
    serde_json::to_string(&json!({
        "machines": builtin_machine_presets(),
        "materials": builtin_material_presets(),
    }))
    .map_err(js_err)
}

#[wasm_bindgen]
pub fn import_profile_json(bytes: &[u8]) -> Result<String, JsValue> {
    let imported = UniversalProfileImporter
        .import_profile(bytes)
        .map_err(js_err)?;
    serde_json::to_string(&json!({
        "profile": imported.profile,
        "warnings": imported.warnings,
    }))
    .map_err(js_err)
}

/// Reads a binary or ASCII STL into `{positions_mm, triangles, bounds_mm}` for a
/// `GeometryInput::Mesh` of the mesh generators.
#[wasm_bindgen]
pub fn import_stl_mesh_json(bytes: &[u8]) -> Result<String, JsValue> {
    let mesh = arcweave_core::mesh::TriMesh::from_stl(bytes).map_err(js_err)?;
    let (lo, hi) = mesh.bounds();
    serde_json::to_string(&json!({
        "positions_mm": mesh.positions,
        "triangles": mesh.triangles,
        "bounds_mm": { "min": lo, "max": hi },
    }))
    .map_err(js_err)
}

#[wasm_bindgen]
pub fn generate_ir_json(
    spec_json: &str,
    machine_json: &str,
    materials_json: &str,
) -> Result<String, JsValue> {
    let (ir, _, _) = run_from_json(spec_json, machine_json, materials_json)?;
    serde_json::to_string(&ir).map_err(js_err)
}

#[wasm_bindgen]
pub fn export_gcode_bytes(
    spec_json: &str,
    machine_json: &str,
    materials_json: &str,
) -> Result<Vec<u8>, JsValue> {
    let (ir, machine, materials) = run_from_json(spec_json, machine_json, materials_json)?;
    GenericDialectWriter::for_machine(&machine)
        .write_gcode(&ir, &machine, &materials)
        .map_err(js_err)
}

#[wasm_bindgen]
pub fn export_gcode3mf_bytes(
    spec_json: &str,
    machine_json: &str,
    materials_json: &str,
) -> Result<Vec<u8>, JsValue> {
    let (ir, machine, materials) = run_from_json(spec_json, machine_json, materials_json)?;
    let gcode = GenericDialectWriter::for_machine(&machine)
        .write_gcode(&ir, &machine, &materials)
        .map_err(js_err)?;
    Gcode3mfPacker.pack(&gcode, &ir, &machine).map_err(js_err)
}

#[wasm_bindgen]
pub fn export_stl_bytes(
    spec_json: &str,
    machine_json: &str,
    materials_json: &str,
) -> Result<Vec<u8>, JsValue> {
    let (ir, _, _) = run_from_json(spec_json, machine_json, materials_json)?;
    StlMeshExporter
        .export_mesh(&ir, &MeshExportOptions::default())
        .map_err(js_err)
}

#[wasm_bindgen]
pub fn export_glb_bytes(
    spec_json: &str,
    machine_json: &str,
    materials_json: &str,
) -> Result<Vec<u8>, JsValue> {
    let (ir, _, _) = run_from_json(spec_json, machine_json, materials_json)?;
    GlbMeshExporter
        .export_mesh(&ir, &MeshExportOptions::default())
        .map_err(js_err)
}

fn run_from_json(
    spec_json: &str,
    machine_json: &str,
    materials_json: &str,
) -> Result<(ToolpathIR, MachineProfile, Vec<MaterialProfile>), JsValue> {
    let spec: ProjectSpec = serde_json::from_str(spec_json).map_err(js_err)?;
    let machine: MachineProfile = serde_json::from_str(machine_json).map_err(js_err)?;
    let materials: Vec<MaterialProfile> = serde_json::from_str(materials_json).map_err(js_err)?;
    let ir = run_pipeline(&spec, &machine, &materials).map_err(js_err)?;
    Ok((ir, machine, materials))
}

fn js_err(err: impl ToString) -> JsValue {
    JsValue::from_str(&err.to_string())
}
