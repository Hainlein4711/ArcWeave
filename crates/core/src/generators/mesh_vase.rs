//! Spiral vase from an arbitrary closed body mesh (Etappe 1).
//!
//! The mesh is cut planar once per turn; consecutive outer contours are resampled by arc length
//! from a stable seam and blended into one continuous spiral wall, optionally modulated by a
//! smooth non-planar Z wave. Holes and secondary islands are ignored (vase mode prints the outer
//! skin only) and reported as findings.

use std::f64::consts::TAU;

use crate::error::CoreError;
use crate::generators::nonplanar_vase::{
    bool_field, build_tool_table, empty_ir_with_tools, float_field, get_bool, get_f64, get_u32,
    int_field, plate_center, smoothstep,
};
use crate::mesh::{Contour, TriMesh};
use crate::model::{
    DiagnosticFinding, GeometryInput, MachineProfile, MaterialProfile, ProjectSpec, Segment,
    SegmentKind, SegmentRole, Severity, ToolpathIR,
};
use crate::traits::{GeneratorMetadata, ParameterSchema, PathGenerator};

/// Upper bound for generated wall points before the resampling spacing is coarsened.
const TARGET_MAX_POINTS: f64 = 200_000.0;

pub struct MeshVaseGenerator;

impl PathGenerator for MeshVaseGenerator {
    fn id(&self) -> &'static str {
        "mesh-vase"
    }

    fn metadata(&self) -> GeneratorMetadata {
        GeneratorMetadata {
            id: self.id().to_string(),
            name: "Mesh Spiral Vase".to_string(),
            description: "Continuous spiral wall following the outer surface of a CAD body mesh, with optional solid base and smooth non-planar Z modulation.".to_string(),
            category: "CAD Bodies".to_string(),
        }
    }

    fn parameter_schema(&self) -> ParameterSchema {
        ParameterSchema {
            fields: vec![
                float_field(
                    "layer_height_mm",
                    "Layer Height",
                    Some("mm"),
                    "Extrusion",
                    "Spiral pitch per turn.",
                    0.08,
                    0.8,
                    0.02,
                    0.24,
                ),
                float_field(
                    "line_width_mm",
                    "Line Width",
                    Some("mm"),
                    "Extrusion",
                    "Extruded wall thickness; the bead is placed half a width inside the body surface.",
                    0.25,
                    2.0,
                    0.05,
                    0.6,
                ),
                float_field(
                    "speed_mm_s",
                    "Print Speed",
                    Some("mm/s"),
                    "Motion",
                    "Target tangential print speed.",
                    5.0,
                    300.0,
                    1.0,
                    45.0,
                ),
                brim_field(),
                int_field(
                    "bottom_layers",
                    "Solid Bottom Layers",
                    "Base",
                    "Spiral-filled bottom layers (0 = open). Needs a bottom outline that is star-shaped around its centre.",
                    0,
                    10,
                    2,
                ),
                float_field(
                    "nonplanar_start_z_mm",
                    "Non-Planar Start Z",
                    Some("mm"),
                    "Non-Planar",
                    "Planar wall up to this height before the wave ramps in.",
                    0.0,
                    300.0,
                    1.0,
                    0.0,
                ),
                float_field(
                    "wave_amplitude_mm",
                    "Non-Planar Wave Amplitude",
                    Some("mm"),
                    "Non-Planar",
                    "Peak Z modulation (0 = planar spiral).",
                    0.0,
                    12.0,
                    0.1,
                    0.0,
                ),
                int_field(
                    "wave_count",
                    "Waves per Turn",
                    "Non-Planar",
                    "Full Z wave cycles along one turn.",
                    1,
                    24,
                    6,
                ),
                float_field(
                    "twist_deg",
                    "Wave Twist",
                    Some("deg"),
                    "Non-Planar",
                    "Phase shift of the wave from bottom to top.",
                    -720.0,
                    720.0,
                    5.0,
                    0.0,
                ),
                bool_field(
                    "flat_top_rim",
                    "Flat Top Rim",
                    "Non-Planar",
                    "Fade the wave out towards the top edge.",
                    true,
                ),
                float_field(
                    "point_spacing_mm",
                    "Point Spacing",
                    Some("mm"),
                    "Quality",
                    "Target distance between path points along the wall.",
                    0.2,
                    5.0,
                    0.1,
                    0.8,
                ),
            ],
        }
    }

    fn generate(
        &self,
        spec: &ProjectSpec,
        machine: &MachineProfile,
        materials: &[MaterialProfile],
    ) -> Result<ToolpathIR, CoreError> {
        let assign = spec.tool_assignments.first().ok_or_else(|| {
            CoreError::InvalidSpec("at least one tool assignment is required".into())
        })?;
        let ext = machine
            .extruders
            .iter()
            .find(|e| e.tool_id == assign.tool_id)
            .ok_or(CoreError::UnknownTool(assign.tool_id))?;
        let mat = materials
            .iter()
            .find(|m| m.id == assign.material_profile_id)
            .ok_or_else(|| CoreError::MissingMaterial(assign.material_profile_id.clone()))?;

        let p = &spec.params;
        let h = get_f64(
            p,
            "layer_height_mm",
            (ext.nozzle_diameter_mm * 0.6).clamp(0.12, 0.5),
            0.05,
            1.5,
        )?;
        let w = get_f64(
            p,
            "line_width_mm",
            (ext.nozzle_diameter_mm * 1.25).clamp(0.3, 2.5),
            0.15,
            3.0,
        )?;
        let speed = get_f64(p, "speed_mm_s", 45.0, 2.0, 400.0)?;
        let mut bottom_layers = get_u32(p, "bottom_layers", 2, 0, 20)?;
        let np_start_z = get_f64(p, "nonplanar_start_z_mm", 0.0, 0.0, 1000.0)?;
        let wave_amp = get_f64(p, "wave_amplitude_mm", 0.0, 0.0, 20.0)?;
        let wave_count = get_u32(p, "wave_count", 6, 1, 64)?;
        let twist = get_f64(p, "twist_deg", 0.0, -3600.0, 3600.0)?.to_radians();
        let flat_top = get_bool(p, "flat_top_rim", true)?;
        let mut spacing = get_f64(p, "point_spacing_mm", 0.8, 0.1, 10.0)?;

        let mesh = placed_mesh(spec, plate_center(machine))?;
        let top = mesh.bounds().1[2];
        let mut findings = Vec::new();

        // Wall turns: turn j runs from z_j to z_j + h, its contour sampled at mid-bead height.
        let start_wall_z = (bottom_layers as f64 + 1.0) * h;
        if start_wall_z + h > top {
            return Err(CoreError::InvalidSpec(format!(
                "body is {top:.2} mm tall, too low for {bottom_layers} bottom layers at {h} mm"
            )));
        }
        let mut outlines = Vec::new();
        let mut islands_seen = false;
        let mut holes_seen = false;
        let mut z = start_wall_z;
        while z <= top + 1e-9 {
            let sec = mesh.section_at(z - h * 0.5)?;
            let (outer, islands, holes) = pick_outer(sec.contours);
            islands_seen |= islands;
            holes_seen |= holes;
            let Some(outer) = outer else { break };
            outlines.push(inset(&outer.points_mm, w * 0.5));
            z += h;
        }
        if outlines.len() < 2 {
            return Err(CoreError::InvalidSpec(
                "body mesh gives fewer than two wall turns".into(),
            ));
        }
        // Flat overhangs (surface closer than 30 deg to horizontal) cannot be printed as a single
        // wall; estimate per turn from the change of the area-equivalent radius.
        let r_eq = |o: &[[f64; 3]]| (polygon_area(o).abs() / std::f64::consts::PI).sqrt();
        let max_step = h * 60f64.to_radians().tan();
        if let Some(j) = (1..outlines.len())
            .find(|&j| (r_eq(&outlines[j]) - r_eq(&outlines[j - 1])).abs() > max_step)
        {
            findings.push(finding(
                Severity::Warning,
                "mesh_flat_overhang",
                &format!(
                    "The body surface is flatter than 30 deg to horizontal from about Z = {:.1} mm; the wall will sag there.",
                    start_wall_z + j as f64 * h
                ),
            ));
        }
        if islands_seen {
            findings.push(finding(
                Severity::Warning,
                "mesh_islands_ignored",
                "Some layers have several separate outlines; only the largest is printed.",
            ));
        }
        if holes_seen {
            findings.push(finding(
                Severity::Info,
                "mesh_holes_ignored",
                "Inner openings of the body are not printed in vase mode.",
            ));
        }

        let total_len: f64 = outlines.iter().map(|o| perimeter(o)).sum();
        if total_len / spacing > TARGET_MAX_POINTS {
            spacing = total_len / TARGET_MAX_POINTS;
            findings.push(finding(
                Severity::Info,
                "mesh_spacing_coarsened",
                &format!(
                    "Point spacing raised to {spacing:.2} mm to stay within the segment budget."
                ),
            ));
        }

        // Bottom outline (mid-height of the first layer).
        let bottom_outline = if bottom_layers > 0 {
            let sec = mesh.section_at(h * 0.5)?;
            let (outer, _, _) = pick_outer(sec.contours);
            let outline = outer.map(|c| inset(&c.points_mm, w * 0.5));
            match outline {
                Some(o) if is_star_shaped(&o, centroid(&o)) => Some(o),
                _ => {
                    findings.push(finding(Severity::Warning, "mesh_bottom_skipped", "The bottom outline is not star-shaped around its centre; solid bottom layers were left out."));
                    bottom_layers = 0;
                    None
                }
            }
        } else {
            None
        };

        let temp = mat.nozzle_temp_c + assign.temp_offset_c;
        let fan_max = mat.cooling.max_fan_pct;
        let fan_off_layers = mat.cooling.first_layers_fan_off;
        let aux = mat.cooling.aux_fan_pct;
        let tool = assign.tool_id;
        let brim_width = get_f64(p, "brim_width_mm", 0.0, 0.0, 50.0)?;
        let mut segs = brim(&mesh, brim_width, w, h, (speed * 0.5).max(10.0), aux, temp, tool)?;

        // 1. Solid bottom: spiral from the outline towards the centre, by scaling about the centroid.
        if let Some(outline) = bottom_outline.as_ref() {
            let c = centroid(outline);
            let (pts, _) = resample(outline, spacing);
            let r_eq = (polygon_area(outline).abs() / std::f64::consts::PI).sqrt();
            let rings = (r_eq / w).max(1.0);
            let steps = (rings * pts.len() as f64).ceil() as usize;
            for layer in 0..bottom_layers {
                let z = (layer as f64 + 1.0) * h;
                let fan = if layer < fan_off_layers { 0.0 } else { fan_max };
                let first = [pts[0][0], pts[0][1], z];
                if layer == 0 {
                    segs.push(travel(tool, first, temp));
                } else {
                    segs.push(layer_mark(tool, first, SegmentRole::Bottom));
                    segs.push(travel(tool, first, temp));
                }
                for s in 1..=steps {
                    let f = s as f64 / steps as f64;
                    let along = (f * rings).fract();
                    let q = sample(&pts, along);
                    let scale = 1.0 - f;
                    let x = c[0] + (q[0] - c[0]) * scale;
                    let y = c[1] + (q[1] - c[1]) * scale;
                    segs.push(extrude(
                        tool,
                        [x, y, z],
                        (ext.nozzle_diameter_mm * 1.2).max(0.35),
                        h,
                        (speed * 0.7).max(10.0),
                        fan,
                        aux,
                        temp,
                        SegmentRole::Bottom,
                    ));
                }
            }
        }

        // 2. Continuous spiral wall.
        let turns = outlines.len() - 1;
        let resampled: Vec<Vec<[f64; 3]>> =
            outlines.iter().map(|o| resample(o, spacing).0).collect();
        let wall_height = turns as f64 * h;
        let ramp_start = start_wall_z.max(np_start_z);
        let ramp_zone = (wall_height * 0.15).clamp(2.0, 12.0);
        let mut started = false;
        for j in 0..turns {
            let a = &resampled[j];
            let b = &resampled[j + 1];
            let n = a.len().max(b.len());
            let abs_layer = bottom_layers + j as u32;
            let fan = if abs_layer < fan_off_layers {
                0.0
            } else {
                fan_max
            };
            for k in 0..n {
                let t = k as f64 / n as f64;
                let pa = sample(a, t);
                let pb = sample(b, t);
                let x = pa[0] + (pb[0] - pa[0]) * t;
                let y = pa[1] + (pb[1] - pa[1]) * t;
                let z_nom = start_wall_z + (j as f64 + t) * h;
                let u = (z_nom - start_wall_z) / wall_height;
                let ramp_in = if z_nom <= ramp_start {
                    0.0
                } else {
                    ((z_nom - ramp_start) / ramp_zone).clamp(0.0, 1.0)
                };
                let ramp_out = if flat_top {
                    ((1.0 - u) / 0.10).clamp(0.0, 1.0)
                } else {
                    1.0
                };
                let env = smoothstep(ramp_in) * smoothstep(ramp_out);
                let phase = t * TAU * wave_count as f64 - u * twist;
                let zz = (z_nom + wave_amp * env * phase.sin()).max(h * 0.5);
                let pos = [x, y, zz];
                if !started {
                    if bottom_layers > 0 {
                        segs.push(layer_mark(tool, pos, SegmentRole::Wall));
                    }
                    segs.push(travel(tool, pos, temp));
                    started = true;
                    continue;
                }
                if k == 0 {
                    segs.push(layer_mark(tool, pos, SegmentRole::NonPlanarWall));
                }
                let role = if wave_amp > 0.01 && env > 0.01 {
                    SegmentRole::NonPlanarWall
                } else {
                    SegmentRole::Wall
                };
                segs.push(extrude(tool, pos, w, h, speed, fan, aux, temp, role));
            }
        }
        // Close the last turn on the top outline.
        let last = sample(&resampled[turns], 0.0);
        let fan = fan_max;
        segs.push(extrude(
            tool,
            [last[0], last[1], start_wall_z + wall_height],
            w,
            h,
            speed,
            fan,
            aux,
            temp,
            SegmentRole::Wall,
        ));

        let mut ir = empty_ir_with_tools(build_tool_table(machine, spec), segs);
        ir.diagnostics.findings = findings;
        Ok(ir)
    }
}

