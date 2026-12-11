//! Toolpath preview inside SolidCraft: turns a toolpath into a small set of coloured 3D brush
//! strokes (`sketch.brush_3d`) that the command plugin draws into a 3D sketch.
//!
//! The host draws every stroke point as sketch geometry, so the preview keeps a point budget:
//! it first simplifies the polylines (Douglas-Peucker, growing tolerance) and, if that is not
//! enough, shows only every n-th layer. Layers with non-planar paths are thinned out last.

use arcweave_core::model::{
    BuildVolume, GeometryInput, MachineProfile, Origin, ProjectSpec, SegmentKind, SegmentRole,
    ToolpathIR,
};
use std::collections::BTreeMap;

use serde::Serialize;

/// Name of the 3D sketch that holds the preview. A new run replaces the sketch of that name.
pub const PREVIEW_SKETCH_NAME: &str = "ArcWeave Preview";
/// Points per `sketch.brush_3d` call (SolidCraft takes 2 to 500); longer strokes are split,
/// sharing their joint point.
pub const MAX_POINTS_PER_STROKE: usize = 500;
/// Brush strokes per preview. SolidCraft allows a plugin run 256 host calls (commands, log,
/// progress and cancel checks alike), and every stroke is one; the rest of the run (reading
/// the design and the body mesh, deleting the old preview, progress) needs the remainder.
pub const MAX_STROKES: usize = 200;
/// Strokes of one role in one layer closer than this are joined into one (mm).
const JOIN_GAP_MM: f64 = 1.5;
/// Simplification tolerances tried in turn until the preview fits its point budget.
const TOLERANCES_MM: [f64; 3] = [0.01, 0.03, 0.1];

#[derive(Debug, Clone, PartialEq)]
pub struct PreviewOptions {
    /// Point budget for all strokes together.
    pub max_points: usize,
    /// Show only path parts at or above this height (toolpath Z, mm).
    pub z_from_mm: Option<f64>,
    /// Show only path parts at or below this height (toolpath Z, mm).
    pub z_to_mm: Option<f64>,
    pub show_infill: bool,
    pub show_travel: bool,
}

