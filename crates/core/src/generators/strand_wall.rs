use std::f64::consts::TAU;

use crate::error::CoreError;
use crate::generators::nonplanar_vase::{
    build_tool_table, empty_ir_with_tools, enum_field, extract_outline, float_field, get_f64,
    get_str, get_u32, int_field, plate_center, sample_shaped_radius,
};
use crate::model::{
    MachineProfile, MaterialProfile, ProjectSpec, Segment, SegmentFlag, SegmentKind, SegmentRole,
    ToolpathIR,
};
use crate::traits::{GeneratorMetadata, ParameterSchema, PathGenerator};

pub struct StrandWallGenerator;

impl PathGenerator for StrandWallGenerator {
    fn id(&self) -> &'static str {
        "strand-wall"
    }

    fn metadata(&self) -> GeneratorMetadata {
        GeneratorMetadata {
            id: self.id().to_string(),
            name: "Free-Strand Woven Wall".to_string(),
            description: "Open zigzag free-strand lattice wall with optional solid spiral base, multi-round thickness, SVG/polyline outlines, and multi-extruder support.".to_string(),
            category: "Free-Strand Structures".to_string(),
        }
    }

    fn parameter_schema(&self) -> ParameterSchema {
        ParameterSchema {
            fields: vec![
                float_field("height_mm", "Height", Some("mm"), "Dimensions", "Total structure height.", 6.0, 400.0, 1.0, 48.0),
                float_field("base_radius_mm", "Base Radius", Some("mm"), "Dimensions", "Nominal radius at Z=0.", 8.0, 200.0, 0.5, 32.0),
                float_field("top_radius_mm", "Top Radius", Some("mm"), "Dimensions", "Nominal radius at top.", 8.0, 200.0, 0.5, 38.0),
                enum_field("profile_shape", "Profile Shape", "Dimensions", "Side profile interpolation curve.", &["cylinder", "taper", "bulge", "hourglass"], "bulge"),
                enum_field("cross_section", "Cross Section", "Dimensions", "Horizontal base footprint preset (overridden if SVG/CAD outline is supplied).", &["circle", "squircle", "polygon", "flower", "oval"], "circle"),
                int_field("section_lobes", "Sides / Petals", "Dimensions", "Corner or petal count used by polygon and flower cross sections.", 3, 12, 6),
                float_field("row_height_mm", "Row Height", Some("mm"), "Free-Strand", "Vertical pitch per woven zigzag row.", 0.6, 6.0, 0.1, 2.0),
                int_field("fields_per_rev", "Fields per Revolution", "Free-Strand", "Number of zigzag wave fields around circumference.", 4, 48, 12),
                int_field("rounds", "Wall Rounds", "Free-Strand", "Concentric woven passes per row (1..3).", 1, 3, 2),
                float_field("line_width_mm", "Strand Width", Some("mm"), "Extrusion", "Extruded strand width.", 0.3, 2.2, 0.05, 0.7),
                float_field("speed_mm_s", "Print Speed", Some("mm/s"), "Motion", "Nominal free-strand extrusion speed.", 5.0, 150.0, 1.0, 18.0),
                int_field("bottom_layers", "Solid Bottom Layers", "Base", "Number of spiral-filled bottom layers (0 = open).", 0, 10, 2),
                float_field("twist_deg", "Total Twist", Some("deg"), "Free-Strand", "Phase rotation across height.", -720.0, 720.0, 5.0, 45.0),
            ],
        }
    }

    fn generate(
        &self,
        spec: &ProjectSpec,
        machine: &MachineProfile,
        materials: &[MaterialProfile],
    ) -> Result<ToolpathIR, CoreError> {
        let base_assign = spec
            .tool_assignments
            .first()
            .ok_or_else(|| CoreError::InvalidSpec("at least one tool assignment is required".into()))?;
        let strand_assign = spec.tool_assignments.get(1).unwrap_or(base_assign);

        let base_ext = machine
            .extruders
            .iter()
            .find(|e| e.tool_id == base_assign.tool_id)
            .ok_or(CoreError::UnknownTool(base_assign.tool_id))?;
        let strand_ext = machine
            .extruders
            .iter()
            .find(|e| e.tool_id == strand_assign.tool_id)
            .ok_or(CoreError::UnknownTool(strand_assign.tool_id))?;

        let base_mat = materials
            .iter()
            .find(|m| m.id == base_assign.material_profile_id)
            .ok_or_else(|| CoreError::MissingMaterial(base_assign.material_profile_id.clone()))?;
        let strand_mat = materials
            .iter()
            .find(|m| m.id == strand_assign.material_profile_id)
            .ok_or_else(|| CoreError::MissingMaterial(strand_assign.material_profile_id.clone()))?;

        let height_mm = get_f64(&spec.params, "height_mm", 48.0, 4.0, 1000.0)?;
        let base_radius_mm = get_f64(&spec.params, "base_radius_mm", 32.0, 5.0, 400.0)?;
        let top_radius_mm = get_f64(&spec.params, "top_radius_mm", 38.0, 5.0, 400.0)?;
        let profile_shape = get_str(&spec.params, "profile_shape", "bulge");
        let cross_section = get_str(&spec.params, "cross_section", "circle");
        let section_lobes = get_u32(&spec.params, "section_lobes", 6, 3, 12)?;
        let row_height_mm = get_f64(&spec.params, "row_height_mm", 2.0, 0.4, 8.0)?;
        let fields_per_rev = get_u32(&spec.params, "fields_per_rev", 12, 4, 64)?;
        let rounds = get_u32(&spec.params, "rounds", 2, 1, 3)?;
        let line_width_mm = get_f64(
            &spec.params,
            "line_width_mm",
            (strand_ext.nozzle_diameter_mm * 1.15).clamp(0.35, 2.2),
            0.2,
            3.0,
        )?;
        let speed_mm_s = get_f64(&spec.params, "speed_mm_s", 18.0, 3.0, 200.0)?;
        let bottom_layers = get_u32(&spec.params, "bottom_layers", 2, 0, 20)?;
        let twist_deg = get_f64(&spec.params, "twist_deg", 45.0, -3600.0, 3600.0)?;

        let center = plate_center(machine);
        let outline_poly = extract_outline(spec)?;
        let base_layer_h = (base_ext.nozzle_diameter_mm * 0.55).clamp(0.14, 0.45);
        let base_temp = base_mat.nozzle_temp_c + base_assign.temp_offset_c;
        let strand_temp = strand_mat.nozzle_temp_c + strand_assign.temp_offset_c;

        let mut segments = Vec::new();
        let mut started = false;

        // 1. Optional solid spiral bottom layers (using base_assign / tool_id 0)
        for layer_idx in 0..bottom_layers {
            let z = (layer_idx as f64 + 1.0) * base_layer_h;
            let fan = if layer_idx < base_mat.cooling.first_layers_fan_off {
                0.0
            } else {
                base_mat.cooling.max_fan_pct
            };
            let base_w = (base_ext.nozzle_diameter_mm * 1.2).max(0.35);
            let r_outer = sample_shaped_radius(
                0.0,
                0.0,
                base_radius_mm,
                top_radius_mm,
                profile_shape,
                cross_section,
                section_lobes,
                outline_poly.as_deref(),
            ) - base_w * 0.5;
            let rings = (r_outer / base_w).max(1.0);
            let steps = (rings * 48.0).ceil() as usize;

            if !started {
                segments.push(Segment {
                    kind: SegmentKind::Travel,
                    tool_id: base_assign.tool_id,
                    end_mm: [center[0], center[1], z],
                    width_mm: None,
                    height_mm: None,
                    speed_mm_s: 120.0,
                    dwell_s: None,
                    fan_part_pct: Some(0.0),
                    fan_aux_pct: Some(0.0),
                    nozzle_temp_c: Some(base_temp),
                    retract: false,
                    role: SegmentRole::Travel,
                    flags: Vec::new(),
                });
                started = true;
            } else {
                segments.push(Segment {
                    kind: SegmentKind::LayerMark,
                    tool_id: base_assign.tool_id,
                    end_mm: [center[0], center[1], z],
                    width_mm: None,
                    height_mm: None,
                    speed_mm_s: 0.0,
                    dwell_s: None,
                    fan_part_pct: None,
                    fan_aux_pct: None,
                    nozzle_temp_c: None,
                    retract: false,
                    role: SegmentRole::Bottom,
                    flags: Vec::new(),
                });
            }

            for s in 1..=steps {
                let frac = s as f64 / steps as f64;
                let theta = frac * rings * TAU;
                let r = sample_shaped_radius(
                    0.0,
                    theta,
                    base_radius_mm,
                    top_radius_mm,
                    profile_shape,
                    cross_section,
                    section_lobes,
                    outline_poly.as_deref(),
                ) * frac;
                segments.push(Segment {
                    kind: SegmentKind::Extrude,
                    tool_id: base_assign.tool_id,
                    end_mm: [center[0] + r * theta.cos(), center[1] + r * theta.sin(), z],
                    width_mm: Some(base_w),
                    height_mm: Some(base_layer_h),
                    speed_mm_s: 35.0,
                    dwell_s: None,
                    fan_part_pct: Some(fan),
                    fan_aux_pct: Some(base_mat.cooling.aux_fan_pct),
                    nozzle_temp_c: Some(base_temp),
                    retract: false,
                    role: SegmentRole::Bottom,
                    flags: Vec::new(),
                });
            }
        }

        // 2. Anchor ring + woven free-strand rows (potentially on secondary extruder tool_id > 0)
        let start_z = (bottom_layers as f64) * base_layer_h + base_layer_h;
        let wall_height = (height_mm - start_z).max(row_height_mm * 2.0);
        let row_count = (wall_height / row_height_mm).round().max(2.0) as u32;
        let strand_fan = strand_mat
            .free_strand
            .as_ref()
            .and_then(|fs| fs.strand_fan_pct)
            .unwrap_or(strand_mat.cooling.max_fan_pct);
        let strand_h = (strand_ext.nozzle_diameter_mm * 0.75).clamp(0.24, 0.65);

        let r0 = sample_shaped_radius(
            0.0,
            0.0,
            base_radius_mm,
            top_radius_mm,
            profile_shape,
            cross_section,
            section_lobes,
            outline_poly.as_deref(),
        );
        if started && strand_assign.tool_id != base_assign.tool_id {
            segments.push(Segment {
                kind: SegmentKind::ToolChange,
                tool_id: strand_assign.tool_id,
                end_mm: [center[0] + r0, center[1], start_z],
                width_mm: None,
                height_mm: None,
                speed_mm_s: 0.0,
                dwell_s: None,
                fan_part_pct: None,
                fan_aux_pct: None,
                nozzle_temp_c: Some(strand_temp),
                retract: true,
                role: SegmentRole::FreeStrand,
                flags: Vec::new(),
            });
        }

        // Move to outer anchor start
        segments.push(Segment {
            kind: SegmentKind::Travel,
            tool_id: strand_assign.tool_id,
            end_mm: [center[0] + r0, center[1], start_z],
            width_mm: None,
            height_mm: None,
            speed_mm_s: 100.0,
            dwell_s: None,
            fan_part_pct: Some(strand_fan),
            fan_aux_pct: Some(strand_mat.cooling.aux_fan_pct),
            nozzle_temp_c: Some(strand_temp),
            retract: false,
            role: SegmentRole::Travel,
            flags: Vec::new(),
        });

        // Flat anchor ring to bond first wave feet cleanly
        let anchor_steps = (fields_per_rev * 2) as usize;
        for step in 1..=anchor_steps {
            let theta = (step as f64 / anchor_steps as f64) * TAU;
            let r = sample_shaped_radius(
                0.0,
                theta,
                base_radius_mm,
                top_radius_mm,
                profile_shape,
                cross_section,
                section_lobes,
                outline_poly.as_deref(),
            );
            segments.push(Segment {
                kind: SegmentKind::Extrude,
                tool_id: strand_assign.tool_id,
                end_mm: [center[0] + r * theta.cos(), center[1] + r * theta.sin(), start_z],
                width_mm: Some(line_width_mm),
                height_mm: Some(strand_h),
                speed_mm_s: speed_mm_s.max(15.0),
                dwell_s: None,
                fan_part_pct: Some(if bottom_layers == 0 { 0.0 } else { strand_fan }),
                fan_aux_pct: Some(strand_mat.cooling.aux_fan_pct),
                nozzle_temp_c: Some(strand_temp),
                retract: false,
                role: SegmentRole::Wall,
                flags: Vec::new(),
            });
        }

        // Zigzag woven rows: each field climbs from a foot on row-1 to a peak and lands on the next foot.
        let twist_rad = twist_deg.to_radians();
        for row in 0..row_count {
            let u_base = row as f64 / row_count as f64;
            let u_top = ((row + 1) as f64 / row_count as f64).min(1.0);
            let z_foot = start_z + u_base * wall_height;
            let z_peak = start_z + u_top * wall_height;
            let row_twist = u_base * twist_rad + if row % 2 == 1 { TAU / (fields_per_rev as f64 * 2.0) } else { 0.0 };

            segments.push(Segment {
                kind: SegmentKind::LayerMark,
                tool_id: strand_assign.tool_id,
                end_mm: [center[0] + r0, center[1], z_peak],
                width_mm: None,
                height_mm: None,
                speed_mm_s: 0.0,
                dwell_s: None,
                fan_part_pct: None,
                fan_aux_pct: None,
                nozzle_temp_c: None,
                retract: false,
                role: SegmentRole::FreeStrand,
                flags: Vec::new(),
            });

            for round_idx in 0..rounds {
                let radial_offset = (round_idx as f64 - (rounds as f64 - 1.0) * 0.5) * line_width_mm * 0.9;
                for field in 0..fields_per_rev {
                    let theta_foot_a = (field as f64 / fields_per_rev as f64) * TAU + row_twist;
                    let theta_peak = ((field as f64 + 0.5) / fields_per_rev as f64) * TAU + row_twist;
                    let theta_foot_b = ((field + 1) as f64 / fields_per_rev as f64) * TAU + row_twist;

                    let r_peak = sample_shaped_radius(
                        u_top,
                        theta_peak - u_top * twist_rad,
                        base_radius_mm,
                        top_radius_mm,
                        profile_shape,
                        cross_section,
                        section_lobes,
                        outline_poly.as_deref(),
                    ) + radial_offset;
                    let r_foot_b = sample_shaped_radius(
                        u_base,
                        theta_foot_b - u_base * twist_rad,
                        base_radius_mm,
                        top_radius_mm,
                        profile_shape,
                        cross_section,
                        section_lobes,
                        outline_poly.as_deref(),
                    ) + radial_offset;

                    // Anchor initial foot on new rows or extra rounds so fields never jump across a neighbor crest
                    if field == 0 && (row > 0 || round_idx > 0) {
                        let r_foot_a = sample_shaped_radius(
                            u_base,
                            theta_foot_a - u_base * twist_rad,
                            base_radius_mm,
                            top_radius_mm,
                            profile_shape,
                            cross_section,
                            section_lobes,
                            outline_poly.as_deref(),
                        ) + radial_offset;
                        segments.push(Segment {
                            kind: SegmentKind::Extrude,
                            tool_id: strand_assign.tool_id,
                            end_mm: [
                                center[0] + r_foot_a * theta_foot_a.cos(),
                                center[1] + r_foot_a * theta_foot_a.sin(),
                                z_foot,
                            ],
                            width_mm: Some(line_width_mm),
                            height_mm: Some(strand_h),
                            speed_mm_s,
                            dwell_s: None,
                            fan_part_pct: Some(strand_fan),
                            fan_aux_pct: Some(strand_mat.cooling.aux_fan_pct),
                            nozzle_temp_c: Some(strand_temp),
                            retract: false,
                            role: SegmentRole::FreeStrand,
                            flags: vec![SegmentFlag::FreeAir],
                        });
                    }

                    // Rising free strand to peak
                    segments.push(Segment {
                        kind: SegmentKind::Extrude,
                        tool_id: strand_assign.tool_id,
                        end_mm: [
                            center[0] + r_peak * theta_peak.cos(),
                            center[1] + r_peak * theta_peak.sin(),
                            z_peak,
                        ],
                        width_mm: Some(line_width_mm),
                        height_mm: Some(strand_h),
                        speed_mm_s,
                        dwell_s: None,
                        fan_part_pct: Some(strand_fan),
                        fan_aux_pct: Some(strand_mat.cooling.aux_fan_pct),
                        nozzle_temp_c: Some(strand_temp),
                        retract: false,
                        role: SegmentRole::FreeStrand,
                        flags: vec![SegmentFlag::FreeAir],
                    });

                    // Descending free strand to next foot
                    segments.push(Segment {
                        kind: SegmentKind::Extrude,
                        tool_id: strand_assign.tool_id,
                        end_mm: [
                            center[0] + r_foot_b * theta_foot_b.cos(),
                            center[1] + r_foot_b * theta_foot_b.sin(),
                            z_foot,
                        ],
                        width_mm: Some(line_width_mm),
                        height_mm: Some(strand_h),
                        speed_mm_s,
                        dwell_s: None,
                        fan_part_pct: Some(strand_fan),
                        fan_aux_pct: Some(strand_mat.cooling.aux_fan_pct),
                        nozzle_temp_c: Some(strand_temp),
                        retract: false,
                        role: SegmentRole::FreeStrand,
                        flags: vec![SegmentFlag::FreeAir],
                    });
                }
            }
        }

        let tools = build_tool_table(machine, spec);
        Ok(empty_ir_with_tools(tools, segments))
    }
}
