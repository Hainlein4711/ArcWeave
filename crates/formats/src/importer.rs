use std::collections::BTreeMap;

use arcweave_core::model::{
    BedSpec, BuildVolume, ExtruderSpec, FanChannel, FanConfig, FanScale, FirmwareDialect,
    HeadEnvelope, Kinematics, LifecycleTemplates, MachineProfile, Origin, Provenance, RetractSpec,
    SCHEMA_VERSION, SourceFormat, SourceKind, Vec3Offset,
};
use serde_json::Value;

use crate::base64_io::encode_base64;
use crate::error::FormatError;
use crate::zip_io::{ZipEntry, read_zip};

/// Container entries above this size (e.g. Bambu's ~130 KB `project_settings.config`) are not
/// kept: they would push the profile past the SolidCraft user-storage budget.
const MAX_PRESERVED_ENTRY_BYTES: usize = 16 * 1024;

/// Budget of the SolidCraft plugin for one stored machine profile (compact JSON).
pub const MAX_PROFILE_JSON_BYTES: usize = 48 * 1024;

/// Comment lines Bambu Studio / OrcaSlicer write after the machine start block and before the
/// machine end block.
const START_END_MARKER: &str = "; MACHINE_START_GCODE_END";
const END_START_MARKER: &str = "; MACHINE_END_GCODE_START";

/// Result returned by a `ProfileImporter`, containing the inferred profile and review notes.
#[derive(Debug, Clone)]
pub struct ImportedProfile {
    pub profile: MachineProfile,
    pub warnings: Vec<String>,
}

/// Parses user-supplied `.gcode` or `.gcode.3mf` bytes into a printer-agnostic `MachineProfile`.
pub trait ProfileImporter: Send + Sync {
    fn can_import(&self, filename: &str, bytes: &[u8]) -> bool;
    fn import_profile(&self, bytes: &[u8]) -> Result<ImportedProfile, FormatError>;
}

pub struct UniversalProfileImporter;

impl ProfileImporter for UniversalProfileImporter {
    fn can_import(&self, filename: &str, bytes: &[u8]) -> bool {
        let lower = filename.to_ascii_lowercase();
        lower.ends_with(".gcode")
            || lower.ends_with(".3mf")
            || bytes.starts_with(b"PK\x03\x04")
            || bytes.windows(4).any(|w| w == b"G1 " || w == b"G28")
    }

    fn import_profile(&self, bytes: &[u8]) -> Result<ImportedProfile, FormatError> {
        let is_zip = bytes.starts_with(b"PK\x03\x04");
        let (gcode_text, source_format, container_meta, skipped_entries) = if is_zip {
            let entries = read_zip(bytes)?;
            let gcode_entry = entries
                .iter()
                .find(|e| e.name.eq_ignore_ascii_case("Metadata/plate_1.gcode"))
                .or_else(|| {
                    entries
                        .iter()
                        .find(|e| e.name.to_ascii_lowercase().ends_with(".gcode"))
                })
                .ok_or_else(|| {
                    FormatError::ImportFailed("no .gcode file found inside .3mf archive".into())
                })?;
            let (meta, skipped) = extract_preserved_container_metadata(&entries);
            (
                String::from_utf8_lossy(&gcode_entry.data).into_owned(),
                SourceFormat::Gcode3mf,
                meta,
                skipped,
            )
        } else {
            (
                String::from_utf8_lossy(bytes).into_owned(),
                SourceFormat::Gcode,
                None,
                Vec::new(),
            )
        };

        let mut imported = parse_gcode_into_profile(&gcode_text, source_format)?;
        imported.profile.templates.container_metadata = container_meta;
        if !skipped_entries.is_empty() {
            imported.warnings.push(format!(
                "Did not keep large container entries (over {} KiB): {}.",
                MAX_PRESERVED_ENTRY_BYTES / 1024,
                skipped_entries.join(", ")
            ));
        }
        if let Ok(json) = serde_json::to_string(&imported.profile)
            && json.len() > MAX_PROFILE_JSON_BYTES
        {
            imported.warnings.push(format!(
                "Profile is {} KiB as compact JSON; the SolidCraft plugin stores at most {} KiB.",
                json.len().div_ceil(1024),
                MAX_PROFILE_JSON_BYTES / 1024
            ));
        }
        Ok(imported)
    }
}

