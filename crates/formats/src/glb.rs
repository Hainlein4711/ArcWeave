use std::f64::consts::TAU;

use arcweave_core::model::{SegmentKind, ToolpathIR};
use serde_json::json;

use crate::error::FormatError;
use crate::stl::{MeshExportOptions, MeshExporter};

/// Binary glTF 2.0 (`.glb`) exporter rendering extruded strands with per-segment
/// volumetric-flow heatmap vertex colors (`COLOR_0`).
pub struct GlbMeshExporter;

impl MeshExporter for GlbMeshExporter {
    fn export_mesh(
        &self,
        toolpath: &ToolpathIR,
        options: &MeshExportOptions,
    ) -> Result<Vec<u8>, FormatError> {
        let sides = options.radial_sides.clamp(4, 16);
        let max_flow = toolpath
            .diagnostics
            .summary
            .max_volumetric_flow_mm3_s
            .max(1.0);

        // First pass: count the tubes and measure the bounds, so the file can be written into one
        // buffer of its final size. Collecting the vertices first needs several times that, which
        // does not fit the memory limit of the SolidCraft plugin.
        let mut tube_count = 0_usize;
        let mut min_pos = [f32::INFINITY; 3];
        let mut max_pos = [f32::NEG_INFINITY; 3];
        for_each_tube(toolpath, |tube| {
            tube_count += 1;
            tube.for_each_vertex(sides, |p, _| {
                for axis in 0..3 {
                    min_pos[axis] = min_pos[axis].min(p[axis]);
                    max_pos[axis] = max_pos[axis].max(p[axis]);
                }
            });
        });

        let (vertex_count, index_count) = if tube_count == 0 {
            // Minimal fallback degenerate triangle so the GLB remains valid even on empty IR.
            min_pos = [0.0, 0.0, 0.0];
            max_pos = [0.001, 0.001, 0.0];
            (3, 3)
        } else {
            (tube_count * sides * 2, tube_count * sides * 6)
        };

        let pos_bytes_len = vertex_count * 12;
        let norm_bytes_len = vertex_count * 12;
        let col_bytes_len = vertex_count * 12;
        let idx_bytes_len = index_count * 4;
        // Every element is made of 4-byte values, so the buffer needs no padding.
        let total_bin_len = pos_bytes_len + norm_bytes_len + col_bytes_len + idx_bytes_len;

        let norm_offset = pos_bytes_len;
        let col_offset = norm_offset + norm_bytes_len;
        let idx_offset = col_offset + col_bytes_len;

        let gltf_json = json!({
            "asset": {
                "version": "2.0",
                "generator": "ArcWeave GlbMeshExporter"
            },
            "scene": 0,
            "scenes": [{ "nodes": [0] }],
            "nodes": [{ "mesh": 0, "name": "ArcWeaveToolpath" }],
            "meshes": [{
                "name": "ToolpathStrands",
                "primitives": [{
                    "attributes": {
                        "POSITION": 0,
                        "NORMAL": 1,
                        "COLOR_0": 2
                    },
                    "indices": 3,
                    "material": 0
                }]
            }],
            "materials": [{
                "name": "FlowHeatmap",
                "pbrMetallicRoughness": {
                    "metallicFactor": 0.1,
                    "roughnessFactor": 0.55
                }
            }],
            "buffers": [{ "byteLength": total_bin_len }],
            "bufferViews": [
                { "buffer": 0, "byteOffset": 0, "byteLength": pos_bytes_len, "target": 34962 },
                { "buffer": 0, "byteOffset": norm_offset, "byteLength": norm_bytes_len, "target": 34962 },
                { "buffer": 0, "byteOffset": col_offset, "byteLength": col_bytes_len, "target": 34962 },
                { "buffer": 0, "byteOffset": idx_offset, "byteLength": idx_bytes_len, "target": 34963 }
            ],
            "accessors": [
                {
                    "bufferView": 0,
                    "componentType": 5126,
                    "count": vertex_count,
                    "type": "VEC3",
                    "min": min_pos,
                    "max": max_pos
                },
                {
                    "bufferView": 1,
                    "componentType": 5126,
                    "count": vertex_count,
                    "type": "VEC3"
                },
                {
                    "bufferView": 2,
                    "componentType": 5126,
                    "count": vertex_count,
                    "type": "VEC3"
                },
                {
                    "bufferView": 3,
                    "componentType": 5125,
                    "count": index_count,
                    "type": "SCALAR"
                }
            ]
        });

        let mut json_bytes = serde_json::to_vec(&gltf_json)
            .map_err(|e| FormatError::Serialization(e.to_string()))?;
        while !json_bytes.len().is_multiple_of(4) {
            json_bytes.push(b' ');
        }

        let total_len = 12 + 8 + json_bytes.len() + 8 + total_bin_len;
        let total_len_u32 = u32::try_from(total_len)
            .map_err(|_| FormatError::Serialization("GLB file exceeds 4 GiB".into()))?;
        let mut out = Vec::with_capacity(total_len);
        // GLB Header
        out.extend_from_slice(b"glTF");
        out.extend_from_slice(&2_u32.to_le_bytes());
        out.extend_from_slice(&total_len_u32.to_le_bytes());
        // JSON Chunk
        out.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
        out.extend_from_slice(&0x4E4F_534A_u32.to_le_bytes());
        out.extend_from_slice(&json_bytes);
        // BIN Chunk
        out.extend_from_slice(&(total_bin_len as u32).to_le_bytes());
        out.extend_from_slice(&0x004E_4942_u32.to_le_bytes());
        let bin_start = out.len();
        out.resize(total_len, 0);
        let bin = &mut out[bin_start..];

        if tube_count == 0 {
            let positions = [[0.0, 0.0, 0.0], [0.001, 0.0, 0.0], [0.0, 0.001, 0.0]];
            for (i, p) in positions.into_iter().enumerate() {
                put_vec3(bin, i * 12, p);
                put_vec3(bin, norm_offset + i * 12, [0.0, 1.0, 0.0]);
                put_vec3(bin, col_offset + i * 12, [0.2, 0.6, 1.0]);
                put_u32(bin, idx_offset + i * 4, i as u32);
            }
            return Ok(out);
        }

        // Second pass: write each tube straight to its place in the file.
        let mut vertex = 0_usize;
        let mut index_at = idx_offset;
        for_each_tube(toolpath, |tube| {
            let base = vertex as u32;
            let rgb = heatmap_rgb((tube.flow / max_flow).clamp(0.0, 1.0));
            tube.for_each_vertex(sides, |p, n| {
                put_vec3(bin, vertex * 12, p);
                put_vec3(bin, norm_offset + vertex * 12, n);
                put_vec3(bin, col_offset + vertex * 12, rgb);
                vertex += 1;
            });
            let s = sides as u32;
            for i in 0..s {
                let j = (i + 1) % s;
                let (a0, a1) = (base + i, base + j);
                let (b0, b1) = (a0 + s, a1 + s);
                for v in [a0, a1, b1, a0, b1, b0] {
                    put_u32(bin, index_at, v);
                    index_at += 4;
                }
            }
        });

        Ok(out)
    }
}