/// The body mesh from the spec, moved so it stands on Z = 0 centred on the plate.
pub(crate) fn placed_mesh(spec: &ProjectSpec, plate: [f64; 2]) -> Result<TriMesh, CoreError> {
    let input = spec.geometry_inputs.iter().flatten().find_map(|g| match g {
        GeometryInput::Mesh {
            positions_mm,
            triangles,
            ..
        } if !triangles.is_empty() => Some((positions_mm, triangles)),
        _ => None,
    });
    let Some((positions, triangles)) = input else {
        return Err(CoreError::InvalidSpec(
            "mesh-vase needs a body mesh (geometry_inputs entry of kind 'mesh' with triangles)"
                .into(),
        ));
    };
    let mut mesh = TriMesh {
        positions: positions.clone(),
        triangles: triangles.clone(),
    };
    mesh.validate()?;
    let (min, max) = mesh.bounds();
    let dx = plate[0] - (min[0] + max[0]) * 0.5;
    let dy = plate[1] - (min[1] + max[1]) * 0.5;
    for p in &mut mesh.positions {
        p[0] += dx;
        p[1] += dy;
        p[2] -= min[2];
    }
    Ok(mesh)
}

/// Largest outer contour, plus whether other outer contours or holes were present.
fn pick_outer(contours: Vec<Contour>) -> (Option<Contour>, bool, bool) {
    let holes = contours.iter().any(|c| c.signed_area_mm2() < 0.0);
    let mut outers: Vec<Contour> = contours
        .into_iter()
        .filter(|c| c.signed_area_mm2() > 0.0)
        .collect();
    let islands = outers.len() > 1;
    outers.sort_by(|a, b| b.signed_area_mm2().total_cmp(&a.signed_area_mm2()));
    (outers.into_iter().next(), islands, holes)
}

