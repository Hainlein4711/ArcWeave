use std::slice;

use arcweave_core::{MachineProfile, MaterialProfile, ProjectSpec, builtin_generators, run_pipeline};
use arcweave_formats::{DialectWriter, GenericDialectWriter, ProfileImporter, UniversalProfileImporter};
use serde_json::json;

/// Owned byte buffer returned across the C-ABI boundary.
/// Callers must free every buffer via `arcweave_free_buffer`.
#[repr(C)]
pub struct ArcWeaveBuffer {
    pub ptr: *mut u8,
    pub len: usize,
    pub error_code: i32,
}

fn ok_buf(bytes: Vec<u8>) -> ArcWeaveBuffer {
    let mut boxed = bytes.into_boxed_slice();
    let len = boxed.len();
    let ptr = boxed.as_mut_ptr();
    std::mem::forget(boxed);
    ArcWeaveBuffer {
        ptr,
        len,
        error_code: 0,
    }
}

fn err_buf(code: i32, msg: impl Into<String>) -> ArcWeaveBuffer {
    let mut boxed = msg.into().into_bytes().into_boxed_slice();
    let len = boxed.len();
    let ptr = boxed.as_mut_ptr();
    std::mem::forget(boxed);
    ArcWeaveBuffer {
        ptr,
        len,
        error_code: code,
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn arcweave_version() -> ArcWeaveBuffer {
    ok_buf(env!("CARGO_PKG_VERSION").as_bytes().to_vec())
}

#[unsafe(no_mangle)]
pub extern "C" fn arcweave_list_generators_json() -> ArcWeaveBuffer {
    let list: Vec<_> = builtin_generators()
        .into_iter()
        .map(|g| g.metadata())
        .collect();
    match serde_json::to_vec(&list) {
        Ok(bytes) => ok_buf(bytes),
        Err(e) => err_buf(1, e.to_string()),
    }
}

/// Imports a `.gcode` or `.gcode.3mf` byte slice into a JSON `{profile, warnings}` payload.
///
/// # Safety
/// `bytes_ptr` must be valid for reads of `bytes_len` bytes (or null when `bytes_len == 0`).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn arcweave_import_profile_json(
    bytes_ptr: *const u8,
    bytes_len: usize,
) -> ArcWeaveBuffer {
    if bytes_ptr.is_null() {
        return err_buf(2, "null bytes pointer");
    }
    let bytes = unsafe { slice::from_raw_parts(bytes_ptr, bytes_len) };
    match UniversalProfileImporter.import_profile(bytes) {
        Ok(imported) => match serde_json::to_vec(&json!({
            "profile": imported.profile,
            "warnings": imported.warnings,
        })) {
            Ok(out) => ok_buf(out),
            Err(e) => err_buf(1, e.to_string()),
        },
        Err(e) => err_buf(3, e.to_string()),
    }
}

/// Generates G-code bytes from UTF-8 JSON inputs (`ProjectSpec`, `MachineProfile`, `Vec<MaterialProfile>`).
///
/// # Safety
/// All three input pointers must be valid UTF-8 byte ranges for their respective lengths.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn arcweave_generate_gcode(
    spec_ptr: *const u8,
    spec_len: usize,
    machine_ptr: *const u8,
    machine_len: usize,
    materials_ptr: *const u8,
    materials_len: usize,
) -> ArcWeaveBuffer {
    if spec_ptr.is_null() || machine_ptr.is_null() || materials_ptr.is_null() {
        return err_buf(2, "null JSON input pointer");
    }
    let spec_bytes = unsafe { slice::from_raw_parts(spec_ptr, spec_len) };
    let machine_bytes = unsafe { slice::from_raw_parts(machine_ptr, machine_len) };
    let materials_bytes = unsafe { slice::from_raw_parts(materials_ptr, materials_len) };

    let spec: ProjectSpec = match serde_json::from_slice(spec_bytes) {
        Ok(v) => v,
        Err(e) => return err_buf(4, format!("invalid spec JSON: {e}")),
    };
    let machine: MachineProfile = match serde_json::from_slice(machine_bytes) {
        Ok(v) => v,
        Err(e) => return err_buf(4, format!("invalid machine JSON: {e}")),
    };
    let materials: Vec<MaterialProfile> = match serde_json::from_slice(materials_bytes) {
        Ok(v) => v,
        Err(e) => return err_buf(4, format!("invalid materials JSON: {e}")),
    };

    let ir = match run_pipeline(&spec, &machine, &materials) {
        Ok(v) => v,
        Err(e) => return err_buf(5, e.to_string()),
    };

    match GenericDialectWriter::for_machine(&machine).write_gcode(&ir, &machine, &materials) {
        Ok(bytes) => ok_buf(bytes),
        Err(e) => err_buf(6, e.to_string()),
    }
}

