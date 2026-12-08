use std::f64::consts::TAU;

use serde_json::Value;

use crate::error::CoreError;
use crate::model::{
    BoundsMm, BuildVolume, DiagnosticFinding, DiagnosticReport, DiagnosticSummary, GeometryInput,
    GeometryRole, IrUnits, MachineProfile, MaterialProfile, Origin, ProjectSpec, SCHEMA_VERSION,
    Segment, SegmentKind, SegmentMetric, SegmentRole, ToolEntry, ToolpathIR,
};
use crate::svg::parse_svg_path_d;
use crate::traits::{
    GeneratorMetadata, ParameterField, ParameterSchema, ParameterType, PathGenerator,
};

pub struct NonPlanarVaseGenerator;

impl PathGenerator for NonPlanarVaseGenerator {
    fn id(&self) -> &'static str {
        "nonplanar-vase"
    }

    fn metadata(&self) -> GeneratorMetadata {
        GeneratorMetadata {
            id: self.id().to_string(),
            name: "Non-Planar Spiral Vase".to_string(),
            description: "Continuous spiral vase with optional solid base, parametric profile shaping, external outline support, and smooth sinusoidal non-planar Z modulation.".to_string(),
            category: "Parametric Vessels".to_string(),
        }
    }

    fn parameter_schema(&self) -> ParameterSchema {
        ParameterSchema {
            fields: vec![
                float_field("height_mm", "Height", Some("mm"), "Dimensions", "Total object height.", 10.0, 400.0, 1.0, 90.0),
                float_field("base_radius_mm", "Base Radius", Some("mm"), "Dimensions", "Nominal radius at Z=0.", 10.0, 200.0, 0.5, 35.0),
                float_field("top_radius_mm", "Top Radius", Some("mm"), "Dimensions", "Nominal radius at top.", 10.0, 200.0, 0.5, 45.0),
                enum_field("profile_shape", "Profile Shape", "Dimensions", "Side profile interpolation curve.", &["cylinder", "taper", "bulge", "hourglass"], "bulge"),
                float_field("layer_height_mm", "Layer Height", Some("mm"), "Extrusion", "Nominal spiral pitch per revolution.", 0.08, 0.8, 0.02, 0.24),
                float_field("line_width_mm", "Line Width", Some("mm"), "Extrusion", "Extruded wall thickness.", 0.25, 2.0, 0.05, 0.6),
                float_field("speed_mm_s", "Print Speed", Some("mm/s"), "Motion", "Target tangential print speed.", 5.0, 300.0, 1.0, 45.0),
                int_field("bottom_layers", "Solid Bottom Layers", "Base", "Number of spiral-filled bottom layers (0 = open).", 0, 10, 2),
                float_field("wave_amplitude_mm", "Non-Planar Wave Amplitude", Some("mm"), "Non-Planar", "Peak sinusoidal Z modulation amplitude (0 = planar spiral).", 0.0, 12.0, 0.1, 2.0),
                int_field("wave_count", "Waves per Revolution", "Non-Planar", "Number of full Z wave cycles around circumference.", 1, 24, 6),
                float_field("twist_deg", "Total Twist", Some("deg"), "Non-Planar", "Helical phase twist from bottom to top.", -720.0, 720.0, 5.0, 90.0),
                int_field("segments_per_rev", "Segments per Revolution", "Quality", "Angular discretization resolution.", 24, 360, 96),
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
        let wall_assign = spec.tool_assignments.get(1).unwrap_or(base_assign);
        let base_ext = machine
            .extruders
            .iter()
            .find(|e| e.tool_id == base_assign.tool_id)
            .ok_or(CoreError::UnknownTool(base_assign.tool_id))?;
        let wall_ext = machine
            .extruders
            .iter()
            .find(|e| e.tool_id == wall_assign.tool_id)
            .ok_or(CoreError::UnknownTool(wall_assign.tool_id))?;
        let base_mat = materials
            .iter()
            .find(|m| m.id == base_assign.material_profile_id)
            .ok_or_else(|| CoreError::MissingMaterial(base_assign.material_profile_id.clone()))?;
        let wall_mat = materials
            .iter()
            .find(|m| m.id == wall_assign.material_profile_id)
            .ok_or_else(|| CoreError::MissingMaterial(wall_assign.material_profile_id.clone()))?;

        let height_mm = get_f64(&spec.params, "height_mm", 90.0, 2.0, 1000.0)?;
        let base_radius_mm = get_f64(&spec.params, "base_radius_mm", 35.0, 3.0, 400.0)?;
        let top_radius_mm = get_f64(&spec.params, "top_radius_mm", 45.0, 3.0, 400.0)?;
        let profile_shape = get_str(&spec.params, "profile_shape", "bulge");
        let layer_height_mm = get_f64(&spec.params, "layer_height_mm", (wall_ext.nozzle_diameter_mm * 0.6).clamp(0.12, 0.5), 0.05, 1.5)?;
        let line_width_mm = get_f64(&spec.params, "line_width_mm", (wall_ext.nozzle_diameter_mm * 1.25).clamp(0.3, 2.5), 0.15, 3.0)?;
        let speed_mm_s = get_f64(&spec.params, "speed_mm_s", 45.0, 2.0, 400.0)?;
        let bottom_layers = get_u32(&spec.params, "bottom_layers", 2, 0, 20)?;
        let wave_amp_mm = get_f64(&spec.params, "wave_amplitude_mm", 2.0, 0.0, 20.0)?;
        let wave_count = get_u32(&spec.params, "wave_count", 6, 1, 64)?;
        let twist_deg = get_f64(&spec.params, "twist_deg", 90.0, -3600.0, 3600.0)?;
        let segs_per_rev = get_u32(&spec.params, "segments_per_rev", 96, 16, 720)?;

        let center = plate_center(machine);
        let base_nozzle_temp = base_mat.nozzle_temp_c + base_assign.temp_offset_c;
        let wall_nozzle_temp = wall_mat.nozzle_temp_c + wall_assign.temp_offset_c;
        let outline_poly = extract_outline(spec)?;

        let mut segments = Vec::new();
        let base_fan_max = base_mat.cooling.max_fan_pct;
        let base_first_fan_off = base_mat.cooling.first_layers_fan_off;

        // 1. Optional solid spiral bottom layers (using tool_assignments[0])
        let base_z = layer_height_mm;
        let mut started = false;
        for layer_idx in 0..bottom_layers {
            let z = (layer_idx as f64 + 1.0) * layer_height_mm;
            let fan = if layer_idx < base_first_fan_off { 0.0 } else { base_fan_max };
            let r_outer = sample_radius(0.0, 0.0, base_radius_mm, top_radius_mm, profile_shape, outline_poly.as_deref())
                - line_width_mm * 0.5;
            let rings = (r_outer / line_width_mm).max(1.0);
            let total_steps = (rings * segs_per_rev as f64).ceil() as usize;

            if !started {
                let start_x = center[0];
                let start_y = center[1];
                segments.push(Segment {
                    kind: SegmentKind::Travel,
                    tool_id: base_assign.tool_id,
                    end_mm: [start_x, start_y, z],
                    width_mm: None,
                    height_mm: None,
                    speed_mm_s: 120.0,
                    dwell_s: None,
                    fan_part_pct: Some(0.0),
                    fan_aux_pct: Some(0.0),
                    nozzle_temp_c: Some(base_nozzle_temp),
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

            for step in 1..=total_steps {
                let frac = step as f64 / total_steps as f64;
                let theta = frac * rings * TAU;
                let local_r = sample_radius(0.0, theta, base_radius_mm, top_radius_mm, profile_shape, outline_poly.as_deref()) * frac;
                let x = center[0] + local_r * theta.cos();
                let y = center[1] + local_r * theta.sin();
                segments.push(Segment {
                    kind: SegmentKind::Extrude,
                    tool_id: base_assign.tool_id,
                    end_mm: [x, y, z],
                    width_mm: Some((base_ext.nozzle_diameter_mm * 1.2).max(0.35)),
                    height_mm: Some(layer_height_mm),
                    speed_mm_s: (speed_mm_s * 0.7).max(10.0),
                    dwell_s: None,
                    fan_part_pct: Some(fan),
                    fan_aux_pct: Some(base_mat.cooling.aux_fan_pct),
                    nozzle_temp_c: Some(base_nozzle_temp),
                    retract: false,
                    role: SegmentRole::Bottom,
                    flags: Vec::new(),
                });
            }
        }

        // 2. Continuous non-planar spiral wall (switches to tool_assignments[1] if present)
        let start_wall_z = (bottom_layers as f64) * layer_height_mm + base_z;
        let wall_height = (height_mm - start_wall_z).max(layer_height_mm * 2.0);
        let turns = (wall_height / layer_height_mm).max(2.0);
        let total_wall_steps = (turns * segs_per_rev as f64).ceil() as usize;
        let twist_rad = twist_deg.to_radians();

        if started && wall_assign.tool_id != base_assign.tool_id {
            let r0 = sample_radius(0.0, 0.0, base_radius_mm, top_radius_mm, profile_shape, outline_poly.as_deref());
            segments.push(Segment {
                kind: SegmentKind::ToolChange,
                tool_id: wall_assign.tool_id,
                end_mm: [center[0] + r0, center[1], start_wall_z],
                width_mm: None,
                height_mm: None,
                speed_mm_s: 0.0,
                dwell_s: None,
                fan_part_pct: None,
                fan_aux_pct: None,
                nozzle_temp_c: Some(wall_nozzle_temp),
                retract: true,
                role: SegmentRole::NonPlanarWall,
                flags: Vec::new(),
            });
        }

        if !started {
            let r0 = sample_radius(0.0, 0.0, base_radius_mm, top_radius_mm, profile_shape, outline_poly.as_deref());
            segments.push(Segment {
                kind: SegmentKind::Travel,
                tool_id: wall_assign.tool_id,
                end_mm: [center[0] + r0, center[1], start_wall_z],
                width_mm: None,
                height_mm: None,
                speed_mm_s: 120.0,
                dwell_s: None,
                fan_part_pct: Some(0.0),
                fan_aux_pct: Some(0.0),
                nozzle_temp_c: Some(wall_nozzle_temp),
                retract: false,
                role: SegmentRole::Travel,
                flags: Vec::new(),
            });
        }

        let wall_fan_max = wall_mat.cooling.max_fan_pct;
        let wall_first_fan_off = wall_mat.cooling.first_layers_fan_off;
        let mut last_rev_idx: u32 = 0;
        for step in 0..=total_wall_steps {
            let u = step as f64 / total_wall_steps as f64;
            let rev_float = u * turns;
            let rev_idx = rev_float.floor() as u32;
            let theta = rev_float * TAU;

            // Smooth ramp-in (first 15% of height) and ramp-out (top 10%) of wave amplitude
            // so the base adheres flat and the top rim finishes smoothly.
            let ramp_in = (u / 0.15).clamp(0.0, 1.0);
            let ramp_out = ((1.0 - u) / 0.10).clamp(0.0, 1.0);
            let smooth_envelope = smoothstep(ramp_in) * smoothstep(ramp_out);

            let phase = theta * (wave_count as f64) - u * twist_rad;
            let z_wave = wave_amp_mm * smooth_envelope * phase.sin();
            let z = (start_wall_z + u * wall_height + z_wave).max(layer_height_mm * 0.5);

            let r = sample_radius(u, theta - u * twist_rad, base_radius_mm, top_radius_mm, profile_shape, outline_poly.as_deref());
            let x = center[0] + r * theta.cos();
            let y = center[1] + r * theta.sin();

            if rev_idx > last_rev_idx {
                last_rev_idx = rev_idx;
                segments.push(Segment {
                    kind: SegmentKind::LayerMark,
                    tool_id: wall_assign.tool_id,
                    end_mm: [x, y, z],
                    width_mm: None,
                    height_mm: None,
                    speed_mm_s: 0.0,
                    dwell_s: None,
                    fan_part_pct: None,
                    fan_aux_pct: None,
                    nozzle_temp_c: None,
                    retract: false,
                    role: SegmentRole::NonPlanarWall,
                    flags: Vec::new(),
                });
            }

            let abs_layer = bottom_layers + rev_idx;
            let fan = if abs_layer < wall_first_fan_off { 0.0 } else { wall_fan_max };
            let role = if wave_amp_mm > 0.01 && smooth_envelope > 0.01 {
                SegmentRole::NonPlanarWall
            } else {
                SegmentRole::Wall
            };

            if step == 0 && started {
                segments.push(Segment {
                    kind: SegmentKind::Travel,
                    tool_id: wall_assign.tool_id,
                    end_mm: [x, y, z],
                    width_mm: None,
                    height_mm: None,
                    speed_mm_s: 100.0,
                    dwell_s: None,
                    fan_part_pct: Some(fan),
                    fan_aux_pct: Some(wall_mat.cooling.aux_fan_pct),
                    nozzle_temp_c: Some(wall_nozzle_temp),
                    retract: false,
                    role: SegmentRole::Travel,
                    flags: Vec::new(),
                });
            } else if step > 0 {
                segments.push(Segment {
                    kind: SegmentKind::Extrude,
                    tool_id: wall_assign.tool_id,
                    end_mm: [x, y, z],
                    width_mm: Some(line_width_mm),
                    height_mm: Some(layer_height_mm),
                    speed_mm_s,
                    dwell_s: None,
                    fan_part_pct: Some(fan),
                    fan_aux_pct: Some(wall_mat.cooling.aux_fan_pct),
                    nozzle_temp_c: Some(wall_nozzle_temp),
                    retract: false,
                    role,
                    flags: Vec::new(),
                });
            }
        }

        let tools = build_tool_table(machine, spec);
        Ok(empty_ir_with_tools(tools, segments))
    }
}

fn smoothstep(t: f64) -> f64 {
    let c = t.clamp(0.0, 1.0);
    c * c * (3.0 - 2.0 * c)
}

pub(crate) fn sample_radius(
    u: f64,
    theta: f64,
    base_r: f64,
    top_r: f64,
    shape: &str,
    outline_poly: Option<&[[f64; 3]]>,
) -> f64 {
    let scale = match shape {
        "cylinder" => 1.0,
        "taper" => 1.0 + ((top_r / base_r) - 1.0) * u,
        "hourglass" => {
            let linear = 1.0 + ((top_r / base_r) - 1.0) * u;
            linear * (1.0 - 0.22 * (std::f64::consts::PI * u).sin())
        }
        _ => {
            // bulge
            let linear = 1.0 + ((top_r / base_r) - 1.0) * u;
            linear * (1.0 + 0.18 * (std::f64::consts::PI * u).sin())
        }
    };

    if let Some(poly) = outline_poly {
        let r_base = sample_radial_polygon(theta, poly).max(2.0);
        return r_base * scale;
    }

    (base_r * scale).max(2.0)
}

pub(crate) fn extract_outline(spec: &ProjectSpec) -> Result<Option<Vec<[f64; 3]>>, CoreError> {
    let Some(inputs) = spec.geometry_inputs.as_ref() else {
        return Ok(None);
    };
    for item in inputs {
        match item {
            GeometryInput::Polyline3d { role, points_mm, .. }
                if *role == GeometryRole::Outline && points_mm.len() >= 3 =>
            {
                return Ok(Some(points_mm.clone()));
            }
            GeometryInput::SvgPath {
                role,
                svg_path_d,
                scale_mm_per_unit,
            } if *role == GeometryRole::Outline => {
                let pts = parse_svg_path_d(svg_path_d, *scale_mm_per_unit)?;
                return Ok(Some(pts));
            }
            _ => {}
        }
    }
    Ok(None)
}

pub(crate) fn build_tool_table(machine: &MachineProfile, spec: &ProjectSpec) -> Vec<ToolEntry> {
    spec.tool_assignments
        .iter()
        .filter_map(|assign| {
            let ext = machine.extruders.iter().find(|e| e.tool_id == assign.tool_id)?;
            Some(ToolEntry {
                tool_id: assign.tool_id,
                nozzle_diameter_mm: ext.nozzle_diameter_mm,
                filament_diameter_mm: ext.filament_diameter_mm,
                material_id: assign.material_profile_id.clone(),
            })
        })
        .collect()
}

fn sample_radial_polygon(theta: f64, poly: &[[f64; 3]]) -> f64 {
    let mut cx = 0.0;
    let mut cy = 0.0;
    for p in poly {
        cx += p[0];
        cy += p[1];
    }
    cx /= poly.len() as f64;
    cy /= poly.len() as f64;

    let dx = theta.cos();
    let dy = theta.sin();
    let mut best_t = 0.0_f64;

    for i in 0..poly.len() {
        let a = [poly[i][0] - cx, poly[i][1] - cy];
        let b = [
            poly[(i + 1) % poly.len()][0] - cx,
            poly[(i + 1) % poly.len()][1] - cy,
        ];
        let ex = b[0] - a[0];
        let ey = b[1] - a[1];
        let denom = dx * ey - dy * ex;
        if denom.abs() < 1e-9 {
            continue;
        }
        let t = (a[0] * ey - a[1] * ex) / denom;
        let u = (a[0] * dy - a[1] * dx) / denom;
        if t > 0.0 && (-1e-6..=1.0 + 1e-6).contains(&u) && t > best_t {
            best_t = t;
        }
    }
    if best_t > 0.0 { best_t } else { 20.0 }
}

pub(crate) fn plate_center(machine: &MachineProfile) -> [f64; 2] {
    match (&machine.origin, &machine.build_volume) {
        (Origin::Center, _) => [0.0, 0.0],
        (Origin::FrontLeft, BuildVolume::Box { x_mm, y_mm, .. }) => [x_mm * 0.5, y_mm * 0.5],
        (Origin::FrontLeft, BuildVolume::Cylinder { diameter_mm, .. }) => [diameter_mm * 0.5, diameter_mm * 0.5],
    }
}

pub(crate) fn empty_ir(
    tool_id: u8,
    nozzle_diameter_mm: f64,
    filament_diameter_mm: f64,
    material_id: &str,
    segments: Vec<Segment>,
) -> ToolpathIR {
    empty_ir_with_tools(
        vec![ToolEntry {
            tool_id,
            nozzle_diameter_mm,
            filament_diameter_mm,
            material_id: material_id.to_string(),
        }],
        segments,
    )
}

pub(crate) fn empty_ir_with_tools(tools: Vec<ToolEntry>, segments: Vec<Segment>) -> ToolpathIR {
    let segment_metrics = vec![
        SegmentMetric {
            volumetric_flow_mm3_s: 0.0,
            speed_mm_s: 0.0,
            layer_time_s: None,
            overhang_deg: 0.0,
            unsupported_span_mm: 0.0,
            collision_margin_mm: f64::INFINITY,
        };
        segments.len()
    ];

    ToolpathIR {
        schema_version: SCHEMA_VERSION.to_string(),
        units: IrUnits::default(),
        tools,
        segments,
        diagnostics: DiagnosticReport {
            ok: true,
            summary: DiagnosticSummary {
                segment_count: 0,
                estimated_time_s: 0.0,
                total_extruded_mm3: 0.0,
                total_filament_g: 0.0,
                max_volumetric_flow_mm3_s: 0.0,
                min_layer_time_s: 0.0,
                bounds_mm: BoundsMm {
                    min: [0.0, 0.0, 0.0],
                    max: [0.0, 0.0, 0.0],
                },
            },
            findings: Vec::<DiagnosticFinding>::new(),
            segment_metrics,
        },
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn float_field(
    key: &str,
    label: &str,
    unit: Option<&str>,
    group: &str,
    description: &str,
    min: f64,
    max: f64,
    step: f64,
    default: f64,
) -> ParameterField {
    ParameterField {
        key: key.to_string(),
        label: label.to_string(),
        unit: unit.map(str::to_string),
        group: group.to_string(),
        description: description.to_string(),
        param_type: ParameterType::Float { min, max, step, default },
    }
}

pub(crate) fn int_field(
    key: &str,
    label: &str,
    group: &str,
    description: &str,
    min: i64,
    max: i64,
    default: i64,
) -> ParameterField {
    ParameterField {
        key: key.to_string(),
        label: label.to_string(),
        unit: None,
        group: group.to_string(),
        description: description.to_string(),
        param_type: ParameterType::Integer { min, max, default },
    }
}

pub(crate) fn enum_field(
    key: &str,
    label: &str,
    group: &str,
    description: &str,
    options: &[&str],
    default: &str,
) -> ParameterField {
    ParameterField {
        key: key.to_string(),
        label: label.to_string(),
        unit: None,
        group: group.to_string(),
        description: description.to_string(),
        param_type: ParameterType::Enum {
            options: options.iter().map(|s| s.to_string()).collect(),
            default: default.to_string(),
        },
    }
}

pub(crate) fn get_f64(
    map: &std::collections::BTreeMap<String, Value>,
    key: &str,
    default: f64,
    min: f64,
    max: f64,
) -> Result<f64, CoreError> {
    let val = match map.get(key) {
        Some(v) => v.as_f64().ok_or_else(|| CoreError::InvalidParameter {
            field: key.to_string(),
            reason: "expected finite number".to_string(),
        })?,
        None => default,
    };
    if !val.is_finite() || val < min || val > max {
        return Err(CoreError::InvalidParameter {
            field: key.to_string(),
            reason: format!("value {val} out of allowed range [{min}, {max}]"),
        });
    }
    Ok(val)
}

pub(crate) fn get_u32(
    map: &std::collections::BTreeMap<String, Value>,
    key: &str,
    default: u32,
    min: u32,
    max: u32,
) -> Result<u32, CoreError> {
    let val = match map.get(key) {
        Some(v) => v
            .as_u64()
            .and_then(|u| u32::try_from(u).ok())
            .ok_or_else(|| CoreError::InvalidParameter {
                field: key.to_string(),
                reason: "expected non-negative integer".to_string(),
            })?,
        None => default,
    };
    if val < min || val > max {
        return Err(CoreError::InvalidParameter {
            field: key.to_string(),
            reason: format!("value {val} out of allowed range [{min}, {max}]"),
        });
    }
    Ok(val)
}

pub(crate) fn get_str<'a>(
    map: &'a std::collections::BTreeMap<String, Value>,
    key: &str,
    default: &'a str,
) -> &'a str {
    map.get(key).and_then(|v| v.as_str()).unwrap_or(default)
}