/// Drops points that lie on the straight line between their neighbours (within 1 µm).
fn drop_collinear(pts: &[[f64; 3]]) -> Vec<[f64; 3]> {
    let mut out: Vec<[f64; 3]> = pts.to_vec();
    let mut i = 0;
    while out.len() > 3 && i < out.len() {
        let n = out.len();
        let (a, b, c) = (out[(i + n - 1) % n], out[i], out[(i + 1) % n]);
        let (ex, ey) = (c[0] - a[0], c[1] - a[1]);
        let len = (ex * ex + ey * ey).sqrt();
        let dist = if len < 1e-12 {
            0.0
        } else {
            ((b[0] - a[0]) * ey - (b[1] - a[1]) * ex).abs() / len
        };
        let between = (b[0] - a[0]) * ex + (b[1] - a[1]) * ey >= 0.0
            && (c[0] - b[0]) * ex + (c[1] - b[1]) * ey >= 0.0;
        if dist < 1e-3 && between {
            out.remove(i);
        } else {
            i += 1;
        }
    }
    out
}

/// Moves each point of a CCW outline `d` mm inwards along its averaged vertex normal and drops
/// points that would then step backwards (features narrower than the offset).
fn inset(pts: &[[f64; 3]], d: f64) -> Vec<[f64; 3]> {
    let pts = drop_collinear(pts);
    let n = pts.len();
    let moved: Vec<[f64; 3]> = (0..n)
        .map(|i| {
            let prev = pts[(i + n - 1) % n];
            let next = pts[(i + 1) % n];
            let cur = pts[i];
            let left = |a: [f64; 3], b: [f64; 3]| {
                let (ex, ey) = (b[0] - a[0], b[1] - a[1]);
                let l = (ex * ex + ey * ey).sqrt().max(1e-12);
                [-ey / l, ex / l]
            };
            let n1 = left(prev, cur);
            let n2 = left(cur, next);
            let (mut nx, mut ny) = (n1[0] + n2[0], n1[1] + n2[1]);
            let l = (nx * nx + ny * ny).sqrt();
            if l < 1e-9 {
                return cur;
            }
            nx /= l;
            ny /= l;
            // Keep the wall distance at corners (miter), limited to 2x.
            let cos_half = (nx * n1[0] + ny * n1[1]).max(0.5);
            let s = d / cos_half;
            [cur[0] + nx * s, cur[1] + ny * s, cur[2]]
        })
        .collect();
    let mut out: Vec<[f64; 3]> = Vec::with_capacity(n);
    for i in 0..n {
        if let Some(&last) = out.last() {
            let (oi, oj) = (pts[(i + n - 1) % n], pts[i]);
            let dot = (moved[i][0] - last[0]) * (oj[0] - oi[0])
                + (moved[i][1] - last[1]) * (oj[1] - oi[1]);
            if dot <= 0.0 {
                continue;
            }
        }
        out.push(moved[i]);
    }
    if out.len() < 3 { moved } else { out }
}