/// Frees a buffer previously allocated by ArcWeave FFI functions.
///
/// # Safety
/// `buf` must have been returned by an `arcweave_*` function and must not be freed twice.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn arcweave_free_buffer(buf: ArcWeaveBuffer) {
    if !buf.ptr.is_null() {
        let slice_ptr = std::ptr::slice_from_raw_parts_mut(buf.ptr, buf.len);
        unsafe { drop(Box::from_raw(slice_ptr)) };
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use arcweave_core::{
        OutputTarget, SCHEMA_VERSION, SafetyOptions, ToolAssignment, find_machine_preset,
        find_material_preset,
    };
    use serde_json::json;

    use super::*;

    #[test]
    fn ffi_version_list_and_generate_roundtrip() {
        let v = arcweave_version();
        assert_eq!(v.error_code, 0);
        assert!(v.len > 0);
        unsafe { arcweave_free_buffer(v) };

        let gens = arcweave_list_generators_json();
        assert_eq!(gens.error_code, 0);
        let gen_slice = unsafe { slice::from_raw_parts(gens.ptr, gens.len) };
        let gen_text = std::str::from_utf8(gen_slice).unwrap();
        assert!(gen_text.contains("strand-wall"));
        unsafe { arcweave_free_buffer(gens) };

        let machine = find_machine_preset("generic-klipper").unwrap();
        let material = find_material_preset("pla").unwrap();
        let mut params = BTreeMap::new();
        params.insert("height_mm".into(), json!(10.0));
        params.insert("bottom_layers".into(), json!(0));
        params.insert("segments_per_rev".into(), json!(32));
        params.insert("wave_amplitude_mm".into(), json!(1.0));
        params.insert("wave_count".into(), json!(4));

        let spec = ProjectSpec {
            schema_version: SCHEMA_VERSION.into(),
            project_name: None,
            generator_id: "nonplanar-vase".into(),
            params,
            geometry_inputs: None,
            machine_profile_id: machine.id.clone(),
            plate_type: None,
            tool_assignments: vec![ToolAssignment {
                tool_id: 0,
                material_profile_id: material.id.clone(),
                temp_offset_c: 0.0,
                flow_multiplier: 1.0,
            }],
            output_target: OutputTarget::Gcode,
            safety: SafetyOptions::default(),
        };

        let spec_json = serde_json::to_vec(&spec).unwrap();
        let machine_json = serde_json::to_vec(&machine).unwrap();
        let materials_json = serde_json::to_vec(&vec![material]).unwrap();

        let out = unsafe {
            arcweave_generate_gcode(
                spec_json.as_ptr(),
                spec_json.len(),
                machine_json.as_ptr(),
                machine_json.len(),
                materials_json.as_ptr(),
                materials_json.len(),
            )
        };
        assert_eq!(out.error_code, 0);
        let gcode = unsafe { slice::from_raw_parts(out.ptr, out.len) };
        assert!(String::from_utf8_lossy(gcode).contains("Generated by ArcWeave"));
        unsafe { arcweave_free_buffer(out) };
    }
}
