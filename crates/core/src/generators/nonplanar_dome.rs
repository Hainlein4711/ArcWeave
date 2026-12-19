use std::f64::consts::{FRAC_PI_2, PI, TAU};

use crate::error::CoreError;
use crate::generators::nonplanar_vase::{
    build_tool_table, empty_ir_with_tools, enum_field, float_field, get_f64, get_str, get_u32,
    int_field, plate_center,
};
use crate::model::{
    MachineProfile, MaterialProfile, ProjectSpec, Segment, SegmentKind, SegmentRole, ToolpathIR,
};
use crate::traits::{GeneratorMetadata, ParameterSchema, PathGenerator};

pub struct NonPlanarDomeGenerator;

impl PathGenerator for NonPlanarDomeGenerator {
    fn id(&self) -> &'static str {
        "nonplanar-dome"
    }

    fn metadata(&self) -> GeneratorMetadata {
        GeneratorMetadata {
            id: self.id().to_string(),
            name: "Non-Planar Dome / Lamp Shade".to_string(),
            description: "True 3D non-planar dome, bowl, or lamp shade with curved iso-elevation shells and optional radial ripples (zero stair-stepping).".to_string(),
            category: "Parametric Vessels".to_string(),
        }
    }

    fn parameter_schema(&self) -> ParameterSchema {
        ParameterSchema {
            fields: vec![
                float_field("base_radius_mm", "Base Radius", Some("mm"), "Dimensions", "Outer radius at Z = 0.", 15.0, 180.0, 1.0, 50.0),
                float_field("height_mm", "Dome Height", Some("mm"), "Dimensions", "Total dome height.", 10.0, 200.0, 1.0, 45.0),
                enum_field("dome_shape", "Dome Profile", "Dimensions", "Curvature profile from base to apex.", &["spherical", "parabolic", "catenary"], "spherical"),
                float_field("top_hole_radius_mm", "Top Opening Radius", Some("mm"), "Dimensions", "Optional central aperture radius at the top (e.g. 20 mm for E27 lamp shade; 0 = closed dome).", 0.0, 120.0, 0.5, 0.0),
                float_field("ripple_amplitude_mm", "Ripple Amplitude", Some("mm"), "Non-Planar", "Optional sinusoidal Z ripple amplitude along the shell.", 0.0, 6.0, 0.1, 0.0),
                int_field("ripple_count", "Ripple Lobes", "Non-Planar", "Number of radial ripple waves around the circumference.", 1, 24, 8),
                float_field("layer_height_mm", "Layer Height", Some("mm"), "Extrusion", "Shell spacing / nominal layer height.", 0.08, 0.6, 0.02, 0.2),
                float_field("line_width_mm", "Line Width", Some("mm"), "Extrusion", "Extruded bead width.", 0.25, 1.5, 0.05, 0.5),
                int_field("wall_layers", "Shell Layers", "Extrusion", "Number of stacked non-planar shells.", 1, 6, 2),
                float_field("speed_mm_s", "Print Speed", Some("mm/s"), "Motion", "Target tangential print speed.", 5.0, 200.0, 1.0, 40.0),
                int_field("segments_per_rev", "Segments per Revolution", "Quality", "Angular discretization resolution.", 24, 240, 96),
            ],
        }
    }

    fn generate(
        &self,
        spec: &ProjectSpec,
        machine: &MachineProfile,
        materials: &[MaterialProfile],
    ) -> Result<ToolpathIR, CoreError> {
        let assign = spec
            .tool_assignments
            .first()
            .ok_or_else(|| CoreError::InvalidSpec("at least one tool assignment is required".into()))?;
        let ext = machine
            .extruders
            .iter()
            .find(|e| e.tool_id == assign.tool_id)
            .ok_or(CoreError::UnknownTool(assign.tool_id))?;
        let mat = materials
            .iter()
            .find(|m| m.id == assign.material_profile_id)
            .ok_or_else(|| CoreError::MissingMaterial(assign.material_profile_id.clone()))?;

        let base_r = get_f64(&spec.params, "base_radius_mm", 50.0, 10.0, 250.0)?;
        let height_mm = get_f64(&spec.params, "height_mm", 45.0, 8.0, 300.0)?;
        let dome_shape = get_str(&spec.params, "dome_shape", "spherical");
        let top_hole_r = get_f64(&spec.params, "top_hole_radius_mm", 0.0, 0.0, 200.0)?;
        if top_hole_r >= base_r - 2.0 {
            return Err(CoreError::InvalidParameter {
                field: "top_hole_radius_mm".to_string(),
                reason: "must be at least 2 mm smaller than base_radius_mm".to_string(),
            });
        }
        let ripple_amp = get_f64(&spec.params, "ripple_amplitude_mm", 0.0, 0.0, 10.0)?;
        let ripple_count = get_u32(&spec.params, "ripple_count", 8, 1, 36)? as f64;
        let layer_h = get_f64(
            &spec.params,
            "layer_height_mm",
            (ext.nozzle_diameter_mm * 0.5).clamp(0.1, 0.4),
            0.05,
            0.8,
        )?;
        let line_w = get_f64(
            &spec.params,
            "line_width_mm",
            (ext.nozzle_diameter_mm * 1.25).clamp(0.3, 1.5),
            0.2,
            2.0,
        )?;
        let wall_layers = get_u32(&spec.params, "wall_layers", 2, 1, 8)?;
        let speed = get_f64(&spec.params, "speed_mm_s", 40.0, 2.0, 300.0)?;
        let segs_per_rev = get_u32(&spec.params, "segments_per_rev", 96, 16, 360)? as usize;

        let nozzle_temp = mat.nozzle_temp_c + assign.temp_offset_c;
        let center = plate_center(machine);
        let mut segments = Vec::new();

        // Approximate meridian arc length to choose spiral revolution count
        let meridian_len = ((base_r - top_hole_r).hypot(height_mm) * 1.25).max(line_w * 4.0);
        let turns = (meridian_len / line_w).max(4.0);
        let total_steps = (turns * segs_per_rev as f64).ceil() as usize;

        // 1. Planar adhesion base ring at Z = layer_h
        let start_pt = [center[0] + base_r, center[1], layer_h];
        segments.push(Segment {
            kind: SegmentKind::Travel,
            tool_id: assign.tool_id,
            end_mm: start_pt,
            width_mm: None,
            height_mm: None,
            speed_mm_s: 120.0,
            dwell_s: None,
            fan_part_pct: Some(0.0),
            fan_aux_pct: Some(0.0),
            nozzle_temp_c: Some(nozzle_temp),
            retract: false,
            role: SegmentRole::Travel,
            flags: Vec::new(),
        });
        for i in 1..=segs_per_rev {
            let phi = TAU * (i as f64 / segs_per_rev as f64);
            segments.push(Segment {
                kind: SegmentKind::Extrude,
                tool_id: assign.tool_id,
                end_mm: [center[0] + base_r * phi.cos(), center[1] + base_r * phi.sin(), layer_h],
                width_mm: Some(line_w),
                height_mm: Some(layer_h),
                speed_mm_s: (speed * 0.6).max(12.0),
                dwell_s: None,
                fan_part_pct: Some(0.0),
                fan_aux_pct: Some(0.0),
                nozzle_temp_c: Some(nozzle_temp),
                retract: false,
                role: SegmentRole::Bottom,
                flags: Vec::new(),
            });
        }

        // 2. Bottom-up non-planar dome shells (Z monotonically increases -> collision-free)
        let fan_pct = if mat.cooling.first_layers_fan_off > 1 {
            mat.cooling.max_fan_pct * 0.7
        } else {
            mat.cooling.max_fan_pct
        };

        if wall_layers == 1 {
            for step in 1..=total_steps {
                let s = step as f64 / total_steps as f64;
                let phi = TAU * s * turns;
                let (r, z_base) = sample_dome_rz(s, base_r, top_hole_r, height_mm, layer_h, dome_shape);
                let r_eff = r.max(0.4);
                let z_rip = ripple_amp * (s * PI).sin().powi(2) * (ripple_count * phi).sin();
                let z = (z_base + z_rip).max(layer_h);

                segments.push(Segment {
                    kind: SegmentKind::Extrude,
                    tool_id: assign.tool_id,
                    end_mm: [center[0] + r_eff * phi.cos(), center[1] + r_eff * phi.sin(), z],
                    width_mm: Some(line_w),
                    height_mm: Some(layer_h),
                    speed_mm_s: speed,
                    dwell_s: None,
                    fan_part_pct: Some(fan_pct),
                    fan_aux_pct: Some(mat.cooling.aux_fan_pct),
                    nozzle_temp_c: Some(nozzle_temp),
                    retract: false,
                    role: SegmentRole::NonPlanarWall,
                    flags: Vec::new(),
                });
            }
        } else {
            let ring_count = turns.ceil().max(4.0) as usize;
            for ring_idx in 1..=ring_count {
                let s = ring_idx as f64 / ring_count as f64;
                let (r_outer, z_base) = sample_dome_rz(s, base_r, top_hole_r, height_mm, layer_h, dome_shape);
                for shell in 0..wall_layers {
                    let r_eff = (r_outer - shell as f64 * line_w).max(0.4);
                    if shell > 0 {
                        let z0 = (z_base).max(layer_h);
                        segments.push(Segment {
                            kind: SegmentKind::Travel,
                            tool_id: assign.tool_id,
                            end_mm: [center[0] + r_eff, center[1], z0],
                            width_mm: None,
                            height_mm: None,
                            speed_mm_s: 120.0,
                            dwell_s: None,
                            fan_part_pct: Some(fan_pct),
                            fan_aux_pct: Some(mat.cooling.aux_fan_pct),
                            nozzle_temp_c: Some(nozzle_temp),
                            retract: false,
                            role: SegmentRole::Travel,
                            flags: Vec::new(),
                        });
                    }
                    for i in 1..=segs_per_rev {
                        let phi = TAU * (i as f64 / segs_per_rev as f64);
                        let z_rip = ripple_amp * (s * PI).sin().powi(2) * (ripple_count * phi).sin();
                        let z = (z_base + z_rip).max(layer_h);
                        segments.push(Segment {
                            kind: SegmentKind::Extrude,
                            tool_id: assign.tool_id,
                            end_mm: [center[0] + r_eff * phi.cos(), center[1] + r_eff * phi.sin(), z],
                            width_mm: Some(line_w),
                            height_mm: Some(layer_h),
                            speed_mm_s: speed,
                            dwell_s: None,
                            fan_part_pct: Some(fan_pct),
                            fan_aux_pct: Some(mat.cooling.aux_fan_pct),
                            nozzle_temp_c: Some(nozzle_temp),
                            retract: false,
                            role: SegmentRole::NonPlanarWall,
                            flags: Vec::new(),
                        });
                    }
                }
            }
        }

        Ok(empty_ir_with_tools(build_tool_table(machine, spec), segments))
    }
}