fn put_vec3(buf: &mut [u8], at: usize, v: [f32; 3]) {
    for (axis, value) in v.into_iter().enumerate() {
        let start = at + axis * 4;
        buf[start..start + 4].copy_from_slice(&value.to_le_bytes());
    }
}

fn put_u32(buf: &mut [u8], at: usize, v: u32) {
    buf[at..at + 4].copy_from_slice(&v.to_le_bytes());
}

/// One extruded strand segment, drawn as an elliptical tube.
struct Tube {
    start: [f64; 3],
    end: [f64; 3],
    right: [f64; 3],
    up: [f64; 3],
    rx: f64,
    rz: f64,
    flow: f64,
}

/// Calls `visit` for every extrusion long enough to draw, in print order.
fn for_each_tube(toolpath: &ToolpathIR, mut visit: impl FnMut(&Tube)) {
    let mut cur_pos = [0.0_f64; 3];
    for (idx, seg) in toolpath.segments.iter().enumerate() {
        match seg.kind {
            SegmentKind::LayerMark | SegmentKind::ToolChange | SegmentKind::DwellExtrude => {
                continue;
            }
            SegmentKind::Travel => {}
            SegmentKind::Extrude => {
                if idx > 0
                    && let Some((right, up)) = tube_axes(cur_pos, seg.end_mm)
                {
                    visit(&Tube {
                        start: cur_pos,
                        end: seg.end_mm,
                        right,
                        up,
                        rx: (seg.width_mm.unwrap_or(0.5) * 0.5).max(0.05),
                        rz: (seg.height_mm.unwrap_or(0.2) * 0.5).max(0.05),
                        flow: toolpath
                            .diagnostics
                            .segment_metrics
                            .get(idx)
                            .map(|m| m.volumetric_flow_mm3_s)
                            .unwrap_or(0.0),
                    });
                }
            }
        }
        cur_pos = seg.end_mm;
    }
}