impl Default for PreviewOptions {
    fn default() -> Self {
        Self {
            max_points: 20_000,
            z_from_mm: None,
            z_to_mm: None,
            show_infill: true,
            show_travel: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PreviewStroke {
    pub role: SegmentRole,
    pub color: [u8; 3],
    pub diameter_mm: f64,
    /// Points in design coordinates (toolpath coordinates plus the preview offset).
    pub points: Vec<[f64; 3]>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PreviewPlan {
    pub strokes: Vec<PreviewStroke>,
    /// Points of the toolpath parts selected for the preview, before thinning.
    pub source_points: usize,
    /// Points drawn.
    pub drawn_points: usize,
    /// Simplification tolerance used (mm).
    pub tolerance_mm: f64,
    /// 1 = every layer shown, n = every n-th (0 = none); layers with non-planar paths
    /// are counted apart, see `non_planar_layer_stride`.
    pub layer_stride: usize,
    /// The same for the layers with non-planar paths, which are thinned out last.
    pub non_planar_layer_stride: usize,
    /// Brush strokes before the stroke limit thinned them out (after joining).
    pub source_strokes: usize,
    /// Added to toolpath coordinates to place the preview in the design (mm).
    pub offset_mm: [f64; 3],
}

/// Display colour of a segment role (same palette as the ArcWeave Studio viewer).
pub fn role_color(role: SegmentRole) -> [u8; 3] {
    match role {
        SegmentRole::Bottom => [0xf5, 0x9e, 0x0b],
        SegmentRole::FreeStrand | SegmentRole::Bridge => [0x22, 0xd3, 0xee],
        SegmentRole::NonPlanarWall => [0x34, 0xd3, 0x99],
        SegmentRole::NonPlanarTop => [0xf4, 0x72, 0xb6],
        SegmentRole::Infill => [0x94, 0xa3, 0xb8],
        SegmentRole::Calib => [0xa7, 0x8b, 0xfa],
        SegmentRole::Skirt => [0xe5, 0xe7, 0xeb],
        SegmentRole::Travel => [0xef, 0x44, 0x44],
        _ => [0x60, 0xa5, 0xfa],
    }
}

fn plate_center(machine: &MachineProfile) -> [f64; 2] {
    match (&machine.origin, &machine.build_volume) {
        (Origin::Center, _) => [0.0, 0.0],
        (Origin::FrontLeft, BuildVolume::Box { x_mm, y_mm, .. }) => [x_mm * 0.5, y_mm * 0.5],
        (Origin::FrontLeft, BuildVolume::Cylinder { diameter_mm, .. }) => {
            [diameter_mm * 0.5, diameter_mm * 0.5]
        }
    }
}

/// Offset from toolpath (printer) coordinates to design coordinates.
///
/// Mesh generators centre the body on the plate and set it on Z = 0; the offset undoes that, so
/// the preview lies on the body. Parametric generators build around the plate centre; their
/// preview is centred on the design origin.
pub fn preview_offset(spec: &ProjectSpec, machine: &MachineProfile) -> [f64; 3] {
    let plate = plate_center(machine);
    let mesh = spec.geometry_inputs.iter().flatten().find_map(|g| match g {
        GeometryInput::Mesh {
            positions_mm,
            triangles,
            ..
        } if !triangles.is_empty() => Some(positions_mm),
        _ => None,
    });
    if let Some(positions) = mesh
        && !positions.is_empty()
    {
        let mut min = [f64::INFINITY; 3];
        let mut max = [f64::NEG_INFINITY; 3];
        for p in positions {
            for i in 0..3 {
                min[i] = min[i].min(p[i]);
                max[i] = max[i].max(p[i]);
            }
        }
        // Same placement as the mesh generators: x + dx, y + dy, z - min_z.
        let dx = plate[0] - (min[0] + max[0]) * 0.5;
        let dy = plate[1] - (min[1] + max[1]) * 0.5;
        return [-dx, -dy, min[2]];
    }
    [-plate[0], -plate[1], 0.0]
}

#[derive(Debug, Clone)]
struct RawStroke {
    role: SegmentRole,
    width_sum: f64,
    width_n: usize,
    points: Vec<[f64; 3]>,
}

fn same_point(a: [f64; 3], b: [f64; 3]) -> bool {
    (a[0] - b[0]).abs() < 1e-6 && (a[1] - b[1]).abs() < 1e-6 && (a[2] - b[2]).abs() < 1e-6
}

/// Joins consecutive moves of one role into polylines (toolpath coordinates), each tagged with
/// its layer: the number of layer marks before it (a spiral vase marks every revolution).
fn collect_strokes(ir: &ToolpathIR, opts: &PreviewOptions) -> Vec<(i64, RawStroke)> {
    let mut out: Vec<(i64, RawStroke)> = Vec::new();
    let mut cur: Option<RawStroke> = None;
    let mut pos: Option<[f64; 3]> = None;
    let mut layer = 0_i64;
    for seg in &ir.segments {
        let role = match seg.kind {
            SegmentKind::LayerMark => {
                if let Some(s) = cur.take() {
                    out.push((layer, s));
                }
                layer += 1;
                continue;
            }
            SegmentKind::ToolChange => continue,
            SegmentKind::Travel => SegmentRole::Travel,
            SegmentKind::Extrude | SegmentKind::DwellExtrude => seg.role,
        };
        let shown = match role {
            SegmentRole::Travel => opts.show_travel,
            SegmentRole::Infill => opts.show_infill,
            _ => true,
        };
        let start = pos;
        pos = Some(seg.end_mm);
        let Some(start) = start else { continue };
        if !shown || same_point(start, seg.end_mm) {
            if !shown && let Some(s) = cur.take() {
                out.push((layer, s));
            }
            continue;
        }
        let width = seg.width_mm.unwrap_or(0.0);
        match cur.as_mut() {
            Some(s) if s.role == role && s.points.last().is_some_and(|p| same_point(*p, start)) => {
                s.points.push(seg.end_mm);
                if width > 0.0 {
                    s.width_sum += width;
                    s.width_n += 1;
                }
            }
            _ => {
                if let Some(s) = cur.take() {
                    out.push((layer, s));
                }
                cur = Some(RawStroke {
                    role,
                    width_sum: width.max(0.0),
                    width_n: usize::from(width > 0.0),
                    points: vec![start, seg.end_mm],
                });
            }
        }
    }
    if let Some(s) = cur {
        out.push((layer, s));
    }
    out
}

/// Keeps the runs of each stroke inside the Z window.
fn clip_to_window(strokes: Vec<(i64, RawStroke)>, opts: &PreviewOptions) -> Vec<(i64, RawStroke)> {
    if opts.z_from_mm.is_none() && opts.z_to_mm.is_none() {
        return strokes;
    }
    let lo = opts.z_from_mm.unwrap_or(f64::NEG_INFINITY);
    let hi = opts.z_to_mm.unwrap_or(f64::INFINITY);
    let mut out = Vec::new();
    for (layer, s) in strokes {
        let mut run: Vec<[f64; 3]> = Vec::new();
        for p in s.points.iter().chain(std::iter::once(&[f64::NAN; 3])) {
            if p[2] >= lo - 1e-9 && p[2] <= hi + 1e-9 {
                run.push(*p);
                continue;
            }
            if run.len() >= 2 {
                out.push((
                    layer,
                    RawStroke {
                        points: std::mem::take(&mut run),
                        ..s.clone()
                    },
                ));
            }
            run.clear();
        }
    }
    out
}

fn dist_to_segment(p: [f64; 3], a: [f64; 3], b: [f64; 3]) -> f64 {
    let ab = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let ap = [p[0] - a[0], p[1] - a[1], p[2] - a[2]];
    let len2 = ab[0] * ab[0] + ab[1] * ab[1] + ab[2] * ab[2];
    let t = if len2 > 0.0 {
        ((ap[0] * ab[0] + ap[1] * ab[1] + ap[2] * ab[2]) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let d = [ap[0] - ab[0] * t, ap[1] - ab[1] * t, ap[2] - ab[2] * t];
    (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
}

/// Douglas-Peucker in 3D, without recursion.
pub fn simplify(points: &[[f64; 3]], tolerance: f64) -> Vec<[f64; 3]> {
    if points.len() <= 2 {
        return points.to_vec();
    }
    let mut keep = vec![false; points.len()];
    keep[0] = true;
    keep[points.len() - 1] = true;
    let mut stack = vec![(0usize, points.len() - 1)];
    while let Some((i, j)) = stack.pop() {
        if j <= i + 1 {
            continue;
        }
        let mut best = 0.0;
        let mut best_k = i;
        for k in i + 1..j {
            let d = dist_to_segment(points[k], points[i], points[j]);
            if d > best {
                best = d;
                best_k = k;
            }
        }
        if best > tolerance {
            keep[best_k] = true;
            stack.push((i, best_k));
            stack.push((best_k, j));
        }
    }
    points
        .iter()
        .zip(keep)
        .filter(|(_, k)| *k)
        .map(|(p, _)| *p)
        .collect()
}

/// Builds the strokes to draw for `ir`, in design coordinates.
pub fn build_preview(ir: &ToolpathIR, offset_mm: [f64; 3], opts: &PreviewOptions) -> PreviewPlan {
    let banded = clip_to_window(collect_strokes(ir, opts), opts);
    let source_points: usize = banded.iter().map(|(_, s)| s.points.len()).sum();
    let budget = opts.max_points.max(100);

    let mut tolerance = TOLERANCES_MM[0];
    let mut simplified: Vec<(i64, RawStroke)> = Vec::new();
    for &tol in &TOLERANCES_MM {
        tolerance = tol;
        simplified = banded
            .iter()
            .map(|(b, s)| {
                let mut s2 = s.clone();
                s2.points = simplify(&s.points, tol);
                (*b, s2)
            })
            .collect();
        let total: usize = simplified.iter().map(|(_, s)| s.points.len()).sum();
        if total <= budget {
            break;
        }
    }

    let mut simplified = join_close(simplified);
    let source_strokes: usize = simplified
        .iter()
        .map(|(_, s)| chunk_count(s.points.len()))
        .sum();
    // Layers with non-planar paths are what the preview is for: they get the budget first,
    // the other layers share what is left.
    let mut layer_cost: BTreeMap<i64, (usize, usize, bool)> = BTreeMap::new();
    for (b, st) in &simplified {
        let e = layer_cost.entry(*b).or_default();
        e.0 += st.points.len();
        e.1 += chunk_count(st.points.len());
        e.2 |= is_non_planar(st.role);
    }
    let priority: Vec<(i64, (usize, usize))> = layer_cost
        .iter()
        .filter(|(_, c)| c.2)
        .map(|(b, c)| (*b, (c.0, c.1)))
        .collect();
    let others: Vec<(i64, (usize, usize))> = layer_cost
        .iter()
        .filter(|(_, c)| !c.2)
        .map(|(b, c)| (*b, (c.0, c.1)))
        .collect();
    let (np_stride, np_cost) = fit_stride(&priority, (budget, MAX_STROKES));
    let rest = (
        budget.saturating_sub(np_cost.0),
        MAX_STROKES.saturating_sub(np_cost.1),
    );
    let (layer_stride, _) = fit_stride(&others, rest);
    let mut kept: std::collections::BTreeSet<i64> = std::collections::BTreeSet::new();
    for (list, stride) in [(&priority, np_stride), (&others, layer_stride)] {
        if stride == 0 {
            continue;
        }
        kept.extend(
            list.iter()
                .enumerate()
                .filter(|(i, _)| i % stride == 0)
                .map(|(_, (b, _))| *b),
        );
    }
    simplified.retain(|(b, _)| kept.contains(b));
    // Last resort (a toolpath without layer marks): keep evenly spaced strokes.
    let strokes_now: usize = simplified
        .iter()
        .map(|(_, s)| chunk_count(s.points.len()))
        .sum();
    if strokes_now > MAX_STROKES {
        let step = strokes_now.div_ceil(MAX_STROKES);
        simplified = simplified.into_iter().step_by(step).collect();
        while simplified
            .iter()
            .map(|(_, s)| chunk_count(s.points.len()))
            .sum::<usize>()
            > MAX_STROKES
        {
            simplified.pop();
        }
    }

    let mut strokes = Vec::new();
    let mut drawn = 0usize;
    for (_, s) in simplified {
        let diameter = if s.width_n > 0 {
            (s.width_sum / s.width_n as f64).clamp(0.1, 3.0)
        } else if s.role == SegmentRole::Travel {
            0.1
        } else {
            0.45
        };
        let pts: Vec<[f64; 3]> = s
            .points
            .iter()
            .map(|p| {
                [
                    p[0] + offset_mm[0],
                    p[1] + offset_mm[1],
                    p[2] + offset_mm[2],
                ]
            })
            .collect();
        let mut start = 0;
        while start + 1 < pts.len() {
            let end = (start + MAX_POINTS_PER_STROKE).min(pts.len());
            let chunk = pts[start..end].to_vec();
            drawn += chunk.len();
            strokes.push(PreviewStroke {
                role: s.role,
                color: role_color(s.role),
                diameter_mm: diameter,
                points: chunk,
            });
            start = end - 1;
        }
    }

    // Draw the most important roles last, so they sit on top where strokes coincide.
    strokes.sort_by_key(|s| match s.role {
        SegmentRole::Travel => 0,
        SegmentRole::Infill => 1,
        SegmentRole::NonPlanarTop | SegmentRole::NonPlanarWall => 3,
        _ => 2,
    });

    PreviewPlan {
        strokes,
        source_points,
        drawn_points: drawn,
        tolerance_mm: tolerance,
        layer_stride,
        non_planar_layer_stride: np_stride,
        source_strokes,
        offset_mm,
    }
}

fn is_non_planar(role: SegmentRole) -> bool {
    matches!(role, SegmentRole::NonPlanarTop | SegmentRole::NonPlanarWall)
}

/// Smallest stride n such that every n-th layer of `layers` (cost: points, strokes) fits
/// `limit`; 0 when not even one layer fits. Returns the stride and the cost it keeps.
fn fit_stride(layers: &[(i64, (usize, usize))], limit: (usize, usize)) -> (usize, (usize, usize)) {
    if layers.is_empty() {
        return (1, (0, 0));
    }
    let cost = |stride: usize| {
        layers
            .iter()
            .step_by(stride)
            .fold((0, 0), |(p, n), (_, c)| (p + c.0, n + c.1))
    };
    let mut stride = 1;
    loop {
        let c = cost(stride);
        if c.0 <= limit.0 && c.1 <= limit.1 {
            return (stride, c);
        }
        if stride >= layers.len() {
            return (0, (0, 0));
        }
        let need =
            c.0.div_ceil(limit.0.max(1))
                .max(c.1.div_ceil(limit.1.max(1)))
                .max(2);
        stride = (stride * need).clamp(stride + 1, layers.len());
    }
}

fn chunk_count(points: usize) -> usize {
    if points < 2 {
        0
    } else {
        (points - 1).div_ceil(MAX_POINTS_PER_STROKE - 1)
    }
}

/// Joins consecutive strokes (print order) of one role and layer whose gap is small, such as the
/// lines of an infill zigzag, so the preview needs fewer brush strokes.
fn join_close(strokes: Vec<(i64, RawStroke)>) -> Vec<(i64, RawStroke)> {
    let mut out: Vec<(i64, RawStroke)> = Vec::with_capacity(strokes.len());
    for (b, s) in strokes {
        if let Some((pb, prev)) = out.last_mut()
            && *pb == b
            && prev.role == s.role
            && let (Some(end), Some(start)) = (prev.points.last(), s.points.first())
        {
            let gap = ((end[0] - start[0]).powi(2)
                + (end[1] - start[1]).powi(2)
                + (end[2] - start[2]).powi(2))
            .sqrt();
            if gap <= JOIN_GAP_MM {
                let skip = usize::from(gap < 1e-6);
                prev.points.extend_from_slice(&s.points[skip..]);
                prev.width_sum += s.width_sum;
                prev.width_n += s.width_n;
                continue;
            }
        }
        out.push((b, s));
    }
    out
}

/// Rounds a point to 0.001 mm for a compact command argument.
pub fn round_point(p: [f64; 3]) -> [f64; 3] {
    [
        (p[0] * 1000.0).round() / 1000.0,
        (p[1] * 1000.0).round() / 1000.0,
        (p[2] * 1000.0).round() / 1000.0,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use arcweave_core::model::Segment;

    fn seg(kind: SegmentKind, role: SegmentRole, end: [f64; 3]) -> Segment {
        Segment {
            kind,
            tool_id: 0,
            end_mm: end,
            width_mm: Some(0.45),
            height_mm: Some(0.2),
            speed_mm_s: 30.0,
            dwell_s: None,
            fan_part_pct: None,
            fan_aux_pct: None,
            nozzle_temp_c: None,
            retract: false,
            role,
            flags: vec![],
        }
    }

    fn ir_with(segments: Vec<Segment>) -> ToolpathIR {
        let mut ir: ToolpathIR = serde_json::from_value(serde_json::json!({
            "schema_version": "1",
            "units": serde_json::to_value(arcweave_core::model::IrUnits::default()).unwrap(),
            "tools": [],
            "segments": [],
            "diagnostics": {
                "ok": true,
                "summary": {
                    "segment_count": 0, "estimated_time_s": 0.0, "total_extruded_mm3": 0.0,
                    "total_filament_g": 0.0, "max_volumetric_flow_mm3_s": 0.0,
                    "min_layer_time_s": 0.0,
                    "bounds_mm": {"min": [0.0, 0.0, 0.0], "max": [0.0, 0.0, 0.0]}
                },
                "findings": [],
                "segment_metrics": []
            }
        }))
        .unwrap();
        ir.segments = segments;
        ir
    }

    #[test]
    fn simplify_drops_collinear_points() {
        let pts: Vec<[f64; 3]> = (0..=10).map(|i| [i as f64, 0.0, 0.2]).collect();
        assert_eq!(simplify(&pts, 0.01).len(), 2);
        let bent = vec![[0.0, 0.0, 0.0], [1.0, 1.0, 0.0], [2.0, 0.0, 0.0]];
        assert_eq!(simplify(&bent, 0.01).len(), 3);
    }

    #[test]
    fn strokes_split_on_travel_and_role() {
        use SegmentKind::{Extrude, Travel as Move};
        use SegmentRole::*;
        let ir = ir_with(vec![
            seg(Move, Travel, [0.0, 0.0, 0.2]),
            seg(Extrude, Wall, [10.0, 0.0, 0.2]),
            seg(Extrude, Wall, [10.0, 10.0, 0.2]),
            seg(Extrude, Infill, [0.0, 10.0, 0.2]),
            seg(Move, Travel, [20.0, 20.0, 0.2]),
            seg(Extrude, NonPlanarTop, [25.0, 20.0, 0.5]),
        ]);
        let plan = build_preview(&ir, [0.0; 3], &PreviewOptions::default());
        let roles: Vec<_> = plan.strokes.iter().map(|s| s.role).collect();
        assert_eq!(roles, vec![Infill, Wall, NonPlanarTop]);
        assert_eq!(plan.strokes[1].points.len(), 3);
        assert_eq!(plan.strokes[1].color, role_color(Wall));
        assert!((plan.strokes[1].diameter_mm - 0.45).abs() < 1e-9);
        assert_eq!(plan.layer_stride, 1);

        let no_infill = PreviewOptions {
            show_infill: false,
            show_travel: true,
            ..PreviewOptions::default()
        };
        let plan = build_preview(&ir, [1.0, 2.0, 3.0], &no_infill);
        assert!(plan.strokes.iter().all(|s| s.role != Infill));
        assert!(plan.strokes.iter().any(|s| s.role == Travel));
        let wall = plan.strokes.iter().find(|s| s.role == Wall).unwrap();
        assert_eq!(wall.points[0], [1.0, 2.0, 3.2]);
    }

    #[test]
    fn spiral_respects_budget_and_z_window() {
        use SegmentKind::*;
        let mut segs = vec![seg(Travel, SegmentRole::Travel, [30.0, 0.0, 0.0])];
        let n = 50_000;
        let per_rev = (std::f64::consts::TAU / 0.05) as usize;
        for i in 1..=n {
            if i % per_rev == 0 {
                segs.push(seg(SegmentKind::LayerMark, SegmentRole::Wall, [0.0; 3]));
            }
            let t = i as f64 * 0.05;
            segs.push(seg(
                Extrude,
                SegmentRole::NonPlanarWall,
                [
                    30.0 * t.cos(),
                    30.0 * t.sin(),
                    t * 0.2 / std::f64::consts::TAU,
                ],
            ));
        }
        let ir = ir_with(segs);
        let opts = PreviewOptions {
            max_points: 5000,
            ..PreviewOptions::default()
        };
        let plan = build_preview(&ir, [0.0; 3], &opts);
        assert!(
            plan.drawn_points <= 5000 + plan.strokes.len(),
            "{}",
            plan.drawn_points
        );
        assert!(
            plan.strokes
                .iter()
                .all(|s| s.points.len() <= MAX_POINTS_PER_STROKE)
        );
        assert!(plan.layer_stride > 1 || plan.tolerance_mm > 0.01);

        let window = PreviewOptions {
            z_from_mm: Some(5.0),
            z_to_mm: Some(6.0),
            ..PreviewOptions::default()
        };
        let plan = build_preview(&ir, [0.0; 3], &window);
        assert!(!plan.strokes.is_empty());
        for s in &plan.strokes {
            for p in &s.points {
                assert!(p[2] >= 5.0 - 1e-9 && p[2] <= 6.0 + 1e-9);
            }
        }
    }

    #[test]
    fn many_short_strokes_fit_the_host_call_limit() {
        use SegmentKind::{Extrude, Travel as Move};
        let mut segs = Vec::new();
        // 200 layers with 20 islands each: 4000 separate strokes, far apart.
        for layer in 0..200 {
            let z = 0.2 * (layer + 1) as f64;
            segs.push(seg(
                SegmentKind::LayerMark,
                SegmentRole::Wall,
                [0.0, 0.0, z],
            ));
            for i in 0..20 {
                let x = i as f64 * 10.0;
                segs.push(seg(Move, SegmentRole::Travel, [x, 0.0, z]));
                segs.push(seg(Extrude, SegmentRole::Wall, [x + 5.0, 0.0, z]));
                segs.push(seg(Extrude, SegmentRole::Wall, [x + 5.0, 5.0, z]));
            }
        }
        let plan = build_preview(&ir_with(segs), [0.0; 3], &PreviewOptions::default());
        assert!(plan.strokes.len() <= MAX_STROKES, "{}", plan.strokes.len());
        assert!(plan.layer_stride > 1);
        assert!(!plan.strokes.is_empty());

        // Close islands (gap 1 mm) are joined instead of thinned out.
        let mut segs = Vec::new();
        for i in 0..100 {
            let x = i as f64 * 6.0;
            segs.push(seg(Move, SegmentRole::Travel, [x, 0.0, 0.2]));
            segs.push(seg(Extrude, SegmentRole::Infill, [x + 5.0, 0.0, 0.2]));
        }
        let plan = build_preview(&ir_with(segs), [0.0; 3], &PreviewOptions::default());
        assert_eq!(plan.strokes.len(), 1);
        assert_eq!(plan.layer_stride, 1);
    }

    #[test]
    fn non_planar_layers_are_kept_first() {
        use SegmentKind::{Extrude, Travel as Move};
        let mut segs = Vec::new();
        for layer in 0..300 {
            let z = 0.2 * (layer + 1) as f64;
            let role = if layer >= 297 {
                SegmentRole::NonPlanarTop
            } else {
                SegmentRole::Wall
            };
            segs.push(seg(SegmentKind::LayerMark, role, [0.0, 0.0, z]));
            for i in 0..3 {
                let x = i as f64 * 10.0;
                segs.push(seg(Move, SegmentRole::Travel, [x, 0.0, z]));
                segs.push(seg(Extrude, role, [x + 5.0, 0.0, z]));
            }
        }
        let plan = build_preview(&ir_with(segs), [0.0; 3], &PreviewOptions::default());
        let np = plan
            .strokes
            .iter()
            .filter(|s| s.role == SegmentRole::NonPlanarTop)
            .count();
        assert_eq!(np, 9);
        assert_eq!(plan.non_planar_layer_stride, 1);
        assert!(plan.layer_stride > 1);
        assert!(plan.strokes.len() <= MAX_STROKES);
    }
}
