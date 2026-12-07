pub mod error;
pub mod importer;
pub mod stl;
pub mod threemf;
pub mod writer;
pub mod zip_io;

pub use error::FormatError;
pub use importer::{ImportedProfile, ProfileImporter, UniversalProfileImporter};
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
}