fn extract_preserved_container_metadata(
    entries: &[ZipEntry],
) -> (Option<BTreeMap<String, Value>>, Vec<String>) {
    let mut preserved = serde_json::Map::new();
    let mut skipped = Vec::new();
    for entry in entries {
        let lower = entry.name.to_ascii_lowercase();
        if lower.ends_with(".gcode")
            || lower.ends_with(".gcode.md5")
            || lower.ends_with("arcweave_diagnostics.json")
            || lower.ends_with(".png")
            || lower.ends_with(".jpg")
            || lower.ends_with(".jpeg")
        {
            continue;
        }
        if entry.data.len() > MAX_PRESERVED_ENTRY_BYTES {
            skipped.push(entry.name.clone());
            continue;
        }
        let keep = lower == "[content_types].xml"
            || lower.ends_with(".rels")
            || lower.ends_with(".model")
            || lower.ends_with(".config")
            || lower.ends_with(".xml")
            || lower.ends_with(".json");
        if keep {
            preserved.insert(
                entry.name.clone(),
                Value::String(encode_base64(&entry.data)),
            );
        }
    }
    if preserved.is_empty() {
        return (None, skipped);
    }
    let mut map = BTreeMap::new();
    map.insert("preserved_entries".to_string(), Value::Object(preserved));
    (Some(map), skipped)
}

