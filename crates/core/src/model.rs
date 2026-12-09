use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const SCHEMA_VERSION: &str = "1.0.0";

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Kinematics {
    Cartesian,
    Corexy,
    Delta,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Origin {
    FrontLeft,
    Center,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "shape", rename_all = "snake_case")]
pub enum BuildVolume {
    Box {
        x_mm: f64,
        y_mm: f64,
        z_mm: f64,
        #[serde(default)]
        safe_margin_xy_mm: f64,
    },
    Cylinder {
        diameter_mm: f64,
        z_mm: f64,
        #[serde(default)]
        safe_margin_xy_mm: f64,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Vec3Offset {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RetractSpec {
    pub length_mm: f64,
    pub speed_mm_s: f64,
    #[serde(default)]
    pub z_hop_mm: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PolygonSlice {
    pub z_above_tip_mm: f64,
    pub polygon_xy_mm: Vec<[f64; 2]>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum HeadEnvelope {
    ConeCylinder {
        nozzle_tip_radius_mm: f64,
        cone_half_angle_deg: f64,
        carriage_radius_mm: f64,
        carriage_clearance_z_mm: f64,
    },
    LayeredPolygon {
        slices: Vec<PolygonSlice>,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ExtruderSpec {
    pub tool_id: u8,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    pub nozzle_diameter_mm: f64,
    pub filament_diameter_mm: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub offset_mm: Option<Vec3Offset>,
    pub max_temp_c: f64,
    pub max_volumetric_flow_mm3_s: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retract_default: Option<RetractSpec>,
    pub head_envelope: HeadEnvelope,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct BedSpec {
    pub heated: bool,
    pub max_temp_c: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plate_types: Option<Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ChamberSpec {
    pub heated: bool,
    pub max_temp_c: f64,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum FanScale {
    Pwm255,
    Percent100,
    UnitFloat,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct FanChannel {
    pub index: u8,
    pub scale: FanScale,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct FanConfig {
    pub part: FanChannel,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub aux: Option<FanChannel>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exhaust: Option<FanChannel>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct MotionLimits {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_speed_xy_mm_s: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_speed_z_mm_s: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_accel_xy_mm_s2: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_accel_z_mm_s2: Option<f64>,
    #[serde(default)]
    pub supports_arc_g2_g3: bool,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum FirmwareDialect {
    Marlin,
    Klipper,
    Rrf,
    Gcode3mf,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct LifecycleTemplates {
    pub start_gcode: String,
    pub end_gcode: String,
    #[serde(default)]
    pub layer_change_gcode: String,
    #[serde(default)]
    pub tool_change_gcode: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub container_metadata: Option<BTreeMap<String, Value>>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum SourceKind {
    BuiltinMinimal,
    UserImported,
    UserCustom,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum SourceFormat {
    Gcode,
    Gcode3mf,
    Manual,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Provenance {
    pub source_kind: SourceKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_format: Option<SourceFormat>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub imported_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MachineProfile {
    pub schema_version: String,
    pub id: String,
    pub name: String,
    pub kinematics: Kinematics,
    pub origin: Origin,
    pub build_volume: BuildVolume,
    pub extruders: Vec<ExtruderSpec>,
    pub bed: BedSpec,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chamber: Option<ChamberSpec>,
    pub fans: FanConfig,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub motion_limits: Option<MotionLimits>,
    pub dialect: FirmwareDialect,
    pub templates: LifecycleTemplates,
    pub provenance: Provenance,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "UPPERCASE")]
pub enum MaterialFamily {
    Pla,
    Petg,
    Tpu,
    Abs,
    Asa,
    Pa,
    Pc,
    Custom,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CoolingProfile {
    pub min_fan_pct: f64,
    pub max_fan_pct: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bridge_fan_pct: Option<f64>,
    #[serde(default)]
    pub aux_fan_pct: f64,
    pub first_layers_fan_off: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct FreeStrandProfile {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub solidification_time_s: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_unsupported_span_nozzle_mult: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub strand_fan_pct: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RetractOverride {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub length_mm: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub speed_mm_s: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MaterialProfile {
    pub schema_version: String,
    pub id: String,
    pub name: String,
    pub family: MaterialFamily,
    pub density_g_cm3: f64,
    pub nozzle_temp_c: f64,
    pub nozzle_temp_range_c: [f64; 2],
    pub bed_temp_c: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bed_temps_by_plate: Option<BTreeMap<String, f64>>,
    #[serde(default)]
    pub chamber_temp_c: f64,
    pub max_volumetric_flow_mm3_s: f64,
    pub min_layer_time_s: f64,
    #[serde(default = "default_slowdown_min_speed")]
    pub slowdown_min_speed_mm_s: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retract_override: Option<RetractOverride>,
    pub cooling: CoolingProfile,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub free_strand: Option<FreeStrandProfile>,
}

fn default_slowdown_min_speed() -> f64 {
    5.0
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum GeometryRole {
    Outline,
    SideProfile,
    GuideCurve,
    Keepout,
    /// A closed solid body whose surface the toolpath follows (mesh input).
    Body,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum GeometryInput {
    Polyline3d {
        role: GeometryRole,
        closed: bool,
        points_mm: Vec<[f64; 3]>,
    },
    SvgPath {
        role: GeometryRole,
        svg_path_d: String,
        #[serde(default = "default_scale_one")]
        scale_mm_per_unit: f64,
    },
    /// Closed triangle mesh (e.g. SolidCraft `model.mesh`), triangles wound CCW from outside.
    /// Hosts resolve it at run time; saved specs keep only `body` and leave the arrays empty.
    Mesh {
        role: GeometryRole,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        body: Option<String>,
        #[serde(default)]
        positions_mm: Vec<[f64; 3]>,
        #[serde(default)]
        triangles: Vec<[u32; 3]>,
    },
}

fn default_scale_one() -> f64 {
    1.0
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ToolAssignment {
    pub tool_id: u8,
    pub material_profile_id: String,
    #[serde(default)]
    pub temp_offset_c: f64,
    #[serde(default = "default_scale_one")]
    pub flow_multiplier: f64,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum OutputTarget {
    Gcode,
    Gcode3mf,
    Stl,
    Glb,
    Ir,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SafetyOptions {
    #[serde(default = "default_true")]
    pub collision_check: bool,
    #[serde(default = "default_true")]
    pub auto_layer_time_slowdown: bool,
    #[serde(default = "default_true")]
    pub auto_flow_throttle: bool,
    #[serde(default = "default_max_segments")]
    pub max_segments_limit: usize,
}

fn default_true() -> bool {
    true
}

fn default_max_segments() -> usize {
    250_000
}

impl Default for SafetyOptions {
    fn default() -> Self {
        Self {
            collision_check: true,
            auto_layer_time_slowdown: true,
            auto_flow_throttle: true,
            max_segments_limit: 250_000,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ProjectSpec {
    pub schema_version: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project_name: Option<String>,
    pub generator_id: String,
    pub params: BTreeMap<String, Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub geometry_inputs: Option<Vec<GeometryInput>>,
    pub machine_profile_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plate_type: Option<String>,
    pub tool_assignments: Vec<ToolAssignment>,
    pub output_target: OutputTarget,
    #[serde(default)]
    pub safety: SafetyOptions,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct IrUnits {
    pub length: String,
    pub speed: String,
    pub flow: String,
    pub temperature: String,
}

impl Default for IrUnits {
    fn default() -> Self {
        Self {
            length: "mm".to_string(),
            speed: "mm/s".to_string(),
            flow: "mm3/s".to_string(),
            temperature: "C".to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ToolEntry {
    pub tool_id: u8,
    pub nozzle_diameter_mm: f64,
    pub filament_diameter_mm: f64,
    pub material_id: String,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SegmentKind {
    Extrude,
    Travel,
    DwellExtrude,
    ToolChange,
    LayerMark,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SegmentRole {
    Bottom,
    Wall,
    NonPlanarWall,
    Infill,
    NonPlanarTop,
    FreeStrand,
    Bridge,
    Support,
    Skirt,
    Travel,
    Calib,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SegmentFlag {
    ThrottledFlow,
    ThrottledLayerTime,
    FreeAir,
    CollisionAvoidance,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Segment {
    pub kind: SegmentKind,
    pub tool_id: u8,
    pub end_mm: [f64; 3],
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width_mm: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height_mm: Option<f64>,
    pub speed_mm_s: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dwell_s: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fan_part_pct: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fan_aux_pct: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nozzle_temp_c: Option<f64>,
    #[serde(default)]
    pub retract: bool,
    pub role: SegmentRole,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub flags: Vec<SegmentFlag>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct BoundsMm {
    pub min: [f64; 3],
    pub max: [f64; 3],
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DiagnosticSummary {
    pub segment_count: usize,
    pub estimated_time_s: f64,
    pub total_extruded_mm3: f64,
    pub total_filament_g: f64,
    pub max_volumetric_flow_mm3_s: f64,
    pub min_layer_time_s: f64,
    pub bounds_mm: BoundsMm,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Info,
    Warning,
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DiagnosticFinding {
    pub severity: Severity,
    pub code: String,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub segment_index: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SegmentMetric {
    pub volumetric_flow_mm3_s: f64,
    pub speed_mm_s: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub layer_time_s: Option<f64>,
    pub overhang_deg: f64,
    pub unsupported_span_mm: f64,
    pub collision_margin_mm: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DiagnosticReport {
    pub ok: bool,
    pub summary: DiagnosticSummary,
    pub findings: Vec<DiagnosticFinding>,
    pub segment_metrics: Vec<SegmentMetric>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ToolpathIR {
    pub schema_version: String,
    pub units: IrUnits,
    pub tools: Vec<ToolEntry>,
    pub segments: Vec<Segment>,
    pub diagnostics: DiagnosticReport,
}

fn default_extruder(nozzle_diameter_mm: f64) -> ExtruderSpec {
    ExtruderSpec {
        tool_id: 0,
        label: Some("Primary Extruder".to_string()),
        nozzle_diameter_mm,
        filament_diameter_mm: 1.75,
        offset_mm: Some(Vec3Offset {
            x: 0.0,
            y: 0.0,
            z: 0.0,
        }),
        max_temp_c: 300.0,
        max_volumetric_flow_mm3_s: 15.0,
        retract_default: Some(RetractSpec {
            length_mm: 0.8,
            speed_mm_s: 35.0,
            z_hop_mm: 0.4,
        }),
        head_envelope: HeadEnvelope::ConeCylinder {
            nozzle_tip_radius_mm: 1.5,
            cone_half_angle_deg: 45.0,
            carriage_radius_mm: 18.0,
            carriage_clearance_z_mm: 12.0,
        },
    }
}

/// Returns clean-room, printer-agnostic built-in machine presets.
pub fn builtin_machine_presets() -> Vec<MachineProfile> {
    vec![
        MachineProfile {
            schema_version: SCHEMA_VERSION.to_string(),
            id: "generic-klipper".to_string(),
            name: "Generic Klipper Machine (250x250x250)".to_string(),
            kinematics: Kinematics::Corexy,
            origin: Origin::FrontLeft,
            build_volume: BuildVolume::Box {
                x_mm: 250.0,
                y_mm: 250.0,
                z_mm: 250.0,
                safe_margin_xy_mm: 2.0,
            },
            extruders: vec![default_extruder(0.4)],
            bed: BedSpec {
                heated: true,
                max_temp_c: 120.0,
                plate_types: Some(vec!["textured".to_string(), "smooth".to_string()]),
            },
            chamber: None,
            fans: FanConfig {
                part: FanChannel {
                    index: 0,
                    scale: FanScale::Pwm255,
                },
                aux: None,
                exhaust: None,
            },
            motion_limits: Some(MotionLimits {
                max_speed_xy_mm_s: Some(300.0),
                max_speed_z_mm_s: Some(20.0),
                max_accel_xy_mm_s2: Some(10000.0),
                max_accel_z_mm_s2: Some(500.0),
                supports_arc_g2_g3: true,
            }),
            dialect: FirmwareDialect::Klipper,
            templates: LifecycleTemplates {
                start_gcode: concat!(
                    "; ArcWeave generic Klipper start\n",
                    "PRINT_START EXTRUDER_TEMP={{nozzle_temp}} BED_TEMP={{bed_temp}} CHAMBER_TEMP={{chamber_temp}}\n",
                    "G90\n",
                    "M83\n"
                ).to_string(),
                end_gcode: concat!(
                    "; ArcWeave generic Klipper end\n",
                    "G91\n",
                    "G1 E-1.0 F1800\n",
                    "G90\n",
                    "G1 Z{{park_z}} F600\n",
                    "PRINT_END\n"
                ).to_string(),
                layer_change_gcode: "; LAYER {{layer_index}}".to_string(),
                tool_change_gcode: "T{{tool_id}}".to_string(),
                container_metadata: None,
            },
            provenance: Provenance {
                source_kind: SourceKind::BuiltinMinimal,
                source_format: Some(SourceFormat::Manual),
                imported_at: None,
                notes: Some("Minimal clean-room Klipper preset expecting PRINT_START/PRINT_END macros.".to_string()),
            },
        },
        MachineProfile {
            schema_version: SCHEMA_VERSION.to_string(),
            id: "generic-marlin".to_string(),
            name: "Generic Marlin Machine (220x220x250)".to_string(),
            kinematics: Kinematics::Cartesian,
            origin: Origin::FrontLeft,
            build_volume: BuildVolume::Box {
                x_mm: 220.0,
                y_mm: 220.0,
                z_mm: 250.0,
                safe_margin_xy_mm: 2.0,
            },
            extruders: vec![default_extruder(0.4)],
            bed: BedSpec {
                heated: true,
                max_temp_c: 110.0,
                plate_types: Some(vec!["textured".to_string(), "smooth".to_string()]),
            },
            chamber: None,
            fans: FanConfig {
                part: FanChannel {
                    index: 0,
                    scale: FanScale::Pwm255,
                },
                aux: None,
                exhaust: None,
            },
            motion_limits: Some(MotionLimits {
                max_speed_xy_mm_s: Some(180.0),
                max_speed_z_mm_s: Some(12.0),
                max_accel_xy_mm_s2: Some(3000.0),
                max_accel_z_mm_s2: Some(200.0),
                supports_arc_g2_g3: false,
            }),
            dialect: FirmwareDialect::Marlin,
            templates: LifecycleTemplates {
                start_gcode: concat!(
                    "; ArcWeave generic Marlin start\n",
                    "M140 S{{bed_temp}}\n",
                    "M104 S{{nozzle_temp}}\n",
                    "G28\n",
                    "M190 S{{bed_temp}}\n",
                    "M109 S{{nozzle_temp}}\n",
                    "G90\n",
                    "M83\n"
                ).to_string(),
                end_gcode: concat!(
                    "; ArcWeave generic Marlin end\n",
                    "G91\n",
                    "G1 E-1.0 F1800\n",
                    "G90\n",
                    "G1 Z{{park_z}} F600\n",
                    "M104 S0\n",
                    "M140 S0\n",
                    "M106 S0\n",
                    "M84\n"
                ).to_string(),
                layer_change_gcode: "; LAYER {{layer_index}}".to_string(),
                tool_change_gcode: "T{{tool_id}}".to_string(),
                container_metadata: None,
            },
            provenance: Provenance {
                source_kind: SourceKind::BuiltinMinimal,
                source_format: Some(SourceFormat::Manual),
                imported_at: None,
                notes: Some("Minimal clean-room Marlin preset.".to_string()),
            },
        },
        MachineProfile {
            schema_version: SCHEMA_VERSION.to_string(),
            id: "generic-rrf".to_string(),
            name: "Generic RepRapFirmware Machine (250x250x250)".to_string(),
            kinematics: Kinematics::Corexy,
            origin: Origin::FrontLeft,
            build_volume: BuildVolume::Box {
                x_mm: 250.0,
                y_mm: 250.0,
                z_mm: 250.0,
                safe_margin_xy_mm: 2.0,
            },
            extruders: vec![default_extruder(0.4)],
            bed: BedSpec {
                heated: true,
                max_temp_c: 120.0,
                plate_types: None,
            },
            chamber: None,
            fans: FanConfig {
                part: FanChannel {
                    index: 0,
                    scale: FanScale::UnitFloat,
                },
                aux: None,
                exhaust: None,
            },
            motion_limits: None,
            dialect: FirmwareDialect::Rrf,
            templates: LifecycleTemplates {
                start_gcode: concat!(
                    "; ArcWeave generic RepRapFirmware start\n",
                    "M140 S{{bed_temp}}\n",
                    "G28\n",
                    "M190 S{{bed_temp}}\n",
                    "M568 P{{tool_id}} S{{nozzle_temp}} A2\n",
                    "M116 P{{tool_id}}\n",
                    "G90\n",
                    "M83\n"
                ).to_string(),
                end_gcode: concat!(
                    "; ArcWeave generic RepRapFirmware end\n",
                    "G91\n",
                    "G1 E-1.0 F1800\n",
                    "G90\n",
                    "G1 Z{{park_z}} F600\n",
                    "M568 P{{tool_id}} A0\n",
                    "M140 S0\n",
                    "M106 S0\n",
                    "M84\n"
                ).to_string(),
                layer_change_gcode: "; LAYER {{layer_index}}".to_string(),
                tool_change_gcode: "T{{tool_id}}".to_string(),
                container_metadata: None,
            },
            provenance: Provenance {
                source_kind: SourceKind::BuiltinMinimal,
                source_format: Some(SourceFormat::Manual),
                imported_at: None,
                notes: Some("Minimal clean-room RepRapFirmware preset.".to_string()),
            },
        },
        MachineProfile {
            schema_version: SCHEMA_VERSION.to_string(),
            id: "generic-dual-corexy".to_string(),
            name: "Generic Dual-Extruder CoreXY (300x300x300)".to_string(),
            kinematics: Kinematics::Corexy,
            origin: Origin::FrontLeft,
            build_volume: BuildVolume::Box {
                x_mm: 300.0,
                y_mm: 300.0,
                z_mm: 300.0,
                safe_margin_xy_mm: 3.0,
            },
            extruders: vec![
                ExtruderSpec {
                    tool_id: 0,
                    label: Some("Left Extruder (0.4 mm)".to_string()),
                    nozzle_diameter_mm: 0.4,
                    filament_diameter_mm: 1.75,
                    offset_mm: Some(Vec3Offset {
                        x: 0.0,
                        y: 0.0,
                        z: 0.0,
                    }),
                    max_temp_c: 310.0,
                    max_volumetric_flow_mm3_s: 14.0,
                    retract_default: Some(RetractSpec {
                        length_mm: 0.8,
                        speed_mm_s: 35.0,
                        z_hop_mm: 0.5,
                    }),
                    head_envelope: HeadEnvelope::LayeredPolygon {
                        slices: vec![
                            PolygonSlice {
                                z_above_tip_mm: 1.0,
                                polygon_xy_mm: vec![
                                    [-2.0, -2.0],
                                    [2.0, -2.0],
                                    [2.0, 2.0],
                                    [-2.0, 2.0],
                                ],
                            },
                            PolygonSlice {
                                z_above_tip_mm: 8.0,
                                polygon_xy_mm: vec![
                                    [-12.0, -14.0],
                                    [36.0, -14.0],
                                    [36.0, 14.0],
                                    [-12.0, 14.0],
                                ],
                            },
                        ],
                    },
                },
                ExtruderSpec {
                    tool_id: 1,
                    label: Some("Right Extruder (0.8 mm)".to_string()),
                    nozzle_diameter_mm: 0.8,
                    filament_diameter_mm: 1.75,
                    offset_mm: Some(Vec3Offset {
                        x: 24.0,
                        y: 0.0,
                        z: 0.0,
                    }),
                    max_temp_c: 310.0,
                    max_volumetric_flow_mm3_s: 20.0,
                    retract_default: Some(RetractSpec {
                        length_mm: 1.2,
                        speed_mm_s: 35.0,
                        z_hop_mm: 0.5,
                    }),
                    head_envelope: HeadEnvelope::LayeredPolygon {
                        slices: vec![
                            PolygonSlice {
                                z_above_tip_mm: 1.0,
                                polygon_xy_mm: vec![
                                    [-2.5, -2.5],
                                    [2.5, -2.5],
                                    [2.5, 2.5],
                                    [-2.5, 2.5],
                                ],
                            },
                            PolygonSlice {
                                z_above_tip_mm: 8.0,
                                polygon_xy_mm: vec![
                                    [-36.0, -14.0],
                                    [12.0, -14.0],
                                    [12.0, 14.0],
                                    [-36.0, 14.0],
                                ],
                            },
                        ],
                    },
                },
            ],
            bed: BedSpec {
                heated: true,
                max_temp_c: 120.0,
                plate_types: Some(vec!["textured".to_string(), "smooth".to_string()]),
            },
            chamber: Some(ChamberSpec {
                heated: true,
                max_temp_c: 65.0,
            }),
            fans: FanConfig {
                part: FanChannel {
                    index: 0,
                    scale: FanScale::Pwm255,
                },
                aux: Some(FanChannel {
                    index: 2,
                    scale: FanScale::Pwm255,
                }),
                exhaust: None,
            },
            motion_limits: Some(MotionLimits {
                max_speed_xy_mm_s: Some(350.0),
                max_speed_z_mm_s: Some(20.0),
                max_accel_xy_mm_s2: Some(12000.0),
                max_accel_z_mm_s2: Some(500.0),
                supports_arc_g2_g3: true,
            }),
            dialect: FirmwareDialect::Klipper,
            templates: LifecycleTemplates {
                start_gcode: concat!(
                    "; ArcWeave generic dual-extruder CoreXY start\n",
                    "PRINT_START EXTRUDER_TEMP={{nozzle_temp}} BED_TEMP={{bed_temp}} CHAMBER_TEMP={{chamber_temp}}\n",
                    "G90\n",
                    "M83\n"
                ).to_string(),
                end_gcode: concat!(
                    "; ArcWeave generic dual-extruder CoreXY end\n",
                    "G91\n",
                    "G1 E-1.0 F1800\n",
                    "G90\n",
                    "G1 Z{{park_z}} F600\n",
                    "PRINT_END\n"
                ).to_string(),
                layer_change_gcode: "; LAYER {{layer_index}}".to_string(),
                tool_change_gcode: "T{{tool_id}}".to_string(),
                container_metadata: None,
            },
            provenance: Provenance {
                source_kind: SourceKind::BuiltinMinimal,
                source_format: Some(SourceFormat::Manual),
                imported_at: None,
                notes: Some("Minimal clean-room dual-extruder CoreXY preset with asymmetric head envelopes.".to_string()),
            },
        },
    ]
}

/// Returns generic built-in material presets.
pub fn builtin_material_presets() -> Vec<MaterialProfile> {
    vec![
        MaterialProfile {
            schema_version: SCHEMA_VERSION.to_string(),
            id: "pla".to_string(),
            name: "Generic PLA".to_string(),
            family: MaterialFamily::Pla,
            density_g_cm3: 1.24,
            nozzle_temp_c: 215.0,
            nozzle_temp_range_c: [190.0, 235.0],
            bed_temp_c: 60.0,
            bed_temps_by_plate: None,
            chamber_temp_c: 0.0,
            max_volumetric_flow_mm3_s: 12.0,
            min_layer_time_s: 6.0,
            slowdown_min_speed_mm_s: 8.0,
            retract_override: None,
            cooling: CoolingProfile {
                min_fan_pct: 60.0,
                max_fan_pct: 100.0,
                bridge_fan_pct: Some(100.0),
                aux_fan_pct: 50.0,
                first_layers_fan_off: 1,
            },
            free_strand: Some(FreeStrandProfile {
                solidification_time_s: Some(2.0),
                max_unsupported_span_nozzle_mult: Some(1.3),
                strand_fan_pct: Some(100.0),
            }),
        },
        MaterialProfile {
            schema_version: SCHEMA_VERSION.to_string(),
            id: "petg".to_string(),
            name: "Generic PETG".to_string(),
            family: MaterialFamily::Petg,
            density_g_cm3: 1.27,
            nozzle_temp_c: 250.0,
            nozzle_temp_range_c: [225.0, 270.0],
            bed_temp_c: 75.0,
            bed_temps_by_plate: None,
            chamber_temp_c: 0.0,
            max_volumetric_flow_mm3_s: 9.0,
            min_layer_time_s: 8.0,
            slowdown_min_speed_mm_s: 8.0,
            retract_override: None,
            cooling: CoolingProfile {
                min_fan_pct: 30.0,
                max_fan_pct: 80.0,
                bridge_fan_pct: Some(90.0),
                aux_fan_pct: 0.0,
                first_layers_fan_off: 3,
            },
            free_strand: Some(FreeStrandProfile {
                solidification_time_s: Some(1.6),
                max_unsupported_span_nozzle_mult: Some(1.3),
                strand_fan_pct: Some(90.0),
            }),
        },
        MaterialProfile {
            schema_version: SCHEMA_VERSION.to_string(),
            id: "tpu".to_string(),
            name: "Generic TPU 95A".to_string(),
            family: MaterialFamily::Tpu,
            density_g_cm3: 1.21,
            nozzle_temp_c: 235.0,
            nozzle_temp_range_c: [205.0, 250.0],
            bed_temp_c: 40.0,
            bed_temps_by_plate: None,
            chamber_temp_c: 0.0,
            max_volumetric_flow_mm3_s: 3.5,
            min_layer_time_s: 8.0,
            slowdown_min_speed_mm_s: 5.0,
            retract_override: Some(RetractOverride {
                length_mm: Some(0.4),
                speed_mm_s: Some(20.0),
            }),
            cooling: CoolingProfile {
                min_fan_pct: 70.0,
                max_fan_pct: 100.0,
                bridge_fan_pct: Some(100.0),
                aux_fan_pct: 30.0,
                first_layers_fan_off: 1,
            },
            free_strand: None,
        },
        MaterialProfile {
            schema_version: SCHEMA_VERSION.to_string(),
            id: "abs".to_string(),
            name: "Generic ABS".to_string(),
            family: MaterialFamily::Abs,
            density_g_cm3: 1.04,
            nozzle_temp_c: 265.0,
            nozzle_temp_range_c: [240.0, 285.0],
            bed_temp_c: 100.0,
            bed_temps_by_plate: None,
            chamber_temp_c: 55.0,
            max_volumetric_flow_mm3_s: 12.0,
            min_layer_time_s: 5.0,
            slowdown_min_speed_mm_s: 10.0,
            retract_override: None,
            cooling: CoolingProfile {
                min_fan_pct: 0.0,
                max_fan_pct: 40.0,
                bridge_fan_pct: Some(60.0),
                aux_fan_pct: 0.0,
                first_layers_fan_off: 4,
            },
            free_strand: None,
        },
        MaterialProfile {
            schema_version: SCHEMA_VERSION.to_string(),
            id: "asa".to_string(),
            name: "Generic ASA".to_string(),
            family: MaterialFamily::Asa,
            density_g_cm3: 1.05,
            nozzle_temp_c: 265.0,
            nozzle_temp_range_c: [240.0, 285.0],
            bed_temp_c: 100.0,
            bed_temps_by_plate: None,
            chamber_temp_c: 55.0,
            max_volumetric_flow_mm3_s: 12.0,
            min_layer_time_s: 5.0,
            slowdown_min_speed_mm_s: 10.0,
            retract_override: None,
            cooling: CoolingProfile {
                min_fan_pct: 0.0,
                max_fan_pct: 40.0,
                bridge_fan_pct: Some(60.0),
                aux_fan_pct: 0.0,
                first_layers_fan_off: 4,
            },
            free_strand: None,
        },
    ]
}

pub fn find_machine_preset(id: &str) -> Option<MachineProfile> {
    builtin_machine_presets().into_iter().find(|m| m.id == id)
}

pub fn find_material_preset(id: &str) -> Option<MaterialProfile> {
    builtin_material_presets().into_iter().find(|m| m.id == id)
}