fn sample_dome_rz(
    s: f64,
    base_r: f64,
    top_r: f64,
    height: f64,
    layer_h: f64,
    shape: &str,
) -> (f64, f64) {
    let s = s.clamp(0.0, 1.0);
    let span_r = base_r - top_r;
    let span_z = (height - layer_h).max(layer_h);
    match shape {
        "parabolic" => {
            let r = top_r + span_r * (1.0 - s).sqrt();
            let z = layer_h + span_z * s;
            (r, z)
        }
        "catenary" => {
            let r = top_r + span_r * (1.0 - s);
            let z = layer_h + span_z * (1.0 - (1.0 - s).powi(2)).sqrt();
            (r, z)
        }
        _ => {
            // spherical
            let theta = s * FRAC_PI_2;
            let r = top_r + span_r * theta.cos();
            let z = layer_h + span_z * theta.sin();
            (r, z)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        find_machine_preset, find_material_preset, run_pipeline, OutputTarget, SafetyOptions,
        ToolAssignment, SCHEMA_VERSION,
    };
    use serde_json::Value;
    use std::collections::BTreeMap;

    #[test]
    fn generates_spherical_and_lamp_shade_domes() {
        let machine = find_machine_preset("generic-klipper").unwrap();
        let mat = find_material_preset("pla").unwrap();
        for shape in ["spherical", "parabolic", "catenary"] {
            let mut params = BTreeMap::new();
            params.insert("dome_shape".to_string(), Value::String(shape.to_string()));
            params.insert("top_hole_radius_mm".to_string(), Value::from(15.0));
            params.insert("ripple_amplitude_mm".to_string(), Value::from(1.2));
            let spec = ProjectSpec {
                schema_version: SCHEMA_VERSION.to_string(),
                project_name: Some("dome".to_string()),
                generator_id: "nonplanar-dome".to_string(),
                machine_profile_id: machine.id.clone(),
                plate_type: None,
                tool_assignments: vec![ToolAssignment {
                    tool_id: 0,
                    material_profile_id: mat.id.clone(),
                    temp_offset_c: 0.0,
                    flow_multiplier: 1.0,
                }],
                params,
                geometry_inputs: None,
                output_target: OutputTarget::Gcode,
                safety: SafetyOptions::default(),
            };
            let ir = run_pipeline(&spec, &machine, std::slice::from_ref(&mat)).unwrap();
            let errs: Vec<_> = ir
                .diagnostics
                .findings
                .iter()
                .filter(|f| f.severity == crate::Severity::Error)
                .map(|f| format!("{}: {}", f.code, f.message))
                .collect();
            assert!(errs.is_empty(), "[{shape}] errors: {errs:?}");
            assert!(ir.segments.iter().any(|s| s.role == SegmentRole::NonPlanarWall));
            let max_z = ir.segments.iter().map(|s| s.end_mm[2]).fold(0.0_f64, f64::max);
            assert!(max_z > 40.0);
        }
    }
}