fn parse_gcode_into_profile(
    gcode: &str,
    source_format: SourceFormat,
) -> Result<ImportedProfile, FormatError> {
    let lines: Vec<&str> = gcode.lines().collect();
    if lines.is_empty() {
        return Err(FormatError::ImportFailed("empty G-code input".into()));
    }

    let mut warnings = Vec::new();

    // Detect firmware dialect heuristically from commands
    let upper = gcode.to_ascii_uppercase();
    let dialect = if source_format == SourceFormat::Gcode3mf {
        FirmwareDialect::Gcode3mf
    } else if upper.contains("PRINT_START")
        || upper.contains("SET_VELOCITY_LIMIT")
        || upper.contains("EXCLUDE_OBJECT")
    {
        FirmwareDialect::Klipper
    } else if upper.contains("M550") || upper.contains("M566") || upper.contains("M568") {
        FirmwareDialect::Rrf
    } else {
        FirmwareDialect::Marlin
    };

    // Split into start / body / end. Slicers that mark their machine start/end blocks
    // (Bambu Studio, OrcaSlicer) are split on those markers so that no part-specific
    // moves from the reference print leak into the templates. Otherwise fall back to
    // the first/last real extrusion move.
    let first_extrude_idx = lines
        .iter()
        .position(|l| is_extrusion_move(l))
        .unwrap_or_else(|| lines.len().min(30));

    let last_extrude_idx = lines
        .iter()
        .rposition(|l| is_extrusion_move(l))
        .unwrap_or(first_extrude_idx);

    let start_marker_idx = lines.iter().position(|l| l.trim() == START_END_MARKER);
    let end_marker_idx = lines.iter().rposition(|l| l.trim() == END_START_MARKER);

    let start_raw = match start_marker_idx {
        Some(idx) => lines[..=idx].join("\n"),
        None => lines[..first_extrude_idx].join("\n"),
    };
    let end_raw = match end_marker_idx {
        Some(idx) => lines[idx..].join("\n"),
        None if last_extrude_idx + 1 < lines.len() => lines[last_extrude_idx + 1..].join("\n"),
        None => "; Imported end".to_string(),
    };

    // Absolute Z moves in the end sequence were computed by the slicer for the height of the
    // reference print. Replayed after a taller ArcWeave print they would drive the nozzle into
    // the part, so they are rewritten to the safe park height.
    let (end_raw, rewritten_z) = templatize_end_z_moves(&end_raw);
    if rewritten_z > 0 {
        warnings.push(format!(
            "Rewrote {rewritten_z} absolute Z move(s) in the end G-code to {{{{park_z}}}} (reference print height must not leak into other prints); review the end sequence."
        ));
    }

    // Drop what the printer does not need (embedded slicer config, comments, blank lines) so
    // that real-world slicer templates fit the plugin's profile budget.
    let start_raw = compact_template(&start_raw);
    let end_raw = compact_template(&end_raw);

    // Infer nozzle & bed temperatures from start G-code to templatize them safely
    let nozzle_temp = find_command_param(&start_raw, "M109", 'S')
        .or_else(|| find_command_param(&start_raw, "M104", 'S'))
        .or_else(|| find_klipper_param(&start_raw, "EXTRUDER_TEMP"))
        .or_else(|| find_klipper_param(&start_raw, "EXTRUDER"));
    let bed_temp = find_command_param(&start_raw, "M190", 'S')
        .or_else(|| find_command_param(&start_raw, "M140", 'S'))
        .or_else(|| find_klipper_param(&start_raw, "BED_TEMP"))
        .or_else(|| find_klipper_param(&start_raw, "BED"));

    let mut start_tpl = start_raw.clone();
    if let Some(nt) = nozzle_temp {
        start_tpl = replace_temp_value(&start_tpl, nt, "{{nozzle_temp}}");
    } else {
        warnings.push(
            "Could not detect nozzle temperature in start G-code; verify {{nozzle_temp}} manually."
                .into(),
        );
    }
    if let Some(bt) = bed_temp {
        start_tpl = replace_temp_value(&start_tpl, bt, "{{bed_temp}}");
    } else {
        warnings.push(
            "Could not detect bed temperature in start G-code; verify {{bed_temp}} manually."
                .into(),
        );
    }

    let nozzle_diameter = detect_nozzle_diameter(&lines).unwrap_or_else(|| {
        warnings.push("Nozzle diameter not found in comments; defaulted to 0.4 mm.".into());
        0.4
    });

    let (x_max, y_max, z_max, min_xy) = detect_bounds(&lines);
    let origin = if min_xy[0] < -5.0 && min_xy[1] < -5.0 {
        Origin::Center
    } else {
        Origin::FrontLeft
    };

    let (bx, by, bz) = match (x_max, y_max, z_max) {
        (Some(x), Some(y), Some(z)) => (x.max(100.0), y.max(100.0), z.max(100.0)),
        _ => {
            warnings.push("Build volume bounds could not be inferred completely; defaulted to 220x220x220 mm.".into());
            (220.0, 220.0, 220.0)
        }
    };

    let fan_scale = if dialect == FirmwareDialect::Rrf {
        FanScale::UnitFloat
    } else {
        FanScale::Pwm255
    };

    let profile = MachineProfile {
        schema_version: SCHEMA_VERSION.to_string(),
        id: "imported-user-machine".to_string(),
        name: "Imported User Machine Profile".to_string(),
        kinematics: Kinematics::Cartesian,
        origin,
        build_volume: BuildVolume::Box {
            x_mm: bx,
            y_mm: by,
            z_mm: bz,
            safe_margin_xy_mm: 2.0,
        },
        extruders: vec![ExtruderSpec {
            tool_id: 0,
            label: Some("Imported Extruder 0".to_string()),
            nozzle_diameter_mm: nozzle_diameter,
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
        }],
        bed: BedSpec {
            heated: bed_temp.is_some(),
            max_temp_c: 120.0,
            plate_types: None,
        },
        chamber: None,
        fans: FanConfig {
            part: FanChannel {
                index: 0,
                scale: fan_scale,
            },
            aux: None,
            exhaust: None,
        },
        motion_limits: None,
        dialect,
        templates: LifecycleTemplates {
            start_gcode: start_tpl,
            end_gcode: end_raw,
            layer_change_gcode: "; LAYER {{layer_index}}".to_string(),
            tool_change_gcode: "T{{tool_id}}".to_string(),
            container_metadata: None,
        },
        provenance: Provenance {
            source_kind: SourceKind::UserImported,
            source_format: Some(source_format),
            imported_at: None,
            notes: Some("Extracted locally via ArcWeave UniversalProfileImporter.".to_string()),
        },
    };

    Ok(ImportedProfile { profile, warnings })
}