/// Rotates a CCW outline to start where the ray from its centroid in +X leaves it.
fn seam_rotated(pts: &[[f64; 3]]) -> Vec<[f64; 3]> {
    let c = centroid(pts);
    let n = pts.len();
    let mut best: Option<(f64, usize, [f64; 3])> = None;
    for i in 0..n {
        let a = pts[i];
        let b = pts[(i + 1) % n];
        if (a[1] - c[1]) * (b[1] - c[1]) > 0.0 || (a[1] - b[1]).abs() < 1e-12 {
            continue;
        }
        let t = (c[1] - a[1]) / (b[1] - a[1]);
        if !(0.0..1.0).contains(&t) {
            continue;
        }
        let x = a[0] + (b[0] - a[0]) * t;
        if x > c[0] && best.is_none_or(|(bx, _, _)| x > bx) {
            best = Some((x, i, [x, c[1], a[2]]));
        }
    }
    let Some((_, i, p)) = best else {
        return pts.to_vec();
    };
    let mut out = Vec::with_capacity(n + 1);
    out.push(p);
    for k in 1..=n {
        out.push(pts[(i + k) % n]);
    }
    out
}

/// Resamples an outline from its seam by arc length into points about `spacing` apart.
fn resample(pts: &[[f64; 3]], spacing: f64) -> (Vec<[f64; 3]>, f64) {
    let ring = seam_rotated(pts);
    let per = perimeter(&ring);
    let n = ((per / spacing).ceil() as usize).max(8);
    let mut out = Vec::with_capacity(n);
    let mut cum = vec![0.0];
    for i in 0..ring.len() {
        let a = ring[i];
        let b = ring[(i + 1) % ring.len()];
        cum.push(cum[i] + ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt());
    }
    let mut seg = 0;
    for k in 0..n {
        let target = per * k as f64 / n as f64;
        while seg + 1 < ring.len() && cum[seg + 1] < target {
            seg += 1;
        }
        let a = ring[seg];
        let b = ring[(seg + 1) % ring.len()];
        let len = (cum[seg + 1] - cum[seg]).max(1e-12);
        let t = ((target - cum[seg]) / len).clamp(0.0, 1.0);
        out.push([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2]]);
    }
    (out, per)
}