/// Sideways and upward unit vectors of a tube, or `None` when it is too short to draw.
fn tube_axes(start: [f64; 3], end: [f64; 3]) -> Option<([f64; 3], [f64; 3])> {
    let dir = [end[0] - start[0], end[1] - start[1], end[2] - start[2]];
    let len = (dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2]).sqrt();
    if len < 1e-5 {
        return None;
    }
    let fwd = [dir[0] / len, dir[1] / len, dir[2] / len];
    let ref_up = if fwd[2].abs() < 0.9 {
        [0.0, 0.0, 1.0]
    } else {
        [1.0, 0.0, 0.0]
    };
    let right = normalize(cross(fwd, ref_up));
    Some((right, normalize(cross(right, fwd))))
}

impl Tube {
    /// Position and normal of each vertex: the ring at `start`, then the ring at `end`.
    fn for_each_vertex(&self, sides: usize, mut visit: impl FnMut([f32; 3], [f32; 3])) {
        let Tube { right, up, rx, rz, .. } = self;
        for center in [self.start, self.end] {
            for i in 0..sides {
                let (sin, cos) = ((i as f64 / sides as f64) * TAU).sin_cos();
                let n = normalize([
                    right[0] * cos + up[0] * sin,
                    right[1] * cos + up[1] * sin,
                    right[2] * cos + up[2] * sin,
                ]);

                let px = center[0] + right[0] * (cos * rx) + up[0] * (sin * rz);
                let py = center[1] + right[1] * (cos * rx) + up[1] * (sin * rz);
                let pz = center[2] + right[2] * (cos * rx) + up[2] * (sin * rz);

                // Convert from printer Z-up (mm) to glTF Y-up (meters)
                visit(
                    [(px * 0.001) as f32, (pz * 0.001) as f32, (-py * 0.001) as f32],
                    [n[0] as f32, n[2] as f32, -n[1] as f32],
                );
            }
        }
    }
}

fn heatmap_rgb(t: f64) -> [f32; 3] {
    let v = t.clamp(0.0, 1.0) as f32;
    if v < 0.25 {
        let k = v / 0.25;
        [0.0, k, 1.0]
    } else if v < 0.5 {
        let k = (v - 0.25) / 0.25;
        [0.0, 1.0, 1.0 - k]
    } else if v < 0.75 {
        let k = (v - 0.5) / 0.25;
        [k, 1.0, 0.0]
    } else {
        let k = (v - 0.75) / 0.25;
        [1.0, 1.0 - k, 0.0]
    }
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