/// Replaces the Z word of every absolute-mode `G0`-`G3` move in `tpl` with `{{park_z}}`.
/// Moves in relative mode (`G91`) are left as they are. Returns the new text and the number of
/// rewritten moves.
/// Comment lines that carry meaning for slicers or printer firmware and are kept verbatim.
const KEPT_COMMENT_LINES: [&str; 4] = [
    START_END_MARKER,
    END_START_MARKER,
    "; EXECUTABLE_BLOCK_START",
    "; EXECUTABLE_BLOCK_END",
];

/// Removes the embedded `CONFIG_BLOCK`, comment-only lines, trailing comments, indentation and
/// blank lines from a lifecycle template. The `HEADER_BLOCK` (read by Bambu firmware and
/// previewers) and the lines in `KEPT_COMMENT_LINES` are kept; in the header the reference
/// print's height and layer count become `{{print_max_z}}` and `{{layer_count}}`.
fn compact_template(tpl: &str) -> String {
    let mut out = Vec::new();
    let mut in_header = false;
    let mut in_config = false;
    for line in tpl.lines() {
        let trimmed = line.trim();
        match trimmed {
            "; CONFIG_BLOCK_START" => {
                in_config = true;
                continue;
            }
            "; CONFIG_BLOCK_END" => {
                in_config = false;
                continue;
            }
            "; HEADER_BLOCK_START" => in_header = true,
            _ => {}
        }
        if in_config {
            continue;
        }
        if in_header {
            let lower = trimmed.to_ascii_lowercase();
            if lower.starts_with("; max_z_height:") {
                out.push("; max_z_height: {{print_max_z}}".to_string());
            } else if lower.starts_with("; total layer number:") {
                out.push("; total layer number: {{layer_count}}".to_string());
            } else {
                out.push(trimmed.to_string());
            }
            if trimmed == "; HEADER_BLOCK_END" {
                in_header = false;
            }
            continue;
        }
        if KEPT_COMMENT_LINES.contains(&trimmed) {
            out.push(trimmed.to_string());
            continue;
        }
        let code = trimmed.split(';').next().unwrap_or("").trim_end();
        if !code.is_empty() {
            out.push(code.to_string());
        }
    }
    out.join("\n")
}

fn templatize_end_z_moves(tpl: &str) -> (String, usize) {
    let mut absolute = true;
    let mut count = 0;
    let out = tpl
        .lines()
        .map(|line| {
            let (code, comment) = match line.find(';') {
                Some(pos) => (&line[..pos], &line[pos..]),
                None => (line, ""),
            };
            let mut words = code.split_whitespace();
            let Some(cmd) = words.next() else {
                return line.to_string();
            };
            match cmd.to_ascii_uppercase().as_str() {
                "G90" => absolute = true,
                "G91" => absolute = false,
                "G0" | "G1" | "G2" | "G3" if absolute => {
                    let has_z = code.split_whitespace().skip(1).any(|w| {
                        (w.starts_with('Z') || w.starts_with('z')) && w[1..].parse::<f64>().is_ok()
                    });
                    if has_z {
                        count += 1;
                        let indent = &line[..line.len() - line.trim_start().len()];
                        let rewritten = code
                            .split_whitespace()
                            .map(|w| {
                                if (w.starts_with('Z') || w.starts_with('z'))
                                    && w[1..].parse::<f64>().is_ok()
                                {
                                    "Z{{park_z}}".to_string()
                                } else {
                                    w.to_string()
                                }
                            })
                            .collect::<Vec<_>>()
                            .join(" ");
                        return if comment.is_empty() {
                            format!("{indent}{rewritten}")
                        } else {
                            format!("{indent}{rewritten} {comment}")
                        };
                    }
                }
                _ => {}
            }
            line.to_string()
        })
        .collect::<Vec<_>>()
        .join("\n");
    (out, count)
}

