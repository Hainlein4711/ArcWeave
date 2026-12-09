pub mod base64_io;
pub mod error;
pub mod glb;
pub mod importer;
pub mod md5;
pub mod postprocess;
pub mod stl;
pub mod threemf;
pub mod writer;
pub mod zip_io;

pub use error::FormatError;
pub use glb::GlbMeshExporter;
pub use importer::{ImportedProfile, ProfileImporter, UniversalProfileImporter};
pub use md5::md5_hex;
pub use postprocess::{PostProcessSummary, postprocess_gcode};
pub use stl::{MeshExportOptions, MeshExporter, StlMeshExporter};
pub use threemf::{ContainerPacker, Gcode3mfPacker};
pub use writer::{DialectWriter, GenericDialectWriter};
pub use zip_io::{ZipEntry, read_zip, write_zip};

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use arcweave_core::model::{FirmwareDialect, SourceKind};
    use arcweave_core::{
        OutputTarget, ProjectSpec, SCHEMA_VERSION, SafetyOptions, ToolAssignment,
        find_machine_preset, find_material_preset, run_pipeline,
    };
    use serde_json::json;

    use super::*;

    fn sample_ir() -> (
        arcweave_core::MachineProfile,
        arcweave_core::MaterialProfile,
        arcweave_core::ToolpathIR,
    ) {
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
        let ir = run_pipeline(&spec, &machine, std::slice::from_ref(&material)).unwrap();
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
        let imported = importer
            .import_profile(synthetic_klipper.as_bytes())
            .unwrap();
        assert_eq!(imported.profile.dialect, FirmwareDialect::Klipper);
        assert_eq!(
            imported.profile.provenance.source_kind,
            SourceKind::UserImported
        );
        assert_eq!(imported.profile.extruders[0].nozzle_diameter_mm, 0.6);
        assert!(
            imported
                .profile
                .templates
                .start_gcode
                .contains("{{nozzle_temp}}")
        );
        assert!(
            imported
                .profile
                .templates
                .start_gcode
                .contains("{{bed_temp}}")
        );
    }

    #[test]
    fn importer_splits_on_bambu_markers_and_parks_end_z() {
        let bambu = "\
; HEADER_BLOCK_START
; max_z_height: 25.60
; HEADER_BLOCK_END
M140 S60
M109 S220
G1 X100 Y0 Z0.6 E12 F300
; MACHINE_START_GCODE_END
G90
G1 X139.9 Y139.9 F60000
G1 Z.2
G1 X150 Y139.9 E1.2 F3000
G1 X150 Y150 Z25.6 E1.2 F3000
G1 E-.02 F1800
G3 Z26 I1.2 J0 P1 F60000
; MACHINE_END_GCODE_START
G90
G1 Z26 F900 ; lower z a little
G91
G1 Z5 F600
G90
    G1 Z92.8 F600
M104 S0
";
        let imported = UniversalProfileImporter
            .import_profile(bambu.as_bytes())
            .unwrap();
        let t = &imported.profile.templates;
        assert!(
            t.start_gcode
                .trim_end()
                .ends_with("; MACHINE_START_GCODE_END")
        );
        assert!(
            !t.start_gcode.contains("X139.9"),
            "part moves leaked into start: {}",
            t.start_gcode
        );
        assert!(t.end_gcode.starts_with("; MACHINE_END_GCODE_START"));
        assert!(
            !t.end_gcode.contains("G3"),
            "part moves leaked into end: {}",
            t.end_gcode
        );
        assert!(t.end_gcode.contains("G1 Z{{park_z}} F900\n"));
        assert!(t.end_gcode.contains("G1 Z{{park_z}} F600\nM104 S0"));
        assert!(
            t.end_gcode.contains("G1 Z5 F600"),
            "relative Z move must stay: {}",
            t.end_gcode
        );
        assert!(!t.end_gcode.contains("Z26") && !t.end_gcode.contains("Z92.8"));
        assert!(imported.warnings.iter().any(|w| w.contains("park_z")));
    }

    #[test]
    fn importer_strips_config_block_and_comments_keeps_header() {
        let bambu = "\
; HEADER_BLOCK_START
; total layer number: 128
; max_z_height: 25.60
; HEADER_BLOCK_END

; CONFIG_BLOCK_START
; nozzle_diameter = 0.4
; machine_start_gcode = G28 ; huge embedded copy
; CONFIG_BLOCK_END

; EXECUTABLE_BLOCK_START
;===== heat bed =====
  M140 S60 ; heat bed first

    M109 S220
G1 X100 Y0 Z0.6 E12 F300
; MACHINE_START_GCODE_END
G1 X150 Y139.9 Z0.2 E1.2 F3000
; MACHINE_END_GCODE_START
M104 S0 ; off
";
        let imported = UniversalProfileImporter.import_profile(bambu.as_bytes()).unwrap();
        let start = &imported.profile.templates.start_gcode;
        assert_eq!(
            start,
            "; HEADER_BLOCK_START\n; total layer number: {{layer_count}}\n; max_z_height: {{print_max_z}}\n; HEADER_BLOCK_END\n; EXECUTABLE_BLOCK_START\nM140 S{{bed_temp}}\nM109 S{{nozzle_temp}}\nG1 X100 Y0 Z0.6 E12 F300\n; MACHINE_START_GCODE_END"
        );
        assert_eq!(
            imported.profile.templates.end_gcode,
            "; MACHINE_END_GCODE_START\nM104 S0"
        );
        assert_eq!(imported.profile.extruders[0].nozzle_diameter_mm, 0.4);
    }

    #[test]
    fn importer_parks_absolute_end_z_without_markers() {
        let marlin = "M190 S60\nM109 S210\nG1 X10 Y10 Z0.2 E1 F1200\nG1 X20 Y10 Z10 E1 F1200\nG1 Z30 F600\nM84\n";
        let imported = UniversalProfileImporter
            .import_profile(marlin.as_bytes())
            .unwrap();
        assert!(
            imported
                .profile
                .templates
                .end_gcode
                .contains("G1 Z{{park_z}} F600")
        );
    }

    #[test]
    fn importer_parses_3mf_container() {
        let (machine, material, ir) = sample_ir();
        let writer = GenericDialectWriter::for_machine(&machine);
        let gcode = writer.write_gcode(&ir, &machine, &[material]).unwrap();
        let packed = Gcode3mfPacker.pack(&gcode, &ir, &machine).unwrap();

        let imported = UniversalProfileImporter.import_profile(&packed).unwrap();
        assert_eq!(imported.profile.dialect, FirmwareDialect::Gcode3mf);
        assert!(
            imported
                .profile
                .templates
                .start_gcode
                .contains("{{nozzle_temp}}")
        );
    }

    #[test]
    fn unresolved_placeholder_is_rejected() {
        let (mut machine, material, ir) = sample_ir();
        machine
            .templates
            .start_gcode
            .push_str("\n; {{unknown_var}}");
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

        let base_slicer_gcode =
            "G28\nG1 X10 Y10 Z0.2 F1800\nG1 X50 Y10 Z0.2 E2.0\nG1 X50 Y50 Z4.0 E2.0\nM84\n";
        let (pp_bytes, summary) = postprocess_gcode(
            base_slicer_gcode.as_bytes(),
            Some(&ir),
            Some(&machine),
            &mats,
        )
        .unwrap();
        let pp_str = String::from_utf8(pp_bytes).unwrap();
        assert_eq!(summary.extrude_moves, 2);
        assert!(pp_str.contains("ARCWEAVE POST-PROCESS REPORT"));
        assert!(pp_str.contains("ARCWEAVE NON-PLANAR CROWN SPLICE"));
    }

    #[test]
    fn md5_matches_rfc1321_vectors_and_base64_roundtrips() {
        assert_eq!(md5_hex(b""), "d41d8cd98f00b204e9800998ecf8427e");
        assert_eq!(md5_hex(b"abc"), "900150983cd24fb0d6963f7d28e17f72");
        assert_eq!(
            md5_hex(b"message digest"),
            "f96b697d7cb7938d525a2f31aaf161d0"
        );

        let payload = b"ArcWeave Base64 round-trip 12345!";
        let enc = base64_io::encode_base64(payload);
        let dec = base64_io::decode_base64(&enc).unwrap();
        assert_eq!(dec, payload);
    }

    #[test]
    fn threemf_import_repack_preserves_metadata_and_writes_md5() {
        let (_machine, material, ir) = sample_ir();
        let seed_gcode = b"G28\nM109 S215\nM190 S60\nG1 X10 Y10 Z0.2 E1.0 F1200\nM84\n";
        let seed_3mf = write_zip(&[
            ZipEntry {
                name: "[Content_Types].xml".into(),
                data: b"<?xml version=\"1.0\"?><Types></Types>".to_vec(),
            },
            ZipEntry {
                name: "Metadata/slice_info.config".into(),
                data: b"<config><header/></config>".to_vec(),
            },
            ZipEntry {
                name: "Metadata/plate_1.gcode".into(),
                data: seed_gcode.to_vec(),
            },
        ])
        .unwrap();

        let imported = UniversalProfileImporter.import_profile(&seed_3mf).unwrap();
        let mut imported_machine = imported.profile;
        // Ensure clean placeholder values exist
        imported_machine.templates.end_gcode = "M84".to_string();

        let gcode = GenericDialectWriter::for_machine(&imported_machine)
            .write_gcode(&ir, &imported_machine, &[material])
            .unwrap();
        let repacked = Gcode3mfPacker.pack(&gcode, &ir, &imported_machine).unwrap();

        let entries = read_zip(&repacked).unwrap();
        let slice_info = entries
            .iter()
            .find(|e| e.name == "Metadata/slice_info.config")
            .expect("preserved slice_info.config missing");
        assert_eq!(slice_info.data, b"<config><header/></config>");

        let md5_entry = entries
            .iter()
            .find(|e| e.name == "Metadata/plate_1.gcode.md5")
            .expect("plate_1.gcode.md5 missing");
        assert_eq!(String::from_utf8_lossy(&md5_entry.data), md5_hex(&gcode));
    }
}
