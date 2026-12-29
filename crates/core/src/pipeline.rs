use std::f64::consts::PI;

use crate::collision::{HeightField, flank_slope_limit_deg};
use crate::error::CoreError;
use crate::generators::find_generator;
use crate::model::{
    BoundsMm, BuildVolume, DiagnosticFinding, DiagnosticSummary, ExtruderSpec, MachineProfile,
    MaterialProfile, Origin, ProjectSpec, Segment, SegmentFlag, SegmentKind, SegmentMetric,
    SegmentRole, Severity, ToolpathIR,
};

/// Runs the complete ArcWeave generation, physics, slowdown, collision, and preflight pipeline.
pub fn run_pipeline(
    spec: &ProjectSpec,
    machine: &MachineProfile,
    materials: &[MaterialProfile],
) -> Result<ToolpathIR, CoreError> {
    if spec.tool_assignments.is_empty() {
        return Err(CoreError::InvalidSpec("tool_assignments cannot be empty".into()));
    }

    for assignment in &spec.tool_assignments {
        if !machine.extruders.iter().any(|e| e.tool_id == assignment.tool_id) {
            return Err(CoreError::UnknownTool(assignment.tool_id));
        }
        if !materials.iter().any(|m| m.id == assignment.material_profile_id) {
            return Err(CoreError::MissingMaterial(assignment.material_profile_id.clone()));
        }
    }

    let generator = find_generator(&spec.generator_id)
        .ok_or_else(|| CoreError::UnknownGenerator(spec.generator_id.clone()))?;

    let ir = generator.generate(spec, machine, materials)?;
    process_ir(ir, spec, machine, materials)
}

