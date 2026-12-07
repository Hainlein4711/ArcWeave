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

        let mut positions: Vec<[f32; 3]> = Vec::new();
        let mut normals: Vec<[f32; 3]> = Vec::new();
        let mut colors: Vec<[f32; 3]> = Vec::new();
        let mut indices: Vec<u32> = Vec::new();

        let mut min_pos = [f32::INFINITY; 3];
        let mut max_pos = [f32::NEG_INFINITY; 3];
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
                    let flow = toolpath
                        .diagnostics
                        .segment_metrics
                        .get(idx)
                        .map(|m| m.volumetric_flow_mm3_s)
                        .unwrap_or(0.0);
                    let rgb = heatmap_rgb((flow / max_flow).clamp(0.0, 1.0));

                    append_glb_tube(
                        cur_pos,
                        seg.end_mm,
                        rx,
                        rz,
                        sides,
                        rgb,
                        &mut positions,
                        &mut normals,
                        &mut colors,
                        &mut indices,
                        &mut min_pos,
                        &mut max_pos,
                    );
                    cur_pos = seg.end_mm;
                }
            }
        }

        if positions.is_empty() {
            // Minimal fallback degenerate triangle so the GLB remains valid even on empty IR.
            positions.extend([[0.0, 0.0, 0.0], [0.001, 0.0, 0.0], [0.0, 0.001, 0.0]]);
            normals.extend([[0.0, 1.0, 0.0]; 3]);
            colors.extend([[0.2, 0.6, 1.0]; 3]);
            indices.extend([0, 1, 2]);
            min_pos = [0.0, 0.0, 0.0];
            max_pos = [0.001, 0.001, 0.0];
        }

        let pos_bytes_len = positions.len() * 12;
        let norm_bytes_len = normals.len() * 12;
        let col_bytes_len = colors.len() * 12;
        let idx_bytes_len = indices.len() * 4;
        let total_bin_len = pos_bytes_len + norm_bytes_len + col_bytes_len + idx_bytes_len;

        let mut bin_buf = Vec::with_capacity(total_bin_len + 4);
        for p in &positions {
            for v in p {
                bin_buf.extend_from_slice(&v.to_le_bytes());
            }
        }
        for n in &normals {
            for v in n {
                bin_buf.extend_from_slice(&v.to_le_bytes());
            }
        }
        for c in &colors {
            for v in c {
                bin_buf.extend_from_slice(&v.to_le_bytes());
            }
        }
        for i in &indices {
            bin_buf.extend_from_slice(&i.to_le_bytes());
        }
        while !bin_buf.len().is_multiple_of(4) {
            bin_buf.push(0x00);
        }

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
                    "count": positions.len(),
                    "type": "VEC3",
                    "min": min_pos,
                    "max": max_pos
                },
                {
                    "bufferView": 1,
                    "componentType": 5126,
                    "count": normals.len(),
                    "type": "VEC3"
                },
                {
                    "bufferView": 2,
                    "componentType": 5126,
                    "count": colors.len(),
                    "type": "VEC3"
                },
                {
                    "bufferView": 3,
                    "componentType": 5125,
                    "count": indices.len(),
                    "type": "SCALAR"
                }
            ]
        });

        let mut json_bytes = serde_json::to_vec(&gltf_json)
            .map_err(|e| FormatError::Serialization(e.to_string()))?;
        while !json_bytes.len().is_multiple_of(4) {
            json_bytes.push(b' ');
        }

        let total_len = 12 + 8 + json_bytes.len() + 8 + bin_buf.len();
        let mut out = Vec::with_capacity(total_len);
        // GLB Header
        out.extend_from_slice(b"glTF");
        out.extend_from_slice(&2_u32.to_le_bytes());
        out.extend_from_slice(&(total_len as u32).to_le_bytes());
        // JSON Chunk
        out.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
        out.extend_from_slice(&0x4E4F_534A_u32.to_le_bytes());
        out.extend_from_slice(&json_bytes);
        // BIN Chunk
        out.extend_from_slice(&(bin_buf.len() as u32).to_le_bytes());
        out.extend_from_slice(&0x004E_4942_u32.to_le_bytes());
        out.extend_from_slice(&bin_buf);

        Ok(out)
    }
}

#[allow(clippy::too_many_arguments)]
fn append_glb_tube(
    start: [f64; 3],
    end: [f64; 3],
    rx: f64,
    rz: f64,
    sides: usize,
    rgb: [f32; 3],
    positions: &mut Vec<[f32; 3]>,
    normals: &mut Vec<[f32; 3]>,
    colors: &mut Vec<[f32; 3]>,
    indices: &mut Vec<u32>,
    min_pos: &mut [f32; 3],
    max_pos: &mut [f32; 3],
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

    let base_idx = positions.len() as u32;
    for center in [start, end] {
        for i in 0..sides {
            let a = (i as f64 / sides as f64) * TAU;
            let nx = right[0] * a.cos() + up[0] * a.sin();
            let ny = right[1] * a.cos() + up[1] * a.sin();
            let nz = right[2] * a.cos() + up[2] * a.sin();
            let n = normalize([nx, ny, nz]);

            let px = center[0] + right[0] * (a.cos() * rx) + up[0] * (a.sin() * rz);
            let py = center[1] + right[1] * (a.cos() * rx) + up[1] * (a.sin() * rz);
            let pz = center[2] + right[2] * (a.cos() * rx) + up[2] * (a.sin() * rz);

            // Convert from printer Z-up (mm) to glTF Y-up (meters)
            let p_gltf = [(px * 0.001) as f32, (pz * 0.001) as f32, (-py * 0.001) as f32];
            let n_gltf = [n[0] as f32, n[2] as f32, -n[1] as f32];

            for axis in 0..3 {
                min_pos[axis] = min_pos[axis].min(p_gltf[axis]);
                max_pos[axis] = max_pos[axis].max(p_gltf[axis]);
            }
            positions.push(p_gltf);
            normals.push(n_gltf);
            colors.push(rgb);
        }
    }

    let s = sides as u32;
    for i in 0..s {
        let j = (i + 1) % s;
        let a0 = base_idx + i;
        let a1 = base_idx + j;
        let b0 = base_idx + s + i;
        let b1 = base_idx + s + j;
        indices.extend_from_slice(&[a0, a1, b1, a0, b1, b0]);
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
