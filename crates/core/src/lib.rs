pub mod collision;
pub mod error;
pub mod generators;
pub mod geom2d;
pub mod mesh;
pub mod model;
pub mod pipeline;
pub mod svg;
pub mod traits;

pub use error::CoreError;
pub use generators::{builtin_generators, find_generator};
pub use model::{
    builtin_machine_presets, builtin_material_presets, find_machine_preset, find_material_preset,
    MachineProfile, MaterialProfile, OutputTarget, ProjectSpec, SafetyOptions, SegmentFlag,
    SegmentKind, SegmentRole, Severity, ToolAssignment, ToolpathIR, SCHEMA_VERSION,
};
pub use pipeline::{cross_section_area_mm2, run_pipeline};
pub use svg::parse_svg_path_d;
pub use traits::{GeneratorMetadata, ParameterField, ParameterSchema, ParameterType, PathGenerator};

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use serde_json::json;

    use super::*;
    use crate::collision::HeightField;
    use crate::model::{HeadEnvelope, PolygonSlice};

    fn sample_vase_spec() -> ProjectSpec {
        let mut params = BTreeMap::new();
        params.insert("height_mm".into(), json!(30.0));
        params.insert("base_radius_mm".into(), json!(22.0));
        params.insert("top_radius_mm".into(), json!(28.0));
        params.insert("wave_amplitude_mm".into(), json!(1.5));
        params.insert("wave_count".into(), json!(4));
        params.insert("bottom_layers".into(), json!(1));
        params.insert("speed_mm_s".into(), json!(45.0));

        ProjectSpec {
            schema_version: SCHEMA_VERSION.into(),
            project_name: Some("Test Vase".into()),
            generator_id: "nonplanar-vase".into(),
            params,
            geometry_inputs: None,
            machine_profile_id: "generic-klipper".into(),
            plate_type: None,
            tool_assignments: vec![ToolAssignment {
                tool_id: 0,
                material_profile_id: "pla".into(),
                temp_offset_c: 0.0,
                flow_multiplier: 1.0,
            }],
            output_target: OutputTarget::Gcode,
            safety: SafetyOptions::default(),
        }
    }

    #[test]
    fn nonplanar_vase_is_deterministic_and_aligned() {
        let spec = sample_vase_spec();
        let machine = find_machine_preset("generic-klipper").unwrap();
        let material = find_material_preset("pla").unwrap();

        let ir1 = run_pipeline(&spec, &machine, std::slice::from_ref(&material)).unwrap();
        let ir2 = run_pipeline(&spec, &machine, &[material]).unwrap();

        assert_eq!(ir1, ir2);
        assert!(ir1.diagnostics.ok, "unexpected findings: {:?}", ir1.diagnostics.findings);
        assert_eq!(ir1.segments.len(), ir1.diagnostics.segment_metrics.len());
        assert!(ir1.diagnostics.summary.total_filament_g > 0.5);
    }

    #[test]
    fn flow_throttling_caps_volumetric_flow() {
        let mut spec = sample_vase_spec();
        spec.params.insert("speed_mm_s".into(), json!(250.0));
        spec.tool_assignments[0].material_profile_id = "tpu".into();
        let machine = find_machine_preset("generic-klipper").unwrap();
        let mut material = find_material_preset("tpu").unwrap();
        material.max_volumetric_flow_mm3_s = 3.2;

        let ir = run_pipeline(&spec, &machine, &[material]).unwrap();
        assert!(ir.diagnostics.summary.max_volumetric_flow_mm3_s <= 3.25);
        assert!(
            ir.segments
                .iter()
                .any(|s| s.flags.contains(&SegmentFlag::ThrottledFlow))
        );
    }

    #[test]
    fn layer_time_slowdown_slows_small_layers() {
        let mut spec = sample_vase_spec();
        spec.params.insert("base_radius_mm".into(), json!(6.0));
        spec.params.insert("top_radius_mm".into(), json!(6.0));
        spec.params.insert("bottom_layers".into(), json!(0));
        spec.params.insert("speed_mm_s".into(), json!(80.0));

        let machine = find_machine_preset("generic-klipper").unwrap();
        let mut material = find_material_preset("pla").unwrap();
        material.min_layer_time_s = 8.0;

        let ir = run_pipeline(&spec, &machine, &[material]).unwrap();
        assert!(
            ir.segments
                .iter()
                .any(|s| s.flags.contains(&SegmentFlag::ThrottledLayerTime))
        );
    }

    #[test]
    fn collision_heightfield_detects_cone_and_polygon_intersections() {
        let mut hf = HeightField::new(1.0);
        // Build a tall obstacle at (110, 100) up to Z=20 mm
        hf.record_segment([110.0, 95.0, 20.0], [110.0, 105.0, 20.0], 2.0);

        let cone = HeadEnvelope::ConeCylinder {
            nozzle_tip_radius_mm: 1.5,
            cone_half_angle_deg: 45.0,
            carriage_radius_mm: 18.0,
            carriage_clearance_z_mm: 12.0,
        };
        // Nozzle at (100, 100, 10): obstacle is 10 mm away, cone bottom at 10 mm is ~(10-1.5)=8.5 -> z+8.5=18.5 < 20 -> collision!
        let margin_cone = hf.evaluate_head_clearance(100.0, 100.0, 10.0, &cone);
        assert!(margin_cone < 0.0, "expected collision, got {margin_cone}");

        let poly = HeadEnvelope::LayeredPolygon {
            slices: vec![PolygonSlice {
                z_above_tip_mm: 4.0,
                polygon_xy_mm: vec![[5.0, -6.0], [15.0, -6.0], [15.0, 6.0], [5.0, 6.0]],
            }],
        };
        let margin_poly = hf.evaluate_head_clearance(100.0, 100.0, 10.0, &poly);
        assert!(margin_poly < 0.0, "expected asymmetric polygon collision, got {margin_poly}");
    }

    #[test]
    fn out_of_build_volume_produces_validation_error() {
        let mut spec = sample_vase_spec();
        spec.params.insert("base_radius_mm".into(), json!(180.0));
        spec.params.insert("top_radius_mm".into(), json!(180.0));
        spec.params.insert("bottom_layers".into(), json!(0));
        spec.params.insert("height_mm".into(), json!(8.0));
        spec.params.insert("segments_per_rev".into(), json!(32));

        let machine = find_machine_preset("generic-marlin").unwrap();
        let material = find_material_preset("pla").unwrap();
        let ir = run_pipeline(&spec, &machine, &[material]).unwrap();

        assert!(!ir.diagnostics.ok);
        assert!(
            ir.diagnostics
                .findings
                .iter()
                .any(|f| f.code == "OUT_OF_BUILD_VOLUME")
        );
    }

    #[test]
    fn svg_path_parser_handles_rect_and_bezier() {
        let rect = parse_svg_path_d("M 0 0 L 40 0 L 40 30 L 0 30 Z", 1.0).unwrap();
        assert_eq!(rect.len(), 5);
        assert_eq!(rect[1], [40.0, 0.0, 0.0]);

        let curved = parse_svg_path_d("M 0,0 C 10,0 20,10 20,20 L 0,20 Z", 0.5).unwrap();
        assert!(curved.len() > 10);
        assert_eq!(curved[12], [10.0, 10.0, 0.0]);
    }

    #[test]
    fn strand_wall_and_dual_extruder_svg_work_cleanly() {
        let mut params = BTreeMap::new();
        params.insert("height_mm".into(), json!(14.0));
        params.insert("base_radius_mm".into(), json!(24.0));
        params.insert("top_radius_mm".into(), json!(26.0));
        params.insert("fields_per_rev".into(), json!(10));
        params.insert("rounds".into(), json!(2));
        params.insert("bottom_layers".into(), json!(1));

        let spec = ProjectSpec {
            schema_version: SCHEMA_VERSION.into(),
            project_name: Some("Dual Strand Wall".into()),
            generator_id: "strand-wall".into(),
            params,
            geometry_inputs: Some(vec![crate::model::GeometryInput::SvgPath {
                role: crate::model::GeometryRole::Outline,
                svg_path_d: "M -22 -22 L 22 -22 L 22 22 L -22 22 Z".to_string(),
                scale_mm_per_unit: 1.0,
            }]),
            machine_profile_id: "generic-dual-corexy".into(),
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

        let machine = find_machine_preset("generic-dual-corexy").unwrap();
        let materials = vec![
            find_material_preset("petg").unwrap(),
            find_material_preset("pla").unwrap(),
        ];
        let ir = run_pipeline(&spec, &machine, &materials).unwrap();

        assert!(ir.diagnostics.ok, "unexpected errors: {:?}", ir.diagnostics.findings);
        assert_eq!(ir.tools.len(), 2);
        assert!(ir.segments.iter().any(|s| s.kind == SegmentKind::ToolChange && s.tool_id == 1));
        assert!(ir.segments.iter().any(|s| s.role == SegmentRole::FreeStrand && s.tool_id == 1));
        assert!(ir.diagnostics.segment_metrics.iter().any(|m| m.unsupported_span_mm > 0.0));
    }

    #[test]
    fn strand_calib_generates_valid_ir() {
        let mut params = BTreeMap::new();
        params.insert("band_count".into(), json!(3));
        params.insert("band_height_mm".into(), json!(4.0));
        let spec = ProjectSpec {
            schema_version: SCHEMA_VERSION.into(),
            project_name: None,
            generator_id: "strand-calib".into(),
            params,
            geometry_inputs: None,
            machine_profile_id: "generic-marlin".into(),
            plate_type: None,
            tool_assignments: vec![ToolAssignment {
                tool_id: 0,
                material_profile_id: "petg".into(),
                temp_offset_c: 0.0,
                flow_multiplier: 1.0,
            }],
            output_target: OutputTarget::Gcode,
            safety: SafetyOptions::default(),
        };

        let machine = find_machine_preset("generic-marlin").unwrap();
        let material = find_material_preset("petg").unwrap();
        let ir = run_pipeline(&spec, &machine, &[material]).unwrap();
        assert!(ir.diagnostics.ok);
        assert!(ir.segments.iter().any(|s| s.role == SegmentRole::Calib));
    }

    #[test]
    fn cross_sections_and_nonplanar_start_z_work_cleanly() {
        let machine = find_machine_preset("generic-klipper").unwrap();
        let material = find_material_preset("pla").unwrap();

        for shape in ["circle", "squircle", "polygon", "flower", "oval"] {
            let mut params = BTreeMap::new();
            params.insert("height_mm".into(), json!(18.0));
            params.insert("base_radius_mm".into(), json!(20.0));
            params.insert("top_radius_mm".into(), json!(22.0));
            params.insert("cross_section".into(), json!(shape));
            params.insert("section_lobes".into(), json!(6));
            params.insert("nonplanar_start_z_mm".into(), json!(8.0));
            params.insert("wave_amplitude_mm".into(), json!(1.2));
            params.insert("wave_count".into(), json!(4));
            params.insert("flat_top_rim".into(), json!(false));
            params.insert("segments_per_rev".into(), json!(32));
            params.insert("layer_height_mm".into(), json!(0.4));
            params.insert("bottom_layers".into(), json!(1));

            let spec = ProjectSpec {
                schema_version: SCHEMA_VERSION.into(),
                project_name: None,
                generator_id: "nonplanar-vase".into(),
                params,
                geometry_inputs: None,
                machine_profile_id: "generic-klipper".into(),
                plate_type: None,
                tool_assignments: vec![ToolAssignment {
                    tool_id: 0,
                    material_profile_id: "pla".into(),
                    temp_offset_c: 0.0,
                    flow_multiplier: 1.0,
                }],
                output_target: OutputTarget::Gcode,
                safety: SafetyOptions::default(),
            };

            let ir = run_pipeline(&spec, &machine, std::slice::from_ref(&material)).unwrap();
            assert!(
                ir.diagnostics.ok,
                "cross_section '{shape}' failed: {:?}",
                ir.diagnostics.findings
            );
            assert!(
                ir.segments
                    .iter()
                    .any(|s| s.kind == SegmentKind::Extrude && s.role == SegmentRole::Wall && s.end_mm[2] <= 8.0),
                "expected planar lower wall below nonplanar_start_z_mm for '{shape}'"
            );
            assert!(
                ir.segments
                    .iter()
                    .any(|s| s.kind == SegmentKind::Extrude && s.role == SegmentRole::NonPlanarWall && s.end_mm[2] > 8.0),
                "expected nonplanar upper wall above nonplanar_start_z_mm for '{shape}'"
            );
        }
    }

    #[test]
    fn hybrid_vessel_transitions_smoothly_and_summarizes_span_warnings() {
        let machine = find_machine_preset("generic-klipper").unwrap();
        let material = find_material_preset("pla").unwrap();

        let mut params = BTreeMap::new();
        params.insert("height_mm".into(), json!(34.0));
        params.insert("base_radius_mm".into(), json!(20.0));
        params.insert("top_radius_mm".into(), json!(22.0));
        params.insert("cross_section".into(), json!("squircle"));
        params.insert("transition_z_mm".into(), json!(14.0));
        params.insert("wave_amplitude_mm".into(), json!(0.8));
        params.insert("wave_count".into(), json!(4));
        params.insert("fields_per_rev".into(), json!(12));
        params.insert("rounds".into(), json!(2));
        params.insert("top_rim_layers".into(), json!(2));
        params.insert("layer_height_mm".into(), json!(0.4));
        params.insert("bottom_layers".into(), json!(1));

        let spec = ProjectSpec {
            schema_version: SCHEMA_VERSION.into(),
            project_name: Some("Hybrid Test".into()),
            generator_id: "hybrid-vessel".into(),
            params,
            geometry_inputs: None,
            machine_profile_id: "generic-klipper".into(),
            plate_type: None,
            tool_assignments: vec![ToolAssignment {
                tool_id: 0,
                material_profile_id: "pla".into(),
                temp_offset_c: 0.0,
                flow_multiplier: 1.0,
            }],
            output_target: OutputTarget::Gcode,
            safety: SafetyOptions::default(),
        };

        let ir = run_pipeline(&spec, &machine, std::slice::from_ref(&material)).unwrap();
        assert!(ir.diagnostics.ok, "unexpected findings: {:?}", ir.diagnostics.findings);
        assert!(ir.segments.iter().any(|s| s.role == SegmentRole::Wall));
        assert!(ir.segments.iter().any(|s| s.role == SegmentRole::FreeStrand));
        let span_warnings: Vec<_> = ir
            .diagnostics
            .findings
            .iter()
            .filter(|f| f.code == "UNSUPPORTED_SPAN_WARNING")
            .collect();
        assert_eq!(span_warnings.len(), 0, "unexpected span warnings for dense lattice: {span_warnings:?}");

        // With wide 4-field lattice on a large radius, expect exactly 1 summarized span warning.
        let mut wide_spec = spec;
        wide_spec.params.insert("base_radius_mm".into(), json!(36.0));
        wide_spec.params.insert("top_radius_mm".into(), json!(36.0));
        wide_spec.params.insert("fields_per_rev".into(), json!(4));
        let wide_ir = run_pipeline(&wide_spec, &machine, &[material]).unwrap();
        let wide_warnings: Vec<_> = wide_ir
            .diagnostics
            .findings
            .iter()
            .filter(|f| f.code == "UNSUPPORTED_SPAN_WARNING")
            .collect();
        assert_eq!(wide_warnings.len(), 1, "expected 1 summarized span warning, got {:?}", wide_warnings);
    }

    #[test]
    fn flank_slope_limit_follows_head_envelope() {
        use crate::collision::flank_slope_limit_deg;

        let cone = HeadEnvelope::ConeCylinder {
            nozzle_tip_radius_mm: 1.0,
            cone_half_angle_deg: 60.0,
            carriage_radius_mm: 18.0,
            carriage_clearance_z_mm: 12.0,
        };
        let limit = flank_slope_limit_deg(&cone, [1.0, 0.0]).unwrap();
        assert!((limit - 30.0).abs() < 1e-9);

        // Asymmetric nozzle block: 1 mm high, reaches 2 mm towards +X and 4 mm towards -X.
        let poly = HeadEnvelope::LayeredPolygon {
            slices: vec![
                PolygonSlice {
                    z_above_tip_mm: 8.0,
                    polygon_xy_mm: vec![[-30.0, -30.0], [30.0, -30.0], [30.0, 30.0], [-30.0, 30.0]],
                },
                PolygonSlice {
                    z_above_tip_mm: 1.0,
                    polygon_xy_mm: vec![[-4.0, -2.0], [2.0, -2.0], [2.0, 2.0], [-4.0, 2.0]],
                },
            ],
        };
        let plus_x = flank_slope_limit_deg(&poly, [1.0, 0.0]).unwrap();
        let minus_x = flank_slope_limit_deg(&poly, [-3.0, 0.0]).unwrap();
        assert!((plus_x - 0.5_f64.atan().to_degrees()).abs() < 1.0, "got {plus_x}");
        assert!((minus_x - 0.25_f64.atan().to_degrees()).abs() < 1.0, "got {minus_x}");
        assert!(flank_slope_limit_deg(&poly, [0.0, 0.0]).is_none());
    }

    #[test]
    fn steep_strands_against_blunt_nozzle_raise_one_summarized_warning() {
        let spec = sample_vase_spec();
        let material = find_material_preset("pla").unwrap();

        // Default 45 deg cone: the sample vase stays well below the 45 deg flank limit.
        let machine = find_machine_preset("generic-klipper").unwrap();
        let ir = run_pipeline(&spec, &machine, std::slice::from_ref(&material)).unwrap();
        assert!(
            !ir.diagnostics.findings.iter().any(|f| f.code == "NOZZLE_FLANK_SLOPE"),
            "unexpected flank warning: {:?}",
            ir.diagnostics.findings
        );

        // Very blunt nozzle (85 deg half angle => 5 deg flank limit): the wave slopes exceed it.
        let mut blunt = machine.clone();
        blunt.extruders[0].head_envelope = HeadEnvelope::ConeCylinder {
            nozzle_tip_radius_mm: 1.0,
            cone_half_angle_deg: 85.0,
            carriage_radius_mm: 1.5,
            carriage_clearance_z_mm: 0.1,
        };
        let ir = run_pipeline(&spec, &blunt, std::slice::from_ref(&material)).unwrap();
        let flank: Vec<_> = ir
            .diagnostics
            .findings
            .iter()
            .filter(|f| f.code == "NOZZLE_FLANK_SLOPE")
            .collect();
        assert_eq!(flank.len(), 1, "expected one summarized flank warning, got {:?}", flank);
        assert_eq!(flank[0].severity, Severity::Warning);
        assert!(flank[0].segment_index.is_some());

        // Disabling the collision check also disables the flank check.
        let mut unchecked = spec.clone();
        unchecked.safety.collision_check = false;
        let ir = run_pipeline(&unchecked, &blunt, &[material]).unwrap();
        assert!(!ir.diagnostics.findings.iter().any(|f| f.code == "NOZZLE_FLANK_SLOPE"));
    }

    #[test]
    fn travel_sweeping_through_printed_wall_is_caught_between_clear_endpoints() {
        use crate::generators::nonplanar_vase::empty_ir;
        use crate::model::Segment;
        use crate::pipeline::process_ir;

        let seg = |kind: SegmentKind, end: [f64; 3]| Segment {
            kind,
            tool_id: 0,
            end_mm: end,
            width_mm: (kind == SegmentKind::Extrude).then_some(0.45),
            height_mm: (kind == SegmentKind::Extrude).then_some(0.2),
            speed_mm_s: 40.0,
            dwell_s: None,
            fan_part_pct: None,
            fan_aux_pct: None,
            nozzle_temp_c: None,
            retract: false,
            role: if kind == SegmentKind::Extrude { SegmentRole::Wall } else { SegmentRole::Travel },
            flags: Vec::new(),
        };
        let spec = sample_vase_spec();
        let machine = find_machine_preset("generic-klipper").unwrap();
        let material = find_material_preset("pla").unwrap();
        let build = |sweep_z: f64| {
            empty_ir(
                0,
                0.4,
                1.75,
                "pla",
                vec![
                    seg(SegmentKind::Travel, [90.0, 100.0, 10.0]),
                    // 20 mm wall at Z = 10 along X
                    seg(SegmentKind::Extrude, [110.0, 100.0, 10.0]),
                    seg(SegmentKind::Travel, [100.0, 70.0, 25.0]),
                    seg(SegmentKind::Travel, [100.0, 70.0, sweep_z]),
                    // Both ends are 30 mm from the wall (outside the 18 mm carriage radius),
                    // but the middle of the move crosses it.
                    seg(SegmentKind::Travel, [100.0, 130.0, sweep_z]),
                ],
            )
        };

        let low = process_ir(build(1.0), &spec, &machine, std::slice::from_ref(&material)).unwrap();
        let hits: Vec<_> = low
            .diagnostics
            .findings
            .iter()
            .filter(|f| f.code == "HEAD_COLLISION")
            .collect();
        assert_eq!(hits.len(), 1, "expected one collision on the sweeping travel, got {:?}", hits);
        assert_eq!(hits[0].segment_index, Some(4));
        assert!(low.diagnostics.segment_metrics[4].collision_margin_mm < 0.0);

        let high = process_ir(build(25.0), &spec, &machine, &[material]).unwrap();
        assert!(
            !high.diagnostics.findings.iter().any(|f| f.code == "HEAD_COLLISION"),
            "unexpected collision: {:?}",
            high.diagnostics.findings
        );
    }

    /// Vase with the default values of the SolidCraft export form, except for the wave height.
    fn export_form_vase(wave_amplitude_mm: f64) -> ToolpathIR {
        let mut spec = sample_vase_spec();
        for (key, value) in [
            ("height_mm", json!(50.0)),
            ("base_radius_mm", json!(28.0)),
            ("top_radius_mm", json!(34.0)),
            ("wave_amplitude_mm", json!(wave_amplitude_mm)),
            ("wave_count", json!(6)),
            ("bottom_layers", json!(2)),
            ("segments_per_rev", json!(96)),
        ] {
            spec.params.insert(key.into(), value);
        }
        let machine = find_machine_preset("generic-klipper").unwrap();
        run_pipeline(&spec, &machine, &[find_material_preset("pla").unwrap()]).unwrap()
    }

    #[test]
    fn export_form_defaults_do_not_report_a_collision_the_grid_made_up() {
        let ir = export_form_vase(1.6);
        assert!(ir.diagnostics.ok, "unexpected findings: {:?}", ir.diagnostics.findings);
        let tightest = ir
            .diagnostics
            .segment_metrics
            .iter()
            .map(|m| m.collision_margin_mm)
            .fold(f64::INFINITY, f64::min);
        assert!((0.0..0.2).contains(&tightest), "got {tightest}");

        // Higher waves on the same vase do bring the nozzle into the strand below.
        let steep = export_form_vase(2.4);
        assert!(steep.diagnostics.findings.iter().any(|f| f.code == "HEAD_COLLISION"));
    }

    #[test]
    fn exact_head_clearance_measures_the_path_instead_of_cell_centres() {
        use crate::model::Segment;

        let seg = |kind: SegmentKind, end: [f64; 3], width: f64| Segment {
            kind,
            tool_id: 0,
            end_mm: end,
            width_mm: Some(width),
            height_mm: Some(0.2),
            speed_mm_s: 40.0,
            dwell_s: None,
            fan_part_pct: None,
            fan_aux_pct: None,
            nozzle_temp_c: None,
            retract: false,
            role: SegmentRole::Wall,
            flags: Vec::new(),
        };
        let cone = HeadEnvelope::ConeCylinder {
            nozzle_tip_radius_mm: 1.5,
            cone_half_angle_deg: 45.0,
            carriage_radius_mm: 18.0,
            carriage_clearance_z_mm: 12.0,
        };
        let hf = HeightField::new(1.0);
        let top = [f64::NEG_INFINITY, 14.0];
        // Wall 5.9 mm from the nozzle axis, 4 mm above the tip. The cone is 4.4 mm up there.
        let wall = |width: f64| {
            [
                seg(SegmentKind::Travel, [5.9, -10.0, 14.0], width),
                seg(SegmentKind::Extrude, [5.9, 10.0, 14.0], width),
            ]
        };
        let mut budget = 1_000_000;
        let c = hf
            .exact_head_clearance(&wall(0.6), &top, [0.0, 0.0, 10.0], &cone, &mut budget)
            .unwrap();
        assert!((c - 0.4).abs() < 0.01, "got {c}");

        // The grid result stands for beads wider than a cell and when the budget is used up.
        assert!(hf.exact_head_clearance(&wall(2.0), &top, [0.0, 0.0, 10.0], &cone, &mut budget).is_none());
        let mut spent = 10;
        assert!(hf.exact_head_clearance(&wall(0.6), &top, [0.0, 0.0, 10.0], &cone, &mut spent).is_none());
    }
}