/// Applies flow/speed limits, layer-time slowdown, collision and preflight checks to a
/// generated toolpath. Split from [`run_pipeline`] so checks can be tested on hand-built paths.
pub(crate) fn process_ir(
    mut ir: ToolpathIR,
    spec: &ProjectSpec,
    machine: &MachineProfile,
    materials: &[MaterialProfile],
) -> Result<ToolpathIR, CoreError> {

    if ir.segments.len() > spec.safety.max_segments_limit {
        return Err(CoreError::ValidationFailed(format!(
            "generated {} segments, exceeding safety limit {}",
            ir.segments.len(),
            spec.safety.max_segments_limit
        )));
    }

    // Build lookup helpers per tool_id
    let lookup_tool = |tool_id: u8| -> Option<(&ExtruderSpec, &MaterialProfile, f64)> {
        let assign = spec.tool_assignments.iter().find(|a| a.tool_id == tool_id)?;
        let ext = machine.extruders.iter().find(|e| e.tool_id == tool_id)?;
        let mat = materials.iter().find(|m| m.id == assign.material_profile_id)?;
        Some((ext, mat, assign.flow_multiplier))
    };

    // 1. Apply volumetric flow throttling and machine XY speed limits
    let mut prev_pos = [0.0_f64; 3];
    for (idx, seg) in ir.segments.iter_mut().enumerate() {
        if idx == 0 && seg.kind == SegmentKind::Travel {
            prev_pos = seg.end_mm;
            continue;
        }

        if let Some(limits) = &machine.motion_limits
            && let Some(max_xy) = limits.max_speed_xy_mm_s
            && seg.speed_mm_s > max_xy
        {
            seg.speed_mm_s = max_xy;
        }

        if seg.kind == SegmentKind::Extrude
            && let (Some(w), Some(h), Some((ext, mat, flow_mult))) =
                (seg.width_mm, seg.height_mm, lookup_tool(seg.tool_id))
        {
            let area = cross_section_area_mm2(w, h) * flow_mult;
            let max_flow = ext
                .max_volumetric_flow_mm3_s
                .min(mat.max_volumetric_flow_mm3_s);
            let current_flow = area * seg.speed_mm_s;
            if spec.safety.auto_flow_throttle && area > 1e-9 && current_flow > max_flow + 1e-6 {
                seg.speed_mm_s = (max_flow / area).max(0.5);
                if !seg.flags.contains(&SegmentFlag::ThrottledFlow) {
                    seg.flags.push(SegmentFlag::ThrottledFlow);
                }
            }

            if (seg.role == SegmentRole::FreeStrand || seg.flags.contains(&SegmentFlag::FreeAir))
                && let Some(fs) = &mat.free_strand
            {
                if let Some(sf) = fs.strand_fan_pct {
                    seg.fan_part_pct = Some(seg.fan_part_pct.unwrap_or(0.0).max(sf));
                }
                if let Some(t_sol) = fs.solidification_time_s
                    && t_sol > 0.0
                {
                    let seg_dist = distance_3d(prev_pos, seg.end_mm);
                    if seg_dist > 1e-4 {
                        let paced_speed = (seg_dist / t_sol).max(mat.slowdown_min_speed_mm_s);
                        if seg.speed_mm_s > paced_speed + 1e-6 {
                            seg.speed_mm_s = paced_speed;
                            if !seg.flags.contains(&SegmentFlag::ThrottledLayerTime) {
                                seg.flags.push(SegmentFlag::ThrottledLayerTime);
                            }
                        }
                    }
                }
            }
        }
        if seg.kind != SegmentKind::LayerMark && seg.kind != SegmentKind::ToolChange {
            prev_pos = seg.end_mm;
        }
    }
    let _ = prev_pos;

    // 2. Apply automatic layer-time slowdown between LayerMark boundaries
    let layer_ranges = compute_layer_ranges(&ir.segments);
    let mut layer_times_per_seg = vec![None; ir.segments.len()];

    for range in &layer_ranges {
        let mut dur = 0.0_f64;
        let mut min_req_time = 0.0_f64;
        let mut min_slowdown_speed = 5.0_f64;
        let mut pos = if range.start > 0 {
            ir.segments[range.start - 1].end_mm
        } else {
            [0.0; 3]
        };

        for (offset, seg) in ir.segments[range.start..range.end].iter().enumerate() {
            let idx = range.start + offset;
            if idx > 0 || seg.kind != SegmentKind::Travel {
                let d = distance_3d(pos, seg.end_mm);
                if seg.speed_mm_s > 1e-6 {
                    dur += d / seg.speed_mm_s;
                }
            }
            if let Some(dwell) = seg.dwell_s {
                dur += dwell;
            }
            if seg.kind == SegmentKind::Extrude
                && let Some((_, mat, _)) = lookup_tool(seg.tool_id)
            {
                min_req_time = min_req_time.max(mat.min_layer_time_s);
                min_slowdown_speed = min_slowdown_speed.max(mat.slowdown_min_speed_mm_s);
            }
            pos = seg.end_mm;
        }

        if spec.safety.auto_layer_time_slowdown
            && min_req_time > 0.0
            && dur > 1e-4
            && dur < min_req_time
        {
            let factor = dur / min_req_time;
            for seg in &mut ir.segments[range.start..range.end] {
                if seg.kind == SegmentKind::Extrude {
                    let scaled = (seg.speed_mm_s * factor).max(min_slowdown_speed);
                    if scaled < seg.speed_mm_s - 1e-6 {
                        seg.speed_mm_s = scaled;
                        if !seg.flags.contains(&SegmentFlag::ThrottledLayerTime) {
                            seg.flags.push(SegmentFlag::ThrottledLayerTime);
                        }
                    }
                }
            }
            // Recompute actual duration after clamping
            dur = recompute_range_duration(&ir.segments, range.start, range.end);
        }

        for slot in &mut layer_times_per_seg[range.start..range.end] {
            *slot = Some(dur);
        }
    }

    // 3. Collision heightfield + per-segment metrics + preflight checks
    // Keep findings the generator reported (e.g. geometry simplifications).
    let mut findings: Vec<DiagnosticFinding> = std::mem::take(&mut ir.diagnostics.findings);
    let mut metrics: Vec<SegmentMetric> = Vec::with_capacity(ir.segments.len());
    let mut heightfield = HeightField::new(1.0);
    let mut recheck_budget = COLLISION_RECHECK_BUDGET;
    // Highest extruded Z up to and including each segment.
    let mut printed_top: Vec<f64> = Vec::with_capacity(ir.segments.len());

    let mut min_b = [f64::INFINITY; 3];
    let mut max_b = [f64::NEG_INFINITY; 3];
    let mut total_time_s = 0.0_f64;
    let mut total_vol_mm3 = 0.0_f64;
    let mut total_mass_g = 0.0_f64;
    let mut max_flow_seen = 0.0_f64;
    let mut min_layer_time_seen = f64::INFINITY;
    let mut long_span_count = 0usize;
    let mut max_long_span_mm = 0.0_f64;
    let mut long_span_limit_mm = 0.0_f64;
    let mut first_long_span_idx: Option<usize> = None;
    let mut steep_slope_count = 0usize;
    let mut worst_slope_excess_deg = f64::NEG_INFINITY;
    let mut worst_slope_deg = 0.0_f64;
    let mut worst_slope_limit_deg = 0.0_f64;
    let mut first_steep_slope_idx: Option<usize> = None;

    let mut cur_pos = [0.0_f64; 3];

    for (idx, seg) in ir.segments.iter().enumerate() {
        let mut collision_margin = f64::INFINITY;
        let mut flow = 0.0_f64;
        let mut overhang_deg = 0.0_f64;
        let mut unsupported_span = 0.0_f64;

        // Check NaN/Inf
        if !seg.end_mm.iter().all(|v| v.is_finite()) || !seg.speed_mm_s.is_finite() {
            findings.push(DiagnosticFinding {
                severity: Severity::Error,
                code: "NON_FINITE_VALUE".to_string(),
                message: format!("segment {idx} contains non-finite coordinates or speed"),
                segment_index: Some(idx),
            });
        }

        // Check build volume
        if !point_in_build_volume(seg.end_mm, machine) {
            findings.push(DiagnosticFinding {
                severity: Severity::Error,
                code: "OUT_OF_BUILD_VOLUME".to_string(),
                message: format!(
                    "segment {idx} at ({:.2}, {:.2}, {:.2}) exceeds machine build volume",
                    seg.end_mm[0], seg.end_mm[1], seg.end_mm[2]
                ),
                segment_index: Some(idx),
            });
        }

        // Update bounding box for physical moves
        if seg.kind != SegmentKind::LayerMark && seg.kind != SegmentKind::ToolChange {
            for axis in 0..3 {
                min_b[axis] = min_b[axis].min(seg.end_mm[axis]);
                max_b[axis] = max_b[axis].max(seg.end_mm[axis]);
            }
        }

        // Check temperature bounds
        if let (Some(temp), Some((ext, mat, _))) = (seg.nozzle_temp_c, lookup_tool(seg.tool_id)) {
            if temp > ext.max_temp_c {
                findings.push(DiagnosticFinding {
                    severity: Severity::Error,
                    code: "TEMP_ABOVE_EXTRUDER_MAX".to_string(),
                    message: format!("requested nozzle temp {temp:.1} C exceeds extruder max {:.1} C", ext.max_temp_c),
                    segment_index: Some(idx),
                });
            } else if temp < mat.nozzle_temp_range_c[0] || temp > mat.nozzle_temp_range_c[1] {
                findings.push(DiagnosticFinding {
                    severity: Severity::Warning,
                    code: "TEMP_OUTSIDE_MATERIAL_RANGE".to_string(),
                    message: format!(
                        "nozzle temp {temp:.1} C outside material range [{:.1}, {:.1}] C",
                        mat.nozzle_temp_range_c[0], mat.nozzle_temp_range_c[1]
                    ),
                    segment_index: Some(idx),
                });
            }
        }

        let dist = if idx == 0 && seg.kind == SegmentKind::Travel {
            0.0
        } else {
            distance_3d(cur_pos, seg.end_mm)
        };

        if seg.speed_mm_s > 1e-6 && dist > 0.0 {
            total_time_s += dist / seg.speed_mm_s;
        }
        if let Some(dwell) = seg.dwell_s {
            total_time_s += dwell;
        }

        if let Some((ext, _, _)) = lookup_tool(seg.tool_id)
            && spec.safety.collision_check
            && (seg.kind == SegmentKind::Extrude || (idx > 0 && seg.kind == SegmentKind::Travel))
        {
            // Check the end point plus interior points of long travel moves, so a travel that
            // sweeps across printed material is caught even when both ends are clear. Extrusions
            // follow the material they lay down; sampling them only adds 1 mm grid noise.
            // Near misses and collisions on the grid are measured again on the real path.
            let mut clearance_at = |p: [f64; 3]| {
                let grid = heightfield.evaluate_head_clearance(p[0], p[1], p[2], &ext.head_envelope);
                if grid >= COLLISION_RECHECK_BELOW_MM {
                    return grid;
                }
                heightfield
                    .exact_head_clearance(&ir.segments[..idx], &printed_top, p, &ext.head_envelope, &mut recheck_budget)
                    .unwrap_or(grid)
            };
            let mut worst_point = seg.end_mm;
            collision_margin = clearance_at(seg.end_mm);
            let interior = if seg.kind == SegmentKind::Travel && dist > COLLISION_SAMPLE_STEP_MM {
                (dist / COLLISION_SAMPLE_STEP_MM).ceil() as usize - 1
            } else {
                0
            };
            for k in 1..=interior {
                let t = k as f64 / (interior + 1) as f64;
                let p = [
                    cur_pos[0] + (seg.end_mm[0] - cur_pos[0]) * t,
                    cur_pos[1] + (seg.end_mm[1] - cur_pos[1]) * t,
                    cur_pos[2] + (seg.end_mm[2] - cur_pos[2]) * t,
                ];
                let c = clearance_at(p);
                if c < collision_margin {
                    collision_margin = c;
                    worst_point = p;
                }
            }
            if collision_margin < COLLISION_MARGIN_MM {
                findings.push(DiagnosticFinding {
                    severity: Severity::Error,
                    code: "HEAD_COLLISION".to_string(),
                    message: format!(
                        "head envelope collision at segment {idx} ({:.2}, {:.2}, {:.2}): clearance {collision_margin:.2} mm",
                        worst_point[0], worst_point[1], worst_point[2]
                    ),
                    segment_index: Some(idx),
                });
            }
        }

        if seg.kind == SegmentKind::Extrude {
            if let (Some(w), Some(h), Some((ext, mat, flow_mult))) =
                (seg.width_mm, seg.height_mm, lookup_tool(seg.tool_id))
            {
                let area = cross_section_area_mm2(w, h) * flow_mult;
                flow = area * seg.speed_mm_s;
                max_flow_seen = max_flow_seen.max(flow);
                let vol = area * dist;
                total_vol_mm3 += vol;
                total_mass_g += (vol / 1000.0) * mat.density_g_cm3;
                heightfield.record_segment(cur_pos, seg.end_mm, w);

                if seg.role == SegmentRole::FreeStrand || seg.flags.contains(&SegmentFlag::FreeAir) {
                    unsupported_span = dist;
                    if let Some(fs) = &mat.free_strand
                        && let Some(mult) = fs.max_unsupported_span_nozzle_mult
                    {
                        // Warn only when unbraced airborne spans exceed realistic bridged/cooled lengths (~12+ mm on 0.4 mm nozzle)
                        let warn_limit = ext.nozzle_diameter_mm * mult * 24.0;
                        if unsupported_span > warn_limit {
                            long_span_count += 1;
                            if unsupported_span > max_long_span_mm {
                                max_long_span_mm = unsupported_span;
                                long_span_limit_mm = warn_limit;
                            }
                            if first_long_span_idx.is_none() {
                                first_long_span_idx = Some(idx);
                            }
                        }
                    }
                }
            }
            if dist > 1e-6 {
                let dz_signed = seg.end_mm[2] - cur_pos[2];
                let dz = dz_signed.abs();
                let dxy = ((seg.end_mm[0] - cur_pos[0]).powi(2) + (seg.end_mm[1] - cur_pos[1]).powi(2)).sqrt();
                overhang_deg = dz.atan2(dxy).to_degrees();

                // Nozzle flank vs. strand slope: probe towards the material that rises above the
                // tip (behind for descending strands, ahead for ascending ones).
                if spec.safety.collision_check
                    && dz > 1e-6
                    && dxy > 1e-6
                    && let Some((ext, _, _)) = lookup_tool(seg.tool_id)
                {
                    let sign = if dz_signed < 0.0 { -1.0 } else { 1.0 };
                    let probe = [
                        sign * (seg.end_mm[0] - cur_pos[0]),
                        sign * (seg.end_mm[1] - cur_pos[1]),
                    ];
                    if let Some(limit) = flank_slope_limit_deg(&ext.head_envelope, probe)
                        && overhang_deg > limit + FLANK_SLOPE_TOLERANCE_DEG
                    {
                        steep_slope_count += 1;
                        if overhang_deg - limit > worst_slope_excess_deg {
                            worst_slope_excess_deg = overhang_deg - limit;
                            worst_slope_deg = overhang_deg;
                            worst_slope_limit_deg = limit;
                        }
                        if first_steep_slope_idx.is_none() {
                            first_steep_slope_idx = Some(idx);
                        }
                    }
                }
            }
        }

        if let Some(lt) = layer_times_per_seg[idx]
            && lt > 0.0
        {
            min_layer_time_seen = min_layer_time_seen.min(lt);
        }

        let top_before = printed_top.last().copied().unwrap_or(f64::NEG_INFINITY);
        printed_top.push(if seg.kind == SegmentKind::Extrude {
            top_before.max(cur_pos[2]).max(seg.end_mm[2])
        } else {
            top_before
        });

        metrics.push(SegmentMetric {
            volumetric_flow_mm3_s: flow,
            speed_mm_s: seg.speed_mm_s,
            layer_time_s: layer_times_per_seg[idx],
            overhang_deg,
            unsupported_span_mm: unsupported_span,
            collision_margin_mm: if collision_margin.is_finite() {
                collision_margin
            } else {
                999.0
            },
        });

        if seg.kind != SegmentKind::LayerMark && seg.kind != SegmentKind::ToolChange {
            cur_pos = seg.end_mm;
        }
    }

    if long_span_count > 0 {
        findings.push(DiagnosticFinding {
            severity: Severity::Warning,
            code: "UNSUPPORTED_SPAN_WARNING".to_string(),
            message: format!(
                "{long_span_count} free-strand segment(s) exceed {long_span_limit_mm:.1} mm span (max {max_long_span_mm:.2} mm) — ensure strong part cooling or increase fields_per_rev"
            ),
            segment_index: first_long_span_idx,
        });
    }

    if steep_slope_count > 0 {
        findings.push(DiagnosticFinding {
            severity: Severity::Warning,
            code: "NOZZLE_FLANK_SLOPE".to_string(),
            message: format!(
                "{steep_slope_count} extrusion segment(s) are steeper than the nozzle flank allows (max {worst_slope_deg:.1} deg vs. limit {worst_slope_limit_deg:.1} deg) — the nozzle may drag through freshly printed material; reduce wave amplitude/slope or check the head envelope"
            ),
            segment_index: first_steep_slope_idx,
        });
    }

    if min_b[0].is_infinite() {
        min_b = [0.0; 3];
        max_b = [0.0; 3];
    }
    if min_layer_time_seen.is_infinite() {
        min_layer_time_seen = 0.0;
    }

    let ok = !findings.iter().any(|f| f.severity == Severity::Error);
    ir.diagnostics.ok = ok;
    ir.diagnostics.findings = findings;
    ir.diagnostics.segment_metrics = metrics;
    ir.diagnostics.summary = DiagnosticSummary {
        segment_count: ir.segments.len(),
        estimated_time_s: total_time_s,
        total_extruded_mm3: total_vol_mm3,
        total_filament_g: total_mass_g,
        max_volumetric_flow_mm3_s: max_flow_seen,
        min_layer_time_s: min_layer_time_seen,
        bounds_mm: BoundsMm {
            min: min_b,
            max: max_b,
        },
    };

    Ok(ir)
}