/// Point at fraction `t` (0..1) of an evenly resampled closed outline.
fn sample(pts: &[[f64; 3]], t: f64) -> [f64; 3] {
    let n = pts.len();
    let f = t.rem_euclid(1.0) * n as f64;
    let i = (f.floor() as usize) % n;
    let r = f - f.floor();
    let a = pts[i];
    let b = pts[(i + 1) % n];
    [a[0] + (b[0] - a[0]) * r, a[1] + (b[1] - a[1]) * r, a[2]]
}

fn perimeter(pts: &[[f64; 3]]) -> f64 {
    let n = pts.len();
    (0..n)
        .map(|i| {
            let (a, b) = (pts[i], pts[(i + 1) % n]);
            ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt()
        })
        .sum()
}

fn polygon_area(pts: &[[f64; 3]]) -> f64 {
    let n = pts.len();
    0.5 * (0..n)
        .map(|i| pts[i][0] * pts[(i + 1) % n][1] - pts[(i + 1) % n][0] * pts[i][1])
        .sum::<f64>()
}

/// Area centroid of a closed outline.
fn centroid(pts: &[[f64; 3]]) -> [f64; 2] {
    let n = pts.len();
    let (mut cx, mut cy, mut a2) = (0.0, 0.0, 0.0);
    for i in 0..n {
        let (p, q) = (pts[i], pts[(i + 1) % n]);
        let cr = p[0] * q[1] - q[0] * p[1];
        a2 += cr;
        cx += (p[0] + q[0]) * cr;
        cy += (p[1] + q[1]) * cr;
    }
    if a2.abs() < 1e-12 {
        let k = n as f64;
        return [
            pts.iter().map(|p| p[0]).sum::<f64>() / k,
            pts.iter().map(|p| p[1]).sum::<f64>() / k,
        ];
    }
    [cx / (3.0 * a2), cy / (3.0 * a2)]
}

