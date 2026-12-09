export type HeatmapMode = "flow" | "speed" | "overhang" | "collision" | "role";

export interface GeneratorMetadata {
  id: string;
  name: string;
  description: string;
  category: string;
}

export type ParameterType =
  | {
      kind: "float";
      min: number;
      max: number;
      step: number;
      default: number;
    }
  | {
      kind: "integer";
      min: number;
      max: number;
      default: number;
    }
  | {
      kind: "boolean";
      default: boolean;
    }
  | {
      kind: "enum";
      options: string[];
      default: string;
    };

export interface ParameterField {
  key: string;
  label: string;
  unit: string | null;
  group: string;
  description: string;
  param_type: ParameterType;
}

export interface ParameterSchema {
  fields: ParameterField[];
}

export interface GeneratorEntry {
  metadata: GeneratorMetadata;
  schema: ParameterSchema;
}

export interface MachineProfile {
  schema_version: string;
  id: string;
  name: string;
  kinematics: "cartesian" | "corexy" | "delta";
  origin: "front_left" | "center";
  build_volume:
    | { shape: "box"; x_mm: number; y_mm: number; z_mm: number }
    | { shape: "cylinder"; diameter_mm: number; z_mm: number };
  extruders: Array<{ tool_id?: number; [key: string]: unknown }>;
  dialect: "marlin" | "klipper" | "rrf";
  [key: string]: unknown;
}

export interface MaterialProfile {
  schema_version: string;
  id: string;
  name: string;
  family: string;
  density_g_cm3: number;
  nozzle_temp_c: number;
  bed_temp_c: number;
  max_volumetric_flow_mm3_s: number;
  min_layer_time_s: number;
  [key: string]: unknown;
}

export interface PresetCatalog {
  machines: MachineProfile[];
  materials: MaterialProfile[];
}

export interface ImportedProfileResponse {
  profile: MachineProfile;
  warnings: string[];
}

export interface ToolAssignment {
  tool_id: number;
  material_profile_id: string;
  temp_offset_c: number;
  flow_multiplier: number;
}

export interface ProjectSpec {
  schema_version: string;
  project_name: string | null;
  generator_id: string;
  params: Record<string, number | boolean | string>;
  geometry_inputs: Array<
    | { kind: "svg_path"; role: "outline" | "side_profile"; svg_path_d: string; scale_mm_per_unit?: number }
    | { kind: "polyline_3d"; role: string; closed: boolean; points_mm: Array<[number, number, number]> }
    | {
        kind: "mesh";
        role: "body";
        body?: string;
        positions_mm: Array<[number, number, number]>;
        triangles: Array<[number, number, number]>;
      }
  > | null;
  machine_profile_id: string;
  plate_type: string | null;
  tool_assignments: ToolAssignment[];
  output_target: "gcode" | "gcode3mf" | "stl" | "glb" | "ir";
  safety: {
    collision_check: boolean;
    auto_layer_time_slowdown: boolean;
    auto_flow_throttle: boolean;
    max_segments_limit: number;
  };
}

export interface ToolpathSegment {
  kind: "extrude" | "travel" | "dwell_extrude" | "tool_change" | "layer_mark";
  tool_id: number;
  end_mm: [number, number, number];
  width_mm?: number;
  height_mm?: number;
  speed_mm_s: number;
  role:
    | "bottom"
    | "wall"
    | "non_planar_wall"
    | "infill"
    | "non_planar_top"
    | "free_strand"
    | "bridge"
    | "support"
    | "skirt"
    | "travel"
    | "calib";
  flags?: string[];
}

export interface SegmentMetric {
  volumetric_flow_mm3_s: number;
  speed_mm_s: number;
  layer_time_s?: number;
  overhang_deg: number;
  unsupported_span_mm: number;
  collision_margin_mm: number;
}

export interface DiagnosticFinding {
  severity: "info" | "warning" | "error";
  code: string;
  message: string;
  segment_index?: number;
}

export interface ToolpathSummary {
  segment_count: number;
  estimated_time_s: number;
  total_extruded_mm3: number;
  total_filament_g: number;
  max_volumetric_flow_mm3_s: number;
  min_layer_time_s: number;
  bounds_mm: {
    min: [number, number, number];
    max: [number, number, number];
  };
}

export interface ToolpathIR {
  schema_version: string;
  units: {
    length: string;
    speed: string;
    flow: string;
    temperature: string;
  };
  tools: Array<{
    tool_id: number;
    nozzle_diameter_mm: number;
    filament_diameter_mm: number;
    material_id: string;
  }>;
  segments: ToolpathSegment[];
  diagnostics: {
    ok: boolean;
    summary: ToolpathSummary;
    findings: DiagnosticFinding[];
    segment_metrics: SegmentMetric[];
  };
}

export interface ImportedMesh {
  positions_mm: Array<[number, number, number]>;
  triangles: Array<[number, number, number]>;
  bounds_mm: { min: [number, number, number]; max: [number, number, number] };
}
