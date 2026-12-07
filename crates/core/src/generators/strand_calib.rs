use crate::error::CoreError;
use crate::generators::nonplanar_vase::{
    empty_ir, enum_field, float_field, get_f64, get_str, get_u32, int_field, plate_center,
};
use crate::model::{
    MachineProfile, MaterialProfile, ProjectSpec, Segment, SegmentKind, SegmentRole, ToolpathIR,
};
use crate::traits::{GeneratorMetadata, ParameterSchema, PathGenerator};

pub struct StrandCalibGenerator;

impl PathGenerator for StrandCalibGenerator {
    fn id(&self) -> &'static str {
        "strand-calib"
    }

    fn metadata(&self) -> GeneratorMetadata {
        GeneratorMetadata {
            id: self.id().to_string(),
            name: "Strand & Bridging Calibration Tower".to_string(),
            description: "Printer-agnostic rectangular calibration tower divided into Z bands sweeping speed, temperature, or fan cooling to tune free strands.".to_string(),
            category: "Calibration".to_string(),
        }
    }

    fn parameter_schema(&self) -> ParameterSchema {
        ParameterSchema {
            fields: vec![
                float_field("width_mm", "Tower Width X", Some("mm"), "Dimensions", "Length of calibration span along X.", 15.0, 120.0, 1.0, 40.0),
                float_field("depth_mm", "Tower Depth Y", Some("mm"), "Dimensions", "Tower depth along Y.", 10.0, 80.0, 1.0, 20.0),
                float_field("band_height_mm", "Band Height", Some("mm"), "Bands", "Height of each calibration test band.", 3.0, 20.0, 0.5, 6.0),
                int_field("band_count", "Number of Bands", "Bands", "Total vertical calibration bands.", 2, 10, 5),
                float_field("layer_height_mm", "Layer Height", Some("mm"), "Extrusion", "Layer pitch in mm.", 0.08, 0.8, 0.02, 0.24),
                float_field("line_width_mm", "Line Width", Some("mm"), "Extrusion", "Single-wall line width.", 0.25, 2.0, 0.05, 0.5),
                enum_field("sweep_param", "Swept Parameter", "Bands", "Which process parameter changes per band.", &["speed", "temp", "fan"], "speed"),
                float_field("sweep_start", "Sweep Start", None, "Bands", "Start value for the swept parameter.", 0.0, 350.0, 1.0, 20.0),
                float_field("sweep_step", "Sweep Step per Band", None, "Bands", "Increment added per band.", -50.0, 100.0, 1.0, 15.0),
            ],
        }
    }

    fn generate(
        &self,
        spec: &ProjectSpec,
        machine: &MachineProfile,
        materials: &[MaterialProfile],
    ) -> Result<ToolpathIR, CoreError> {
        let assignment = spec
            .tool_assignments
            .first()
            .ok_or_else(|| CoreError::InvalidSpec("at least one tool assignment is required".into()))?;
        let extruder = machine
            .extruders
            .iter()
            .find(|e| e.tool_id == assignment.tool_id)
            .ok_or(CoreError::UnknownTool(assignment.tool_id))?;
        let material = materials
            .iter()
            .find(|m| m.id == assignment.material_profile_id)
            .ok_or_else(|| CoreError::MissingMaterial(assignment.material_profile_id.clone()))?;

        let width_mm = get_f64(&spec.params, "width_mm", 40.0, 10.0, 200.0)?;
        let depth_mm = get_f64(&spec.params, "depth_mm", 20.0, 6.0, 200.0)?;
        let band_height_mm = get_f64(&spec.params, "band_height_mm", 6.0, 2.0, 30.0)?;
        let band_count = get_u32(&spec.params, "band_count", 5, 1, 20)?;
        let layer_height_mm = get_f64(&spec.params, "layer_height_mm", (extruder.nozzle_diameter_mm * 0.6).clamp(0.12, 0.5), 0.05, 1.5)?;
        let line_width_mm = get_f64(&spec.params, "line_width_mm", (extruder.nozzle_diameter_mm * 1.25).clamp(0.3, 2.5), 0.15, 3.0)?;
        let sweep_param = get_str(&spec.params, "sweep_param", "speed");
        let sweep_start = get_f64(&spec.params, "sweep_start", 20.0, 0.0, 400.0)?;
        let sweep_step = get_f64(&spec.params, "sweep_step", 15.0, -100.0, 200.0)?;

        let center = plate_center(machine);
        let x0 = center[0] - width_mm * 0.5;
        let x1 = center[0] + width_mm * 0.5;
        let y0 = center[1] - depth_mm * 0.5;
        let y1 = center[1] + depth_mm * 0.5;

        let base_temp = material.nozzle_temp_c + assignment.temp_offset_c;
        let base_fan = material.cooling.max_fan_pct;
        let layers_per_band = (band_height_mm / layer_height_mm).round().max(2.0) as u32;

        let mut segments = Vec::new();
        segments.push(Segment {
            kind: SegmentKind::Travel,
            tool_id: assignment.tool_id,
            end_mm: [x0, y0, layer_height_mm],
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

        let corners = [[x1, y0], [x1, y1], [x0, y1], [x0, y0]];
        let mut layer_idx: u32 = 0;

        for band in 0..band_count {
            let sweep_val = sweep_start + (band as f64) * sweep_step;
            let (speed, temp, fan) = match sweep_param {
                "temp" => (40.0, sweep_val, base_fan),
                "fan" => (40.0, base_temp, sweep_val.clamp(0.0, 100.0)),
                _ => (sweep_val.max(5.0), base_temp, base_fan),
            };

            for _ in 0..layers_per_band {
                layer_idx += 1;
                let z = layer_idx as f64 * layer_height_mm;
                let active_fan = if layer_idx <= material.cooling.first_layers_fan_off {
                    0.0
                } else {
                    fan
                };

                if layer_idx > 1 {
                    segments.push(Segment {
                        kind: SegmentKind::LayerMark,
                        tool_id: assignment.tool_id,
                        end_mm: [x0, y0, z],
                        width_mm: None,
                        height_mm: None,
                        speed_mm_s: 0.0,
                        dwell_s: None,
                        fan_part_pct: None,
                        fan_aux_pct: None,
                        nozzle_temp_c: None,
                        retract: false,
                        role: SegmentRole::Calib,
                        flags: Vec::new(),
                    });
                }

                for corner in corners {
                    segments.push(Segment {
                        kind: SegmentKind::Extrude,
                        tool_id: assignment.tool_id,
                        end_mm: [corner[0], corner[1], z],
                        width_mm: Some(line_width_mm),
                        height_mm: Some(layer_height_mm),
                        speed_mm_s: speed,
                        dwell_s: None,
                        fan_part_pct: Some(active_fan),
                        fan_aux_pct: Some(material.cooling.aux_fan_pct),
                        nozzle_temp_c: Some(temp),
                        retract: false,
                        role: SegmentRole::Calib,
                        flags: Vec::new(),
                    });
                }
            }
        }

        Ok(empty_ir(
            extruder.tool_id,
            extruder.nozzle_diameter_mm,
            extruder.filament_diameter_mm,
            &material.id,
            segments,
        ))
    }
}
