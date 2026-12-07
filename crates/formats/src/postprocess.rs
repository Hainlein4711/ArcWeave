use arcweave_core::model::{MachineProfile, MaterialProfile, SegmentKind, ToolpathIR};

use crate::error::FormatError;
use crate::writer::{DialectWriter, GenericDialectWriter};

/// Summary extracted by ArcWeave while analyzing an external slicer's `.gcode`.
#[derive(Debug, Clone, PartialEq)]
pub struct PostProcessSummary {
    pub extrude_moves: usize,
    pub min_xyz_mm: [f64; 3],
    pub max_xyz_mm: [f64; 3],
    pub total_e_mm: f64,
}

/// Post-processes an external slicer `.gcode` file (e.g. OrcaSlicer / PrusaSlicer / Cura):
/// - Computes bounding box, extrusion move count, and total E length,
/// - Injects an `; === ARCWEAVE POST-PROCESS REPORT ===` header block,
/// - Optionally splices a non-planar `crown_ir` toolpath cleanly above `max_z` before the end G-code.
pub fn postprocess_gcode(
    gcode_bytes: &[u8],
    crown_ir: Option<&ToolpathIR>,
    machine: Option<&MachineProfile>,
    materials: &[MaterialProfile],
) -> Result<(Vec<u8>, PostProcessSummary), FormatError> {
    let text = String::from_utf8_lossy(gcode_bytes);
    let lines: Vec<&str> = text.lines().collect();
    if lines.is_empty() {
        return Err(FormatError::ImportFailed("cannot post-process empty G-code".into()));
    }

    let mut min_b = [f64::INFINITY; 3];
    let mut max_b = [f64::NEG_INFINITY; 3];
    let mut extrude_moves = 0_usize;
    let mut total_e = 0.0_f64;
    let mut last_extrude_idx: Option<usize> = None;
    let mut cur_z = 0.0_f64;

    for (idx, line) in lines.iter().enumerate() {
        let code = line.split(';').next().unwrap_or("").trim();
        if code.starts_with("G1 ") || code.starts_with("G0 ") {
            let mut has_e = false;
            let mut e_val = 0.0_f64;
            for tok in code.split_whitespace().skip(1) {
                if let Some(v) = tok.strip_prefix('X').and_then(|s| s.parse::<f64>().ok()) {
                    min_b[0] = min_b[0].min(v);
                    max_b[0] = max_b[0].max(v);
                } else if let Some(v) = tok.strip_prefix('Y').and_then(|s| s.parse::<f64>().ok()) {
                    min_b[1] = min_b[1].min(v);
                    max_b[1] = max_b[1].max(v);
                } else if let Some(v) = tok.strip_prefix('Z').and_then(|s| s.parse::<f64>().ok()) {
                    cur_z = v;
                    min_b[2] = min_b[2].min(v);
                    max_b[2] = max_b[2].max(v);
                } else if let Some(v) = tok.strip_prefix('E').and_then(|s| s.parse::<f64>().ok()) {
                    has_e = true;
                    e_val = v;
                }
            }
            if has_e && e_val > 0.0 {
                extrude_moves += 1;
                total_e += e_val;
                last_extrude_idx = Some(idx);
            }
        }
    }
    let _ = cur_z;

    if min_b[0].is_infinite() {
        min_b = [0.0; 3];
        max_b = [0.0; 3];
    }

    let summary = PostProcessSummary {
        extrude_moves,
        min_xyz_mm: min_b,
        max_xyz_mm: max_b,
        total_e_mm: total_e,
    };

    let mut out_lines: Vec<String> = Vec::with_capacity(lines.len() + 32);
    out_lines.push("; === ARCWEAVE POST-PROCESS REPORT ===".to_string());
    out_lines.push(format!(
        "; Extrusion moves: {} | Total E: {:.2} mm | Bounds Z: [{:.2}, {:.2}] mm",
        summary.extrude_moves, summary.total_e_mm, summary.min_xyz_mm[2], summary.max_xyz_mm[2]
    ));
    out_lines.push("; ====================================".to_string());

    let splice_after = last_extrude_idx.unwrap_or_else(|| lines.len().saturating_sub(1));
    for (idx, line) in lines.iter().enumerate() {
        out_lines.push((*line).to_string());
        if idx == splice_after
            && let (Some(ir), Some(m)) = (crown_ir, machine)
        {
            let shifted = shift_ir_z(ir, summary.max_xyz_mm[2]);
            let body_gcode = render_body_only(&shifted, m, materials)?;
            out_lines.push("; === ARCWEAVE NON-PLANAR CROWN SPLICE ===".to_string());
            out_lines.extend(body_gcode);
            out_lines.push("; === END ARCWEAVE SPLICE ===".to_string());
        }
    }

    let mut result = out_lines.join("\n");
    result.push('\n');
    Ok((result.into_bytes(), summary))
}

fn shift_ir_z(ir: &ToolpathIR, z_offset: f64) -> ToolpathIR {
    let mut cloned = ir.clone();
    for seg in &mut cloned.segments {
        seg.end_mm[2] += z_offset;
    }
    cloned.diagnostics.summary.bounds_mm.min[2] += z_offset;
    cloned.diagnostics.summary.bounds_mm.max[2] += z_offset;
    cloned
}

fn render_body_only(
    ir: &ToolpathIR,
    machine: &MachineProfile,
    materials: &[MaterialProfile],
) -> Result<Vec<String>, FormatError> {
    let mut minimal_machine = machine.clone();
    minimal_machine.templates.start_gcode = "; --arcweave-splice-start--".to_string();
    minimal_machine.templates.end_gcode = "; --arcweave-splice-end--".to_string();
    let bytes = GenericDialectWriter::for_machine(&minimal_machine).write_gcode(ir, &minimal_machine, materials)?;
    let text = String::from_utf8_lossy(&bytes);
    let mut capture = false;
    let mut body = Vec::new();
    for line in text.lines() {
        if line.contains("--arcweave-splice-start--") {
            capture = true;
            continue;
        }
        if line.contains("--arcweave-splice-end--") {
            break;
        }
        if capture && !line.starts_with("G90") && !line.starts_with("M83") {
            body.push(line.to_string());
        }
    }
    let _ = SegmentKind::Extrude;
    Ok(body)
}
