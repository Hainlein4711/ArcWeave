use std::f64::consts::TAU;

use arcweave_core::model::{SegmentKind, ToolpathIR};

use crate::error::FormatError;

#[derive(Debug, Clone, Copy)]
pub struct MeshExportOptions {
    pub radial_sides: usize,
}

impl Default for MeshExportOptions {
    fn default() -> Self {
        Self { radial_sides: 8 }
    }
}

/// Exports `ToolpathIR` extruded strands as a 3D mesh for CAD inspection or preview.
pub trait MeshExporter: Send + Sync {
    fn export_mesh(
        &self,
        toolpath: &ToolpathIR,
        options: &MeshExportOptions,
    ) -> Result<Vec<u8>, FormatError>;
}

/// 80-byte label plus the triangle count.
const HEADER_LEN: usize = 84;
/// Normal, three corners and the attribute field of one binary STL triangle.
const TRIANGLE_LEN: usize = 50;

pub struct StlMeshExporter;

impl MeshExporter for StlMeshExporter {
    fn export_mesh(
        &self,
        toolpath: &ToolpathIR,
        options: &MeshExportOptions,
    ) -> Result<Vec<u8>, FormatError> {
        let sides = options.radial_sides.clamp(4, 24);
        // Triangles go straight into the file, sized once for every extrusion. Collecting them
        // first needs about twice the memory, too much for the limit of the SolidCraft plugin.
        let extrusions = toolpath
            .segments
            .iter()
            .filter(|s| s.kind == SegmentKind::Extrude)
            .count();
        let mut out = Vec::with_capacity(HEADER_LEN + extrusions * sides * 2 * TRIANGLE_LEN);
        let label = b"ArcWeave Binary STL Strand Export";
        out.extend_from_slice(label);
        // Rest of the header and the triangle count, which is filled in at the end.
        out.resize(HEADER_LEN, 0);

        let mut cur_pos = [0.0_f64; 3];

        for (idx, seg) in toolpath.segments.iter().enumerate() {
            match seg.kind {
                SegmentKind::LayerMark | SegmentKind::ToolChange | SegmentKind::DwellExtrude => {
                    continue;
                }
                SegmentKind::Travel => {
                    cur_pos = seg.end_mm;
                    continue;
                }
                SegmentKind::Extrude => {
                    if idx == 0 {
                        cur_pos = seg.end_mm;
                        continue;
                    }
                    let rx = (seg.width_mm.unwrap_or(0.5) * 0.5).max(0.05);
                    let rz = (seg.height_mm.unwrap_or(0.2) * 0.5).max(0.05);
                    append_tube_segment(&mut out, cur_pos, seg.end_mm, rx, rz, sides);
                    cur_pos = seg.end_mm;
                }
            }
        }

        let count_u32 = u32::try_from((out.len() - HEADER_LEN) / TRIANGLE_LEN)
            .map_err(|_| FormatError::Serialization("triangle count exceeds u32".into()))?;
        out[HEADER_LEN - 4..HEADER_LEN].copy_from_slice(&count_u32.to_le_bytes());

        Ok(out)
    }
}

fn append_tube_segment(
    out: &mut Vec<u8>,
    start: [f64; 3],
    end: [f64; 3],
    rx: f64,
    rz: f64,
    sides: usize,
) {
    let dir = [end[0] - start[0], end[1] - start[1], end[2] - start[2]];
    let len = (dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2]).sqrt();
    if len < 1e-5 {
        return;
    }
    let fwd = [dir[0] / len, dir[1] / len, dir[2] / len];
    let ref_up = if fwd[2].abs() < 0.9 {
        [0.0, 0.0, 1.0]
    } else {
        [1.0, 0.0, 0.0]
    };
    let right = normalize(cross(fwd, ref_up));
    let up = normalize(cross(right, fwd));

    let ring = |center: [f64; 3]| -> Vec<[f32; 3]> {
        (0..sides)
            .map(|i| {
                let a = (i as f64 / sides as f64) * TAU;
                let ca = a.cos() * rx;
                let sa = a.sin() * rz;
                [
                    (center[0] + right[0] * ca + up[0] * sa) as f32,
                    (center[1] + right[1] * ca + up[1] * sa) as f32,
                    (center[2] + right[2] * ca + up[2] * sa) as f32,
                ]
            })
            .collect()
    };

    let r0 = ring(start);
    let r1 = ring(end);

    for i in 0..sides {
        let j = (i + 1) % sides;
        append_triangle(out, [r0[i], r0[j], r1[j]]);
        append_triangle(out, [r0[i], r1[j], r1[i]]);
    }
}

fn append_triangle(out: &mut Vec<u8>, tri: [[f32; 3]; 3]) {
    let normal = compute_normal(tri[0], tri[1], tri[2]);
    for v in normal.into_iter().chain(tri.into_iter().flatten()) {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out.extend_from_slice(&0_u16.to_le_bytes());
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn normalize(v: [f64; 3]) -> [f64; 3] {
    let m = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-9);
    [v[0] / m, v[1] / m, v[2] / m]
}

fn compute_normal(a: [f32; 3], b: [f32; 3], c: [f32; 3]) -> [f32; 3] {
    let u = [(b[0] - a[0]) as f64, (b[1] - a[1]) as f64, (b[2] - a[2]) as f64];
    let v = [(c[0] - a[0]) as f64, (c[1] - a[1]) as f64, (c[2] - a[2]) as f64];
    let n = normalize(cross(u, v));
    [n[0] as f32, n[1] as f32, n[2] as f32]
}