/// Clearance (mm) below which the head counts as colliding with printed material.
const COLLISION_MARGIN_MM: f64 = -0.05;

/// Grid clearance (mm) below which the clearance is measured on the real path. The grid can be off
/// by more than half a millimetre either way, so near misses are rechecked as well as collisions.
const COLLISION_RECHECK_BELOW_MM: f64 = 0.6;

/// Work spent on rechecking grid collisions, in segments and samples looked at. Keeps a print with
/// very many near misses from running into the host's time limit; past it the grid result stands.
const COLLISION_RECHECK_BUDGET: usize = 200_000_000;

/// Spacing (mm) of interior collision samples along long travel moves (twice the 1 mm heightfield
/// cell). The envelope is far wider than this step, so an obstacle cannot pass between samples.
const COLLISION_SAMPLE_STEP_MM: f64 = 2.0;

/// Slope (degrees) a strand may exceed the nozzle flank limit before `NOZZLE_FLANK_SLOPE` is
/// reported. Absorbs chord/discretisation noise of the generators.
const FLANK_SLOPE_TOLERANCE_DEG: f64 = 1.0;

/// Stadium cross-section area (rectangular core + semicircular ends) in mm^2.
pub fn cross_section_area_mm2(width_mm: f64, height_mm: f64) -> f64 {
    if width_mm <= 0.0 || height_mm <= 0.0 {
        return 0.0;
    }
    if width_mm >= height_mm {
        (width_mm - height_mm) * height_mm + PI * (height_mm * 0.5).powi(2)
    } else {
        PI * (width_mm * 0.5) * (height_mm * 0.5)
    }
}

