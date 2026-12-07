pub mod error;
pub mod glb;
pub mod importer;
pub mod postprocess;
pub mod stl;
pub mod threemf;
pub mod writer;
pub mod zip_io;

pub use error::FormatError;
pub use glb::GlbMeshExporter;
pub use importer::{ImportedProfile, ProfileImporter, UniversalProfileImporter};
pub use postprocess::{PostProcessSummary, postprocess_gcode};
pub use stl::{MeshExportOptions, MeshExporter, StlMeshExporter};
pub use threemf::{ContainerPacker, Gcode3mfPacker};
pub use writer::{DialectWriter, GenericDialectWriter};
pub use zip_io::{ZipEntry, read_zip, write_zip};

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use arcweave_core::{
        OutputTarget, ProjectSpec, SCHEMA_VERSION, SafetyOptions, ToolAssignment,
        find_machine_preset, find_material_preset, run_pipeline,
    };
    use arcweave_core::model::{FirmwareDialect, SourceKind};
    use serde_json::json;

    use super::*;

    fn sample_ir() -> (arcweave_core::MachineProfile, arcweave_core::MaterialProfile, arcweave_core::ToolpathIR) {
        let machine = find_machine_preset("generic-klipper").unwrap();
        let material = find_material_preset("pla").unwrap();
        let mut params = BTreeMap::new();
        params.insert("height_mm".into(), json!(16.0));
        params.insert("bottom_layers".into(), json!(1));
        params.insert("segments_per_rev".into(), json!(36));
        let spec = ProjectSpec {
            schema_version: SCHEMA_VERSION.into(),
            project_name: Some("Format Test".into()),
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
        let ir = run_pipeline(&spec, &machine, &[material.clone()]).unwrap();
        (machine, material, ir)
    }

    #[test]
    fn zip_roundtrip_stored_and_deflate() {
        let entries = vec![
            ZipEntry {
                name: "small.txt".into(),
                data: b"hello".to_vec(),
            },
            ZipEntry {
                name: "large.txt".into(),
                data: "ArcWeave repeating line for deflate compression\n"
                    .repeat(40)
                    .into_bytes(),
            },
        ];
        let zipped = write_zip(&entries).unwrap();
        let unzipped = read_zip(&zipped).unwrap();
        assert_eq!(entries, unzipped);
    }

    #[test]
    fn importer_parses_klipper_gcode_and_templatizes_temps() {
        let synthetic_klipper = "\
; nozzle_diameter = 0.6
PRINT_START EXTRUDER_TEMP=230 BED_TEMP=70
G90
M83
G1 X10 Y10 Z0.3 F3000
G1 X60 Y10 Z0.3 E2.5 F1800
G1 X60 Y60 Z12.0 E2.5 F1800
PRINT_END
";
        let importer = UniversalProfileImporter;
        let imported = importer.import_profile(synthetic_klipper.as_bytes()).unwrap();
        assert_eq!(imported.profile.dialect, FirmwareDialect::Klipper);
        assert_eq!(imported.profile.provenance.source_kind, SourceKind::UserImported);
        assert_eq!(imported.profile.extruders[0].nozzle_diameter_mm, 0.6);
        assert!(imported.profile.templates.start_gcode.contains("{{nozzle_temp}}"));
        assert!(imported.profile.templates.start_gcode.contains("{{bed_temp}}"));
    }

    #[test]
    fn importer_parses_3mf_container() {
        let (machine, material, ir) = sample_ir();
        let writer = GenericDialectWriter::for_machine(&machine);
        let gcode = writer.write_gcode(&ir, &machine, &[material]).unwrap();
        let packed = Gcode3mfPacker.pack(&gcode, &ir, &machine).unwrap();

        let imported = UniversalProfileImporter.import_profile(&packed).unwrap();
        assert_eq!(imported.profile.dialect, FirmwareDialect::Gcode3mf);
        assert!(imported.profile.templates.start_gcode.contains("{{nozzle_temp}}"));
    }

    #[test]
    fn unresolved_placeholder_is_rejected() {
        let (mut machine, material, ir) = sample_ir();
        machine.templates.start_gcode.push_str("\n; {{unknown_var}}");
        let writer = GenericDialectWriter::for_machine(&machine);
        let err = writer.write_gcode(&ir, &machine, &[material]).unwrap_err();
        assert!(matches!(err, FormatError::UnresolvedPlaceholder(ref k) if k == "unknown_var"));
    }

    #[test]
    fn stl_mesh_export_has_valid_binary_layout() {
        let (_, _, ir) = sample_ir();
        let stl = StlMeshExporter
            .export_mesh(&ir, &MeshExportOptions::default())
            .unwrap();
        assert!(stl.len() >= 84);
        let tri_count = u32::from_le_bytes([stl[80], stl[81], stl[82], stl[83]]) as usize;
        assert!(tri_count > 100);
        assert_eq!(stl.len(), 84 + tri_count * 50);
    }

    #[test]
    fn glb_mesh_export_produces_valid_gltf2_container() {
        let (_, _, ir) = sample_ir();
        let glb = GlbMeshExporter
            .export_mesh(&ir, &MeshExportOptions::default())
            .unwrap();
        assert!(glb.len() > 20);
        assert_eq!(&glb[0..4], b"glTF");
        assert_eq!(u32::from_le_bytes([glb[4], glb[5], glb[6], glb[7]]), 2);
        let declared_len = u32::from_le_bytes([glb[8], glb[9], glb[10], glb[11]]) as usize;
        assert_eq!(declared_len, glb.len());

        let json_len = u32::from_le_bytes([glb[12], glb[13], glb[14], glb[15]]) as usize;
        let json_chunk = &glb[20..20 + json_len];
        let parsed: serde_json::Value = serde_json::from_slice(json_chunk).unwrap();
        assert_eq!(parsed["asset"]["version"], "2.0");
        assert!(parsed["meshes"][0]["primitives"][0]["attributes"]["COLOR_0"].is_number());
    }

    #[test]
    fn multitool_gcode_emits_tool_change_and_postprocess_splices_cleanly() {
        let machine = find_machine_preset("generic-dual-corexy").unwrap();
        let mats = vec![
            find_material_preset("petg").unwrap(),
            find_material_preset("pla").unwrap(),
        ];
        let mut params = BTreeMap::new();
        params.insert("height_mm".into(), json!(12.0));
        params.insert("bottom_layers".into(), json!(1));
        params.insert("fields_per_rev".into(), json!(8));
        let spec = ProjectSpec {
            schema_version: SCHEMA_VERSION.into(),
            project_name: Some("Dual".into()),
            generator_id: "strand-wall".into(),
            params,
            geometry_inputs: None,
            machine_profile_id: machine.id.clone(),
            plate_type: None,
            tool_assignments: vec![
                ToolAssignment {
                    tool_id: 0,
                    material_profile_id: "petg".into(),
                    temp_offset_c: 0.0,
                    flow_multiplier: 1.0,
                },
                ToolAssignment {
                    tool_id: 1,
                    material_profile_id: "pla".into(),
                    temp_offset_c: 0.0,
                    flow_multiplier: 1.0,
                },
            ],
            output_target: OutputTarget::Gcode,
            safety: SafetyOptions::default(),
        };
        let ir = run_pipeline(&spec, &machine, &mats).unwrap();
        let gcode = GenericDialectWriter::for_machine(&machine)
            .write_gcode(&ir, &machine, &mats)
            .unwrap();
        let gcode_str = String::from_utf8(gcode).unwrap();
        assert!(gcode_str.contains("\nT1\n"));

        let base_slicer_gcode = "G28\nG1 X10 Y10 Z0.2 F1800\nG1 X50 Y10 Z0.2 E2.0\nG1 X50 Y50 Z4.0 E2.0\nM84\n";
        let (pp_bytes, summary) =
            postprocess_gcode(base_slicer_gcode.as_bytes(), Some(&ir), Some(&machine), &mats).unwrap();
        let pp_str = String::from_utf8(pp_bytes).unwrap();
        assert_eq!(summary.extrude_moves, 2);
        assert!(pp_str.contains("ARCWEAVE POST-PROCESS REPORT"));
        assert!(pp_str.contains("ARCWEAVE NON-PLANAR CROWN SPLICE"));
    }
}
