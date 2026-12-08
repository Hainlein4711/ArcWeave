use std::f64::consts::TAU;

use crate::error::CoreError;
use crate::generators::nonplanar_vase::{
    build_tool_table, empty_ir_with_tools, enum_field, extract_outline, float_field, get_f64,
    get_str, get_u32, int_field, plate_center, sample_shaped_radius, smoothstep,
};
use crate::model::{
    MachineProfile, MaterialProfile, ProjectSpec, Segment, SegmentFlag, SegmentKind, SegmentRole,
    ToolpathIR,
};
use crate::traits::{GeneratorMetadata, ParameterSchema, PathGenerator};

pub struct HybridVesselGenerator;

impl PathGenerator for HybridVesselGenerator {
    fn id(&self) -> &'static str {
        "hybrid-vessel"
    }

    fn metadata(&self) -> GeneratorMetadata {
        GeneratorMetadata {
            id: self.id().to_string(),
            name: "Hybrid Vessel (Solid Base -> Free-Strand Crown)".to_string(),
            description: "Combines a closed planar/non-planar lower wall with a seamless transition into an open woven free-strand lattice crown and optional solid top rim.".to_string(),
            category: "Hybrid Non-Planar".to_string(),
        }
    }

    fn parameter_schema(&self) -> ParameterSchema {
        ParameterSchema {
            fields: vec![
                float_field("height_mm", "Height", Some("mm"), "Dimensions", "Total structure height.", 12.0, 400.0, 1.0, 44.0),
                float_field("base_radius_mm", "Base Radius", Some("mm"), "Dimensions", "Nominal radius at Z=0.", 8.0, 200.0, 0.5, 22.0),
                float_field("top_radius_mm", "Top Radius", Some("mm"), "Dimensions", "Nominal radius at top.", 8.0, 200.0, 0.5, 25.0),
                enum_field("profile_shape", "Profile Shape", "Dimensions", "Side profile interpolation curve.", &["cylinder", "taper", "bulge", "hourglass"], "bulge"),
                enum_field("cross_section", "Cross Section", "Dimensions", "Horizontal footprint preset (overridden if SVG/CAD outline is supplied).", &["circle", "squircle", "polygon", "flower", "oval"], "circle"),
                int_field("section_lobes", "Sides / Petals", "Dimensions", "Corner or petal count used by polygon and flower cross sections.", 3, 12, 6),
                float_field("transition_z_mm", "Lattice Transition Z", Some("mm"), "Hybrid", "Z height where the closed lower wall transitions into an open free-strand lattice.", 4.0, 350.0, 1.0, 18.0),
                float_field("wave_amplitude_mm", "Lower Wall Wave Amplitude", Some("mm"), "Hybrid", "Optional gentle Z-wave in the closed lower wall before leveling into the lattice.", 0.0, 6.0, 0.1, 0.8),
                int_field("wave_count", "Waves per Revolution", "Hybrid", "Wave cycles around the closed lower wall.", 1, 24, 5),
                int_field("top_rim_layers", "Closed Top Rim Rings", "Hybrid", "Solid reinforcing perimeter rings on top of the open lattice.", 0, 4, 2),
                float_field("row_height_mm", "Row Height", Some("mm"), "Free-Strand", "Vertical pitch per woven zigzag lattice row.", 0.8, 5.0, 0.1, 1.6),
                int_field("fields_per_rev", "Fields per Revolution", "Free-Strand", "Woven lattice fields around circumference.", 6, 48, 12),
                int_field("rounds", "Wall Rounds", "Free-Strand", "Concentric woven passes per row (1..3).", 1, 3, 2),
                float_field("twist_deg", "Total Twist", Some("deg"), "Free-Strand", "Helical phase rotation from bottom to top.", -720.0, 720.0, 5.0, 45.0),
                float_field("layer_height_mm", "Layer Height", Some("mm"), "Extrusion", "Layer pitch for the closed lower wall and top rim.", 0.1, 0.6, 0.02, 0.32),
                float_field("line_width_mm", "Line / Strand Width", Some("mm"), "Extrusion", "Extruded wall & strand bead width.", 0.3, 2.0, 0.05, 0.65),
                float_field("speed_mm_s", "Print Speed", Some("mm/s"), "Motion", "Nominal print speed.", 5.0, 200.0, 1.0, 30.0),
                int_field("bottom_layers", "Solid Bottom Layers", "Base", "Number of spiral-filled bottom layers (0 = open).", 0, 10, 2),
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
        let upper_assign = spec.tool_assignments.get(1).unwrap_or(base_assign);

        let base_ext = machine
            .extruders
            .iter()
            .find(|e| e.tool_id == base_assign.tool_id)
            .ok_or(CoreError::UnknownTool(base_assign.tool_id))?;
        let upper_ext = machine
            .extruders
            .iter()
            .find(|e| e.tool_id == upper_assign.tool_id)
            .ok_or(CoreError::UnknownTool(upper_assign.tool_id))?;

        let base_mat = materials
            .iter()
            .find(|m| m.id == base_assign.material_profile_id)
            .ok_or_else(|| CoreError::MissingMaterial(base_assign.material_profile_id.clone()))?;
        let upper_mat = materials
            .iter()
            .find(|m| m.id == upper_assign.material_profile_id)
            .ok_or_else(|| CoreError::MissingMaterial(upper_assign.material_profile_id.clone()))?;

        let height_mm = get_f64(&spec.params, "height_mm", 44.0, 10.0, 1000.0)?;
        let base_radius_mm = get_f64(&spec.params, "base_radius_mm", 22.0, 5.0, 400.0)?;
        let top_radius_mm = get_f64(&spec.params, "top_radius_mm", 25.0, 5.0, 400.0)?;
        let profile_shape = get_str(&spec.params, "profile_shape", "bulge");
        let cross_section = get_str(&spec.params, "cross_section", "circle");
        let section_lobes = get_u32(&spec.params, "section_lobes", 6, 3, 12)?;
        let transition_z_mm = get_f64(&spec.params, "transition_z_mm", 18.0, 2.0, 380.0)?;
        let wave_amp_mm = get_f64(&spec.params, "wave_amplitude_mm", 0.8, 0.0, 8.0)?;
        let wave_count = get_u32(&spec.params, "wave_count", 5, 1, 48)?;
        let top_rim_layers = get_u32(&spec.params, "top_rim_layers", 2, 0, 8)?;
        let row_height_mm = get_f64(&spec.params, "row_height_mm", 1.6, 0.6, 6.0)?;
        let fields_per_rev = get_u32(&spec.params, "fields_per_rev", 12, 4, 64)?;
        let rounds = get_u32(&spec.params, "rounds", 2, 1, 3)?;
        let twist_deg = get_f64(&spec.params, "twist_deg", 45.0, -3600.0, 3600.0)?;
        let layer_height_mm = get_f64(&spec.params, "layer_height_mm", 0.32, 0.08, 0.8)?;
        let line_width_mm = get_f64(&spec.params, "line_width_mm", 0.65, 0.25, 2.5)?;
        let speed_mm_s = get_f64(&spec.params, "speed_mm_s", 30.0, 3.0, 250.0)?;
        let bottom_layers = get_u32(&spec.params, "bottom_layers", 2, 0, 20)?;

        let center = plate_center(machine);
        let outline_poly = extract_outline(spec)?;
        let base_temp = base_mat.nozzle_temp_c + base_assign.temp_offset_c;
        let upper_temp = upper_mat.nozzle_temp_c + upper_assign.temp_offset_c;
        let base_fan_max = base_mat.cooling.max_fan_pct;
        let base_first_fan_off = base_mat.cooling.first_layers_fan_off;
        let strand_fan = upper_mat
            .free_strand
            .as_ref()
            .and_then(|fs| fs.strand_fan_pct)
            .unwrap_or(upper_mat.cooling.max_fan_pct);
        let strand_h = (upper_ext.nozzle_diameter_mm * 0.75).clamp(0.24, 0.65);

        let mut segments = Vec::new();
        let mut started = false;

        // 1. Solid spiral base layers (tool 0)
        for layer_idx in 0..bottom_layers {
            let z = (layer_idx as f64 + 1.0) * layer_height_mm;
            let fan = if layer_idx < base_first_fan_off {
                0.0
            } else {
                base_fan_max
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
                    height_mm: Some(layer_height_mm),
                    speed_mm_s: (speed_mm_s * 0.85).max(12.0),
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

        // Compute transition Z and vertical spans
        let start_wall_z = (bottom_layers as f64) * layer_height_mm + layer_height_mm;
        let rim_height = (top_rim_layers as f64) * layer_height_mm;
        let min_transition_z = start_wall_z + layer_height_mm * 3.0;
        let max_transition_z = (height_mm - rim_height - row_height_mm * 2.0).max(min_transition_z);
        let actual_transition_z = transition_z_mm.clamp(min_transition_z, max_transition_z);
        let lower_wall_top_z = (actual_transition_z - layer_height_mm * 0.5).max(start_wall_z + layer_height_mm * 2.0);
        let lower_wall_height = (lower_wall_top_z - start_wall_z).max(layer_height_mm * 2.0);
        let total_span_z = (height_mm - start_wall_z).max(layer_height_mm * 4.0);
        let u_transition = ((actual_transition_z - start_wall_z) / total_span_z).clamp(0.1, 0.9);
        let twist_rad = twist_deg.to_radians();

        // 2. Closed lower wall up to actual_transition_z (levels out cleanly before the collar ring)
        let lower_turns = (lower_wall_height / layer_height_mm).max(2.0);
        let segs_per_rev = (fields_per_rev * 4).clamp(48, 128);
        let lower_steps = (lower_turns * segs_per_rev as f64).ceil() as usize;

        let r_wall_start = sample_shaped_radius(
            0.0,
            0.0,
            base_radius_mm,
            top_radius_mm,
            profile_shape,
            cross_section,
            section_lobes,
            outline_poly.as_deref(),
        );
        if !started {
            segments.push(Segment {
                kind: SegmentKind::Travel,
                tool_id: base_assign.tool_id,
                end_mm: [center[0] + r_wall_start, center[1], start_wall_z],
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
        }

        let mut last_rev = 0_u32;
        for step in 0..=lower_steps {
            let local_u = step as f64 / lower_steps as f64;
            let rev_float = local_u * lower_turns;
            let rev_idx = rev_float.floor() as u32;
            let theta = rev_float * TAU;
            let global_u = local_u * u_transition;

            let ramp_in = (local_u / 0.18).clamp(0.0, 1.0);
            let ramp_out = ((1.0 - local_u) / 0.18).clamp(0.0, 1.0);
            let env = smoothstep(ramp_in) * smoothstep(ramp_out);
            let phase = theta * (wave_count as f64) - global_u * twist_rad;
            let z = (start_wall_z + local_u * lower_wall_height + wave_amp_mm * env * phase.sin())
                .clamp(layer_height_mm * 0.5, actual_transition_z - layer_height_mm * 0.25);

            let r = sample_shaped_radius(
                global_u,
                theta - global_u * twist_rad,
                base_radius_mm,
                top_radius_mm,
                profile_shape,
                cross_section,
                section_lobes,
                outline_poly.as_deref(),
            );
            let x = center[0] + r * theta.cos();
            let y = center[1] + r * theta.sin();

            if rev_idx > last_rev {
                last_rev = rev_idx;
                segments.push(Segment {
                    kind: SegmentKind::LayerMark,
                    tool_id: base_assign.tool_id,
                    end_mm: [x, y, z],
                    width_mm: None,
                    height_mm: None,
                    speed_mm_s: 0.0,
                    dwell_s: None,
                    fan_part_pct: None,
                    fan_aux_pct: None,
                    nozzle_temp_c: None,
                    retract: false,
                    role: SegmentRole::Wall,
                    flags: Vec::new(),
                });
            }

            let abs_layer = bottom_layers + rev_idx;
            let fan = if abs_layer < base_first_fan_off {
                0.0
            } else {
                base_fan_max
            };
            let role = if wave_amp_mm > 0.01 && env > 0.02 {
                SegmentRole::NonPlanarWall
            } else {
                SegmentRole::Wall
            };

            if step == 0 && started {
                segments.push(Segment {
                    kind: SegmentKind::Travel,
                    tool_id: base_assign.tool_id,
                    end_mm: [x, y, z],
                    width_mm: None,
                    height_mm: None,
                    speed_mm_s: 100.0,
                    dwell_s: None,
                    fan_part_pct: Some(fan),
                    fan_aux_pct: Some(base_mat.cooling.aux_fan_pct),
                    nozzle_temp_c: Some(base_temp),
                    retract: false,
                    role: SegmentRole::Travel,
                    flags: Vec::new(),
                });
            } else if step > 0 {
                segments.push(Segment {
                    kind: SegmentKind::Extrude,
                    tool_id: base_assign.tool_id,
                    end_mm: [x, y, z],
                    width_mm: Some(line_width_mm),
                    height_mm: Some(layer_height_mm),
                    speed_mm_s,
                    dwell_s: None,
                    fan_part_pct: Some(fan),
                    fan_aux_pct: Some(base_mat.cooling.aux_fan_pct),
                    nozzle_temp_c: Some(base_temp),
                    retract: false,
                    role,
                    flags: Vec::new(),
                });
            }
        }

        // Level collar ring at actual_transition_z starting seamlessly from lower wall end angle
        let collar_start_theta = lower_turns * TAU;
        let collar_steps = (fields_per_rev * 2) as usize;
        for step in 1..=collar_steps {
            let theta = collar_start_theta + (step as f64 / collar_steps as f64) * TAU;
            let r = sample_shaped_radius(
                u_transition,
                theta - u_transition * twist_rad,
                base_radius_mm,
                top_radius_mm,
                profile_shape,
                cross_section,
                section_lobes,
                outline_poly.as_deref(),
            );
            segments.push(Segment {
                kind: SegmentKind::Extrude,
                tool_id: base_assign.tool_id,
                end_mm: [
                    center[0] + r * theta.cos(),
                    center[1] + r * theta.sin(),
                    actual_transition_z,
                ],
                width_mm: Some(line_width_mm),
                height_mm: Some(layer_height_mm),
                speed_mm_s,
                dwell_s: None,
                fan_part_pct: Some(base_fan_max),
                fan_aux_pct: Some(base_mat.cooling.aux_fan_pct),
                nozzle_temp_c: Some(base_temp),
                retract: false,
                role: SegmentRole::Wall,
                flags: Vec::new(),
            });
        }

        // 3. Open woven free-strand lattice section (switches to tool 1 if dual-extruder profile)
        let lattice_start_z = actual_transition_z + strand_h * 0.35;
        let lattice_top_z = (height_mm - rim_height).max(lattice_start_z + row_height_mm * 2.0);
        let lattice_height = (lattice_top_z - lattice_start_z).max(row_height_mm * 2.0);
        let row_count = (lattice_height / row_height_mm).round().max(2.0) as u32;

        let twist_0 = u_transition * twist_rad;
        let r_lattice_start = sample_shaped_radius(
            u_transition,
            0.0,
            base_radius_mm,
            top_radius_mm,
            profile_shape,
            cross_section,
            section_lobes,
            outline_poly.as_deref(),
        );
        let lattice_start_xy = [
            center[0] + r_lattice_start * twist_0.cos(),
            center[1] + r_lattice_start * twist_0.sin(),
        ];
        if upper_assign.tool_id != base_assign.tool_id {
            segments.push(Segment {
                kind: SegmentKind::ToolChange,
                tool_id: upper_assign.tool_id,
                end_mm: [lattice_start_xy[0], lattice_start_xy[1], lattice_start_z],
                width_mm: None,
                height_mm: None,
                speed_mm_s: 0.0,
                dwell_s: None,
                fan_part_pct: None,
                fan_aux_pct: None,
                nozzle_temp_c: Some(upper_temp),
                retract: true,
                role: SegmentRole::FreeStrand,
                flags: Vec::new(),
            });
        } else {
            segments.push(Segment {
                kind: SegmentKind::Travel,
                tool_id: upper_assign.tool_id,
                end_mm: [lattice_start_xy[0], lattice_start_xy[1], lattice_start_z],
                width_mm: None,
                height_mm: None,
                speed_mm_s: 120.0,
                dwell_s: None,
                fan_part_pct: None,
                fan_aux_pct: None,
                nozzle_temp_c: Some(upper_temp),
                retract: true,
                role: SegmentRole::Travel,
                flags: Vec::new(),
            });
        }

        let strand_speed = speed_mm_s.min(45.0);
        for row in 0..row_count {
            let f0 = row as f64 / row_count as f64;
            let f1 = ((row + 1) as f64 / row_count as f64).min(1.0);
            let z_foot = lattice_start_z + f0 * lattice_height;
            let z_peak = lattice_start_z + f1 * lattice_height;
            let u_foot = u_transition + f0 * (1.0 - u_transition);
            let u_peak = u_transition + f1 * (1.0 - u_transition);
            let row_twist = u_foot * twist_rad
                + if row % 2 == 1 {
                    TAU / (fields_per_rev as f64 * 2.0)
                } else {
                    0.0
                };

            segments.push(Segment {
                kind: SegmentKind::LayerMark,
                tool_id: upper_assign.tool_id,
                end_mm: [lattice_start_xy[0], lattice_start_xy[1], z_peak],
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
                let radial_offset =
                    (round_idx as f64 - (rounds as f64 - 1.0) * 0.5) * line_width_mm * 0.9;
                for field in 0..fields_per_rev {
                    let theta_foot_a = (field as f64 / fields_per_rev as f64) * TAU + row_twist;
                    let theta_peak =
                        ((field as f64 + 0.5) / fields_per_rev as f64) * TAU + row_twist;
                    let theta_foot_b =
                        ((field + 1) as f64 / fields_per_rev as f64) * TAU + row_twist;

                    let r_peak = sample_shaped_radius(
                        u_peak,
                        theta_peak - u_peak * twist_rad,
                        base_radius_mm,
                        top_radius_mm,
                        profile_shape,
                        cross_section,
                        section_lobes,
                        outline_poly.as_deref(),
                    ) + radial_offset;
                    let r_foot_b = sample_shaped_radius(
                        u_foot,
                        theta_foot_b - u_foot * twist_rad,
                        base_radius_mm,
                        top_radius_mm,
                        profile_shape,
                        cross_section,
                        section_lobes,
                        outline_poly.as_deref(),
                    ) + radial_offset;

                    if field == 0 && (row > 0 || round_idx > 0) {
                        let r_foot_a = sample_shaped_radius(
                            u_foot,
                            theta_foot_a - u_foot * twist_rad,
                            base_radius_mm,
                            top_radius_mm,
                            profile_shape,
                            cross_section,
                            section_lobes,
                            outline_poly.as_deref(),
                        ) + radial_offset;
                        segments.push(Segment {
                            kind: SegmentKind::Extrude,
                            tool_id: upper_assign.tool_id,
                            end_mm: [
                                center[0] + r_foot_a * theta_foot_a.cos(),
                                center[1] + r_foot_a * theta_foot_a.sin(),
                                z_foot,
                            ],
                            width_mm: Some(line_width_mm),
                            height_mm: Some(strand_h),
                            speed_mm_s: strand_speed,
                            dwell_s: None,
                            fan_part_pct: Some(strand_fan),
                            fan_aux_pct: Some(upper_mat.cooling.aux_fan_pct),
                            nozzle_temp_c: Some(upper_temp),
                            retract: false,
                            role: SegmentRole::FreeStrand,
                            flags: vec![SegmentFlag::FreeAir],
                        });
                    }

                    segments.push(Segment {
                        kind: SegmentKind::Extrude,
                        tool_id: upper_assign.tool_id,
                        end_mm: [
                            center[0] + r_peak * theta_peak.cos(),
                            center[1] + r_peak * theta_peak.sin(),
                            z_peak,
                        ],
                        width_mm: Some(line_width_mm),
                        height_mm: Some(strand_h),
                        speed_mm_s: strand_speed,
                        dwell_s: None,
                        fan_part_pct: Some(strand_fan),
                        fan_aux_pct: Some(upper_mat.cooling.aux_fan_pct),
                        nozzle_temp_c: Some(upper_temp),
                        retract: false,
                        role: SegmentRole::FreeStrand,
                        flags: vec![SegmentFlag::FreeAir],
                    });

                    segments.push(Segment {
                        kind: SegmentKind::Extrude,
                        tool_id: upper_assign.tool_id,
                        end_mm: [
                            center[0] + r_foot_b * theta_foot_b.cos(),
                            center[1] + r_foot_b * theta_foot_b.sin(),
                            z_foot,
                        ],
                        width_mm: Some(line_width_mm),
                        height_mm: Some(strand_h),
                        speed_mm_s: strand_speed,
                        dwell_s: None,
                        fan_part_pct: Some(strand_fan),
                        fan_aux_pct: Some(upper_mat.cooling.aux_fan_pct),
                        nozzle_temp_c: Some(upper_temp),
                        retract: false,
                        role: SegmentRole::FreeStrand,
                        flags: vec![SegmentFlag::FreeAir],
                    });
                }
            }
        }

        // 4. Optional closed reinforcing top rim rings
        let rim_steps = collar_steps;
        let r_rim_start = sample_shaped_radius(
            1.0,
            -twist_rad,
            base_radius_mm,
            top_radius_mm,
            profile_shape,
            cross_section,
            section_lobes,
            outline_poly.as_deref(),
        );
        for rim_idx in 0..top_rim_layers {
            let z_rim = lattice_top_z + ((rim_idx + 1) as f64) * (rim_height / (top_rim_layers as f64)).max(layer_height_mm);
            if rim_idx == 0 {
                // Lift safely above peaks then travel to the perimeter rim start so we never cut across the interior
                let last_xy = segments
                    .last()
                    .map(|s| [s.end_mm[0], s.end_mm[1]])
                    .unwrap_or([center[0] + r_rim_start, center[1]]);
                segments.push(Segment {
                    kind: SegmentKind::Travel,
                    tool_id: upper_assign.tool_id,
                    end_mm: [last_xy[0], last_xy[1], z_rim],
                    width_mm: None,
                    height_mm: None,
                    speed_mm_s: 120.0,
                    dwell_s: None,
                    fan_part_pct: None,
                    fan_aux_pct: None,
                    nozzle_temp_c: Some(upper_temp),
                    retract: true,
                    role: SegmentRole::Travel,
                    flags: Vec::new(),
                });
                segments.push(Segment {
                    kind: SegmentKind::Travel,
                    tool_id: upper_assign.tool_id,
                    end_mm: [center[0] + r_rim_start, center[1], z_rim],
                    width_mm: None,
                    height_mm: None,
                    speed_mm_s: 120.0,
                    dwell_s: None,
                    fan_part_pct: None,
                    fan_aux_pct: None,
                    nozzle_temp_c: Some(upper_temp),
                    retract: false,
                    role: SegmentRole::Travel,
                    flags: Vec::new(),
                });
            }
            segments.push(Segment {
                kind: SegmentKind::LayerMark,
                tool_id: upper_assign.tool_id,
                end_mm: [center[0] + r_rim_start, center[1], z_rim],
                width_mm: None,
                height_mm: None,
                speed_mm_s: 0.0,
                dwell_s: None,
                fan_part_pct: None,
                fan_aux_pct: None,
                nozzle_temp_c: None,
                retract: false,
                role: SegmentRole::Wall,
                flags: Vec::new(),
            });
            for step in 1..=rim_steps {
                let theta = (step as f64 / rim_steps as f64) * TAU;
                let r = sample_shaped_radius(
                    1.0,
                    theta - twist_rad,
                    base_radius_mm,
                    top_radius_mm,
                    profile_shape,
                    cross_section,
                    section_lobes,
                    outline_poly.as_deref(),
                );
                segments.push(Segment {
                    kind: SegmentKind::Extrude,
                    tool_id: upper_assign.tool_id,
                    end_mm: [
                        center[0] + r * theta.cos(),
                        center[1] + r * theta.sin(),
                        z_rim,
                    ],
                    width_mm: Some(line_width_mm),
                    height_mm: Some(layer_height_mm),
                    speed_mm_s: strand_speed,
                    dwell_s: None,
                    fan_part_pct: Some(strand_fan),
                    fan_aux_pct: Some(upper_mat.cooling.aux_fan_pct),
                    nozzle_temp_c: Some(upper_temp),
                    retract: false,
                    role: SegmentRole::Wall,
                    flags: Vec::new(),
                });
            }
        }

        let tools = build_tool_table(machine, spec);
        Ok(empty_ir_with_tools(tools, segments))
    }
}