fn distance_3d(a: [f64; 3], b: [f64; 3]) -> f64 {
    let dx = b[0] - a[0];
    let dy = b[1] - a[1];
    let dz = b[2] - a[2];
    (dx * dx + dy * dy + dz * dz).sqrt()
}

struct LayerRange {
    start: usize,
    end: usize,
}

fn compute_layer_ranges(segments: &[Segment]) -> Vec<LayerRange> {
    let mut ranges = Vec::new();
    let mut start = 0;
    for (idx, seg) in segments.iter().enumerate() {
        if seg.kind == SegmentKind::LayerMark {
            if idx > start {
                ranges.push(LayerRange { start, end: idx });
            }
            start = idx + 1;
        }
    }
    if start < segments.len() {
        ranges.push(LayerRange {
            start,
            end: segments.len(),
        });
    }
    ranges
}

fn recompute_range_duration(segments: &[Segment], start: usize, end: usize) -> f64 {
    let mut dur = 0.0;
    let mut pos = if start > 0 {
        segments[start - 1].end_mm
    } else {
        [0.0; 3]
    };
    for (offset, seg) in segments[start..end].iter().enumerate() {
        let idx = start + offset;
        if idx > 0 || seg.kind != SegmentKind::Travel {
            let d = distance_3d(pos, seg.end_mm);
            if seg.speed_mm_s > 1e-6 {
                dur += d / seg.speed_mm_s;
            }
        }
        if let Some(dwell) = seg.dwell_s {
            dur += dwell;
        }
        pos = seg.end_mm;
    }
    dur
}