fn is_extrusion_move(line: &str) -> bool {
    let trimmed = line.split(';').next().unwrap_or("").trim();
    (trimmed.starts_with("G1 ") || trimmed.starts_with("G0 "))
        && trimmed.contains(" E")
        && (trimmed.contains(" X") || trimmed.contains(" Y"))
}

fn find_command_param(gcode: &str, cmd: &str, param: char) -> Option<i64> {
    for line in gcode.lines() {
        let code = line.split(';').next().unwrap_or("").trim();
        if code.starts_with(cmd) {
            for tok in code.split_whitespace().skip(1) {
                if let Some(rest) = tok.strip_prefix(param)
                    && let Ok(val) = rest.parse::<f64>()
                    && val > 20.0
                {
                    return Some(val.round() as i64);
                }
            }
        }
    }
    None
}

fn find_klipper_param(gcode: &str, key: &str) -> Option<i64> {
    let needle = format!("{key}=");
    for line in gcode.lines() {
        let upper = line.to_ascii_uppercase();
        if let Some(pos) = upper.find(&needle) {
            let after = &upper[pos + needle.len()..];
            let token = after.split_whitespace().next().unwrap_or("");
            if let Ok(val) = token.parse::<f64>()
                && val > 20.0
            {
                return Some(val.round() as i64);
            }
        }
    }
    None
}

fn replace_temp_value(tpl: &str, value: i64, placeholder: &str) -> String {
    let needle = value.to_string();
    tpl.lines()
        .map(|line| {
            if line.trim_start().starts_with(';') {
                line.to_string()
            } else {
                let mut out = line.to_string();
                for prefix in ["S", "="] {
                    let target = format!("{prefix}{needle}");
                    let replacement = format!("{prefix}{placeholder}");
                    if out.contains(&target) {
                        out = out.replace(&target, &replacement);
                    }
                }
                out
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn detect_nozzle_diameter(lines: &[&str]) -> Option<f64> {
    for line in lines.iter().take(250) {
        let lower = line.to_ascii_lowercase();
        if lower.contains("nozzle_diameter")
            && let Some((_, rhs)) = lower.split_once('=')
        {
            let token = rhs.trim().split(',').next().unwrap_or("").trim();
            if let Ok(v) = token.parse::<f64>()
                && (0.1..=3.0).contains(&v)
            {
                return Some(v);
            }
        }
    }
    None
}

fn detect_bounds(lines: &[&str]) -> (Option<f64>, Option<f64>, Option<f64>, [f64; 2]) {
    let mut min_xy = [f64::INFINITY; 2];
    let mut max_x = f64::NEG_INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    let mut max_z = f64::NEG_INFINITY;

    for line in lines {
        let code = line.split(';').next().unwrap_or("").trim();
        if code.starts_with("G1 ") || code.starts_with("G0 ") {
            for tok in code.split_whitespace().skip(1) {
                if let Some(v) = tok.strip_prefix('X').and_then(|s| s.parse::<f64>().ok()) {
                    min_xy[0] = min_xy[0].min(v);
                    max_x = max_x.max(v);
                } else if let Some(v) = tok.strip_prefix('Y').and_then(|s| s.parse::<f64>().ok()) {
                    min_xy[1] = min_xy[1].min(v);
                    max_y = max_y.max(v);
                } else if let Some(v) = tok.strip_prefix('Z').and_then(|s| s.parse::<f64>().ok()) {
                    max_z = max_z.max(v);
                }
            }
        }
    }

    (
        max_x.is_finite().then_some((max_x + 20.0).ceil()),
        max_y.is_finite().then_some((max_y + 20.0).ceil()),
        max_z.is_finite().then_some((max_z + 20.0).ceil()),
        if min_xy[0].is_finite() {
            min_xy
        } else {
            [0.0, 0.0]
        },
    )
}