/// True when every edge of a CCW outline turns counter-clockwise as seen from `c`.
fn is_star_shaped(pts: &[[f64; 3]], c: [f64; 2]) -> bool {
    let n = pts.len();
    (0..n).all(|i| {
        let (a, b) = (pts[i], pts[(i + 1) % n]);
        (a[0] - c[0]) * (b[1] - c[1]) - (b[0] - c[0]) * (a[1] - c[1]) > -1e-9
    })
}

/// Form field shared by the mesh generators.
pub(crate) fn brim_field() -> crate::traits::ParameterField {
    float_field(
        "brim_width_mm",
        "Brim Width",
        Some("mm"),
        "Adhesion",
        "Rings around the first layer for bed adhesion (0 = no brim).",
        0.0,
        20.0,
        0.5,
        0.0,
    )
}

/// Brim around the body's first layer: concentric rings of width `w`, printed outside-in so
/// the nozzle ends next to the part. Holes of the footprint get no rings.
#[allow(clippy::too_many_arguments)]
pub(crate) fn brim(
    mesh: &TriMesh,
    width_mm: f64,
    w: f64,
    h: f64,
    speed: f64,
    aux: f64,
    temp: f64,
    tool: u8,
) -> Result<Vec<Segment>, CoreError> {
    let mut segs = Vec::new();
    if width_mm <= 1e-6 {
        return Ok(segs);
    }
    let section = mesh.section_at(h * 0.5)?;
    let contours: Vec<crate::geom2d::Path> = section
        .contours
        .iter()
        .map(|c| c.points_mm.iter().map(|q| [q[0], q[1]]).collect())
        .collect();
    let outer: crate::geom2d::Region = crate::geom2d::region_from_contours(&contours)
        .into_iter()
        .map(|s| vec![s[0].clone()])
        .collect();
    if outer.is_empty() {
        return Ok(segs);
    }
    let pitch = w - h * (1.0 - std::f64::consts::FRAC_PI_4);
    let rings = (width_mm / pitch).ceil().max(1.0) as usize;
    let z = h;
    for i in (0..rings).rev() {
        let ring = crate::geom2d::offset_round(&outer, w * 0.5 + pitch * i as f64);
        for c in ring.iter().flatten() {
            if c.len() < 3 {
                continue;
            }
            segs.push(travel(tool, [c[0][0], c[0][1], z], temp));
            for q in c[1..].iter().chain(std::iter::once(&c[0])) {
                segs.push(extrude(tool, [q[0], q[1], z], w, h, speed, 0.0, aux, temp, SegmentRole::Skirt));
            }
        }
    }
    Ok(segs)
}