fn point_in_build_volume(pt: [f64; 3], machine: &MachineProfile) -> bool {
    let eps = 1e-4;
    if pt[2] < -eps {
        return false;
    }
    match &machine.build_volume {
        BuildVolume::Box {
            x_mm,
            y_mm,
            z_mm,
            safe_margin_xy_mm,
        } => {
            if pt[2] > *z_mm + eps {
                return false;
            }
            let m = *safe_margin_xy_mm;
            match machine.origin {
                Origin::FrontLeft => {
                    pt[0] >= m - eps
                        && pt[0] <= x_mm - m + eps
                        && pt[1] >= m - eps
                        && pt[1] <= y_mm - m + eps
                }
                Origin::Center => {
                    let hx = x_mm * 0.5 - m;
                    let hy = y_mm * 0.5 - m;
                    pt[0].abs() <= hx + eps && pt[1].abs() <= hy + eps
                }
            }
        }
        BuildVolume::Cylinder {
            diameter_mm,
            z_mm,
            safe_margin_xy_mm,
        } => {
            if pt[2] > *z_mm + eps {
                return false;
            }
            let r = (diameter_mm * 0.5 - safe_margin_xy_mm).max(0.0);
            let (cx, cy) = match machine.origin {
                Origin::Center => (0.0, 0.0),
                Origin::FrontLeft => (diameter_mm * 0.5, diameter_mm * 0.5),
            };
            let dx = pt[0] - cx;
            let dy = pt[1] - cy;
            (dx * dx + dy * dy).sqrt() <= r + eps
        }
    }
}