pub(crate) fn finding(severity: Severity, code: &str, message: &str) -> DiagnosticFinding {
    DiagnosticFinding {
        severity,
        code: code.to_string(),
        message: message.to_string(),
        segment_index: None,
    }
}

pub(crate) fn travel(tool: u8, end: [f64; 3], temp: f64) -> Segment {
    Segment {
        kind: SegmentKind::Travel,
        tool_id: tool,
        end_mm: end,
        width_mm: None,
        height_mm: None,
        speed_mm_s: 120.0,
        dwell_s: None,
        fan_part_pct: None,
        fan_aux_pct: None,
        nozzle_temp_c: Some(temp),
        retract: false,
        role: SegmentRole::Travel,
        flags: Vec::new(),
    }
}

pub(crate) fn layer_mark(tool: u8, end: [f64; 3], role: SegmentRole) -> Segment {
    Segment {
        kind: SegmentKind::LayerMark,
        tool_id: tool,
        end_mm: end,
        width_mm: None,
        height_mm: None,
        speed_mm_s: 0.0,
        dwell_s: None,
        fan_part_pct: None,
        fan_aux_pct: None,
        nozzle_temp_c: None,
        retract: false,
        role,
        flags: Vec::new(),
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn extrude(
    tool: u8,
    end: [f64; 3],
    w: f64,
    h: f64,
    speed: f64,
    fan: f64,
    aux: f64,
    temp: f64,
    role: SegmentRole,
) -> Segment {
    Segment {
        kind: SegmentKind::Extrude,
        tool_id: tool,
        end_mm: end,
        width_mm: Some(w),
        height_mm: Some(h),
        speed_mm_s: speed,
        dwell_s: None,
        fan_part_pct: Some(fan),
        fan_aux_pct: Some(aux),
        nozzle_temp_c: Some(temp),
        retract: false,
        role,
        flags: Vec::new(),
    }
}
