use std::f64::consts::TAU;
use std::io::Write;

use arcweave_core::model::{SegmentKind, ToolpathIR};
use flate2::Compression;
use flate2::write::ZlibEncoder;

#[derive(Debug, Clone, Copy)]
pub struct RenderOptions {
    pub width: usize,
    pub height: usize,
    pub azimuth_deg: f64,
    pub elevation_deg: f64,
    pub radial_sides: usize,
}

impl Default for RenderOptions {
    fn default() -> Self {
        Self {
            width: 960,
            height: 720,
            azimuth_deg: 36.0,
            elevation_deg: 22.0,
            radial_sides: 8,
        }
    }
}

pub fn render_toolpath_png(ir: &ToolpathIR, opts: &RenderOptions) -> Result<Vec<u8>, String> {
    if opts.width == 0 || opts.height == 0 {
        return Err("render width and height must be non-zero".to_string());
    }
    let bounds = compute_extrude_bounds(ir)
        .ok_or_else(|| "cannot render preview: toolpath has no extrude segments".to_string())?;

    let ss_w = opts.width * 2;
    let ss_h = opts.height * 2;
    let mut fb = Framebuffer::new(ss_w, ss_h);
    paint_background(&mut fb);

    let camera = Camera::frame_bounds(bounds, ss_w, ss_h, opts.azimuth_deg, opts.elevation_deg);
    paint_build_plate_grid(&mut fb, &camera, bounds);
    render_strands(&mut fb, &camera, ir, opts.radial_sides.clamp(4, 16));

    let downsampled = fb.downsample_2x2();
    encode_png_rgb(opts.width, opts.height, &downsampled)
}

#[derive(Debug, Clone, Copy)]
struct Bounds {
    min: [f64; 3],
    max: [f64; 3],
}

impl Bounds {
    fn center(self) -> [f64; 3] {
        [
            0.5 * (self.min[0] + self.max[0]),
            0.5 * (self.min[1] + self.max[1]),
            0.5 * (self.min[2] + self.max[2]),
        ]
    }

    fn radius(self) -> f64 {
        let dx = self.max[0] - self.min[0];
        let dy = self.max[1] - self.min[1];
        let dz = self.max[2] - self.min[2];
        0.5 * (dx * dx + dy * dy + dz * dz).sqrt().max(1.0)
    }
}

fn compute_extrude_bounds(ir: &ToolpathIR) -> Option<Bounds> {
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    let mut cur = [0.0_f64; 3];
    let mut any = false;

    for (idx, seg) in ir.segments.iter().enumerate() {
        match seg.kind {
            SegmentKind::LayerMark | SegmentKind::ToolChange | SegmentKind::DwellExtrude => {}
            SegmentKind::Travel => cur = seg.end_mm,
            SegmentKind::Extrude => {
                if idx > 0 {
                    for p in [cur, seg.end_mm] {
                        for k in 0..3 {
                            min[k] = min[k].min(p[k]);
                            max[k] = max[k].max(p[k]);
                        }
                    }
                    any = true;
                }
                cur = seg.end_mm;
            }
        }
    }
    any.then_some(Bounds { min, max })
}

struct Camera {
    pos: [f64; 3],
    right: [f64; 3],
    up: [f64; 3],
    forward: [f64; 3],
    focal_px: f64,
    half_w: f64,
    half_h: f64,
}

impl Camera {
    fn frame_bounds(
        bounds: Bounds,
        width: usize,
        height: usize,
        azimuth_deg: f64,
        elevation_deg: f64,
    ) -> Self {
        let target = bounds.center();
        let az = azimuth_deg.to_radians();
        let el = elevation_deg.clamp(2.0, 85.0).to_radians();
        let fov_rad = 34.0_f64.to_radians();
        let half_w = width as f64 * 0.5;
        let half_h = height as f64 * 0.5;
        let focal_px = half_h / (fov_rad * 0.5).tan();

        let dir = [el.cos() * az.cos(), el.cos() * az.sin(), el.sin()];
        let forward = normalize([-dir[0], -dir[1], -dir[2]]);
        let mut right = cross(forward, [0.0, 0.0, 1.0]);
        if vec_len(right) < 1e-6 {
            right = [1.0, 0.0, 0.0];
        } else {
            right = normalize(right);
        }
        let up = normalize(cross(right, forward));

        // Frame tightly so the 3D object fills ~70% of the frame with balanced margins.
        let radius = bounds.radius();
        let aspect = (width as f64 / height as f64).min(1.0);
        let base_dist = (radius / (fov_rad * 0.5).sin()) * 0.86 / aspect;
        let pos = [
            target[0] + dir[0] * base_dist,
            target[1] + dir[1] * base_dist,
            target[2] + dir[2] * base_dist,
        ];

        Self {
            pos,
            right,
            up,
            forward,
            focal_px,
            half_w,
            half_h,
        }
    }

    fn project(&self, p: [f64; 3]) -> Option<[f64; 3]> {
        let rel = [p[0] - self.pos[0], p[1] - self.pos[1], p[2] - self.pos[2]];
        let vz = dot(rel, self.forward);
        if vz <= 0.1 {
            return None;
        }
        let vx = dot(rel, self.right);
        let vy = dot(rel, self.up);
        let inv_z = 1.0 / vz;
        let sx = self.half_w + vx * inv_z * self.focal_px;
        let sy = self.half_h - vy * inv_z * self.focal_px;
        Some([sx, sy, inv_z])
    }
}

struct Framebuffer {
    w: usize,
    h: usize,
    rgb: Vec<[f32; 3]>,
    depth: Vec<f32>,
}

impl Framebuffer {
    fn new(w: usize, h: usize) -> Self {
        let len = w * h;
        Self {
            w,
            h,
            rgb: vec![[0.0; 3]; len],
            depth: vec![f32::INFINITY; len],
        }
    }

    fn blend_pixel(&mut self, x: usize, y: usize, color: [f32; 3], alpha: f32) {
        let idx = y * self.w + x;
        let dst = self.rgb[idx];
        let inv = 1.0 - alpha;
        self.rgb[idx] = [
            dst[0] * inv + color[0] * alpha,
            dst[1] * inv + color[1] * alpha,
            dst[2] * inv + color[2] * alpha,
        ];
    }

    fn downsample_2x2(&self) -> Vec<u8> {
        let out_w = self.w / 2;
        let out_h = self.h / 2;
        let mut out = Vec::with_capacity(out_w * out_h * 3);
        for y in 0..out_h {
            for x in 0..out_w {
                let r0 = (y * 2) * self.w + (x * 2);
                let r1 = (y * 2 + 1) * self.w + (x * 2);
                let c00 = self.rgb[r0];
                let c10 = self.rgb[r0 + 1];
                let c01 = self.rgb[r1];
                let c11 = self.rgb[r1 + 1];
                for ch in 0..3 {
                    let avg = 0.25 * (c00[ch] + c10[ch] + c01[ch] + c11[ch]);
                    out.push((avg.clamp(0.0, 1.0) * 255.0).round() as u8);
                }
            }
        }
        out
    }
}

fn paint_background(fb: &mut Framebuffer) {
    let top = [13.0_f32 / 255.0, 19.0 / 255.0, 33.0 / 255.0];
    let bottom = [30.0_f32 / 255.0, 41.0 / 255.0, 59.0 / 255.0];
    let h_denom = (fb.h.saturating_sub(1)).max(1) as f32;
    let w_denom = fb.w as f32;

    for y in 0..fb.h {
        let ty = y as f32 / h_denom;
        let base = [
            top[0] + (bottom[0] - top[0]) * ty,
            top[1] + (bottom[1] - top[1]) * ty,
            top[2] + (bottom[2] - top[2]) * ty,
        ];
        for x in 0..fb.w {
            let dx = x as f32 / w_denom - 0.5;
            let dy = ty - 0.48;
            let glow = (1.0 - (dx * dx * 2.2 + dy * dy * 2.8)).clamp(0.0, 1.0) * 0.045;
            fb.rgb[y * fb.w + x] = [base[0] + glow, base[1] + glow * 1.1, base[2] + glow * 1.35];
        }
    }
}

fn paint_build_plate_grid(fb: &mut Framebuffer, cam: &Camera, bounds: Bounds) {
    let center = bounds.center();
    let z = bounds.min[2] - 0.05;
    let half_span = ((bounds.max[0] - bounds.min[0])
        .max(bounds.max[1] - bounds.min[1])
        * 0.8)
        .max(28.0);
    let step = 5.0_f64;
    let steps = (half_span / step).ceil() as i32;

    for i in -steps..=steps {
        let offset = i as f64 * step;
        let is_major = i % 2 == 0;
        let alpha = if i == 0 {
            0.28
        } else if is_major {
            0.16
        } else {
            0.07
        };
        let color = if i == 0 {
            [0.38_f32, 0.55, 0.72]
        } else {
            [0.45_f32, 0.56, 0.70]
        };
        let half = steps as f64 * step;

        draw_line_3d(
            fb,
            cam,
            [center[0] - half, center[1] + offset, z],
            [center[0] + half, center[1] + offset, z],
            color,
            alpha,
        );
        draw_line_3d(
            fb,
            cam,
            [center[0] + offset, center[1] - half, z],
            [center[0] + offset, center[1] + half, z],
            color,
            alpha,
        );
    }
}

fn draw_line_3d(
    fb: &mut Framebuffer,
    cam: &Camera,
    a: [f64; 3],
    b: [f64; 3],
    color: [f32; 3],
    alpha: f32,
) {
    let Some(pa) = cam.project(a) else {
        return;
    };
    let Some(pb) = cam.project(b) else {
        return;
    };
    let dx = pb[0] - pa[0];
    let dy = pb[1] - pa[1];
    let steps = dx.abs().max(dy.abs()).ceil().max(1.0) as usize;
    if steps > fb.w * 4 {
        return;
    }
    for s in 0..=steps {
        let t = s as f64 / steps as f64;
        let x = (pa[0] + dx * t).round() as isize;
        let y = (pa[1] + dy * t).round() as isize;
        if x >= 0 && y >= 0 && (x as usize) < fb.w && (y as usize) < fb.h {
            fb.blend_pixel(x as usize, y as usize, color, alpha);
        }
    }
}

fn render_strands(fb: &mut Framebuffer, cam: &Camera, ir: &ToolpathIR, sides: usize) {
    let mut min_flow = f64::INFINITY;
    let mut max_flow = 0.0_f64;
    for (idx, seg) in ir.segments.iter().enumerate() {
        if idx > 0
            && seg.kind == SegmentKind::Extrude
            && let Some(m) = ir.diagnostics.segment_metrics.get(idx)
        {
            min_flow = min_flow.min(m.volumetric_flow_mm3_s);
            max_flow = max_flow.max(m.volumetric_flow_mm3_s);
        }
    }
    if !min_flow.is_finite() {
        min_flow = 0.0;
    }
    let flow_span = max_flow - min_flow;
    let max_fallback = ir
        .diagnostics
        .summary
        .max_volumetric_flow_mm3_s
        .max(1.0);
    let mut cur_pos = [0.0_f64; 3];

    for (idx, seg) in ir.segments.iter().enumerate() {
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
                let rx = (seg.width_mm.unwrap_or(0.55) * 0.5).max(0.08);
                let rz = (seg.height_mm.unwrap_or(0.32) * 0.5).max(0.08);
                let flow = ir
                    .diagnostics
                    .segment_metrics
                    .get(idx)
                    .map(|m| m.volumetric_flow_mm3_s)
                    .unwrap_or(0.0);
                let norm = if flow_span > 0.25 {
                    (flow - min_flow) / flow_span
                } else {
                    flow / max_fallback
                };
                let base_color = heatmap_rgb(norm.clamp(0.0, 1.0));
                rasterize_tube(fb, cam, cur_pos, seg.end_mm, rx, rz, sides, base_color);
                cur_pos = seg.end_mm;
            }
        }
    }
}

#[derive(Clone, Copy)]
struct Vertex {
    pos: [f64; 3],
    norm: [f64; 3],
}

#[allow(clippy::too_many_arguments)]
fn rasterize_tube(
    fb: &mut Framebuffer,
    cam: &Camera,
    p0: [f64; 3],
    p1: [f64; 3],
    rx: f64,
    rz: f64,
    sides: usize,
    base_color: [f32; 3],
) {
    let dir_raw = [p1[0] - p0[0], p1[1] - p0[1], p1[2] - p0[2]];
    let len = vec_len(dir_raw);
    if len <= 1e-5 {
        return;
    }
    let dir = [dir_raw[0] / len, dir_raw[1] / len, dir_raw[2] / len];
    let ref_up = if dir[2].abs() < 0.9 {
        [0.0, 0.0, 1.0]
    } else {
        [1.0, 0.0, 0.0]
    };
    let side_u = normalize(cross(dir, ref_up));
    let side_v = normalize(cross(side_u, dir));

    let mut ring0 = Vec::with_capacity(sides);
    let mut ring1 = Vec::with_capacity(sides);
    for i in 0..sides {
        let ang = (i as f64 / sides as f64) * TAU;
        let (sin_a, cos_a) = ang.sin_cos();
        let off = [
            side_u[0] * cos_a * rx + side_v[0] * sin_a * rz,
            side_u[1] * cos_a * rx + side_v[1] * sin_a * rz,
            side_u[2] * cos_a * rx + side_v[2] * sin_a * rz,
        ];
        let norm = normalize(off);
        ring0.push(Vertex {
            pos: [p0[0] + off[0], p0[1] + off[1], p0[2] + off[2]],
            norm,
        });
        ring1.push(Vertex {
            pos: [p1[0] + off[0], p1[1] + off[1], p1[2] + off[2]],
            norm,
        });
    }

    for i in 0..sides {
        let next = (i + 1) % sides;
        rasterize_triangle(fb, cam, ring0[i], ring0[next], ring1[next], base_color);
        rasterize_triangle(fb, cam, ring0[i], ring1[next], ring1[i], base_color);
    }
}

fn rasterize_triangle(
    fb: &mut Framebuffer,
    cam: &Camera,
    v0: Vertex,
    v1: Vertex,
    v2: Vertex,
    base_color: [f32; 3],
) {
    let (Some(p0), Some(p1), Some(p2)) = (
        cam.project(v0.pos),
        cam.project(v1.pos),
        cam.project(v2.pos),
    ) else {
        return;
    };

    let area = edge_fn(p0, p1, p2);
    if area.abs() < 1e-4 {
        return;
    }

    let min_x = p0[0].min(p1[0]).min(p2[0]).floor().max(0.0) as usize;
    let max_x = p0[0]
        .max(p1[0])
        .max(p2[0])
        .ceil()
        .min((fb.w - 1) as f64) as usize;
    let min_y = p0[1].min(p1[1]).min(p2[1]).floor().max(0.0) as usize;
    let max_y = p0[1]
        .max(p1[1])
        .max(p2[1])
        .ceil()
        .min((fb.h - 1) as f64) as usize;
    if min_x > max_x || min_y > max_y {
        return;
    }

    let inv_area = 1.0 / area;
    let key_dir = normalize([0.55, 0.35, 0.76]);
    let fill_dir = normalize([-0.65, 0.48, 0.42]);
    let rim_dir = normalize([-0.35, -0.75, 0.45]);

    for y in min_y..=max_y {
        let py = y as f64 + 0.5;
        for x in min_x..=max_x {
            let px = x as f64 + 0.5;
            let sample = [px, py, 0.0];
            let w0 = edge_fn(p1, p2, sample) * inv_area;
            let w1 = edge_fn(p2, p0, sample) * inv_area;
            let w2 = edge_fn(p0, p1, sample) * inv_area;
            if w0 < -1e-4 || w1 < -1e-4 || w2 < -1e-4 {
                continue;
            }

            let inv_z = w0 * p0[2] + w1 * p1[2] + w2 * p2[2];
            if inv_z <= 0.0 {
                continue;
            }
            let z = (1.0 / inv_z) as f32;
            let idx = y * fb.w + x;
            if z >= fb.depth[idx] {
                continue;
            }
            fb.depth[idx] = z;

            // Perspective-correct normal & world-space position interpolation.
            let b0 = w0 * p0[2] * z as f64;
            let b1 = w1 * p1[2] * z as f64;
            let b2 = w2 * p2[2] * z as f64;
            let mut n = normalize([
                v0.norm[0] * b0 + v1.norm[0] * b1 + v2.norm[0] * b2,
                v0.norm[1] * b0 + v1.norm[1] * b1 + v2.norm[1] * b2,
                v0.norm[2] * b0 + v1.norm[2] * b1 + v2.norm[2] * b2,
            ]);
            let wp = [
                v0.pos[0] * b0 + v1.pos[0] * b1 + v2.pos[0] * b2,
                v0.pos[1] * b0 + v1.pos[1] * b1 + v2.pos[1] * b2,
                v0.pos[2] * b0 + v1.pos[2] * b1 + v2.pos[2] * b2,
            ];
            let view_dir = normalize([cam.pos[0] - wp[0], cam.pos[1] - wp[1], cam.pos[2] - wp[2]]);
            if dot(n, view_dir) < 0.0 {
                n = [-n[0], -n[1], -n[2]];
            }

            let key = dot(n, key_dir).max(0.0) as f32;
            let fill = dot(n, fill_dir).max(0.0) as f32;
            let rim = dot(n, rim_dir).max(0.0) as f32;
            let half_vec = normalize([
                key_dir[0] + view_dir[0],
                key_dir[1] + view_dir[1],
                key_dir[2] + view_dir[2],
            ]);
            let spec = (dot(n, half_vec).max(0.0) as f32).powf(24.0) * 0.22;

            let shade = [
                0.24 + key * 0.72 + fill * 0.16 + rim * 0.12,
                0.25 + key * 0.70 + fill * 0.20 + rim * 0.15,
                0.28 + key * 0.66 + fill * 0.28 + rim * 0.22,
            ];

            fb.rgb[idx] = [
                (base_color[0] * shade[0] + spec).clamp(0.0, 1.0),
                (base_color[1] * shade[1] + spec).clamp(0.0, 1.0),
                (base_color[2] * shade[2] + spec).clamp(0.0, 1.0),
            ];
        }
    }
}

fn edge_fn(a: [f64; 3], b: [f64; 3], c: [f64; 3]) -> f64 {
    (c[0] - a[0]) * (b[1] - a[1]) - (c[1] - a[1]) * (b[0] - a[0])
}

/// Maps normalized flow ratio `t` (`0.0..=1.0`) to a vivid cyan-to-amber heatmap palette.
fn heatmap_rgb(t: f64) -> [f32; 3] {
    let t = t.clamp(0.0, 1.0) as f32;
    if t < 0.35 {
        let u = t / 0.35;
        [0.20 - u * 0.02, 0.70 + u * 0.18, 0.98 - u * 0.10]
    } else if t < 0.7 {
        let u = (t - 0.35) / 0.35;
        [0.18 + u * 0.78, 0.88 - u * 0.16, 0.88 - u * 0.68]
    } else {
        let u = (t - 0.7) / 0.3;
        [0.96, 0.72 - u * 0.42, 0.20 - u * 0.06]
    }
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn vec_len(v: [f64; 3]) -> f64 {
    dot(v, v).sqrt()
}

fn normalize(v: [f64; 3]) -> [f64; 3] {
    let l = vec_len(v);
    if l < 1e-12 {
        [0.0, 0.0, 1.0]
    } else {
        [v[0] / l, v[1] / l, v[2] / l]
    }
}

fn encode_png_rgb(width: usize, height: usize, rgb: &[u8]) -> Result<Vec<u8>, String> {
    let expected = width * height * 3;
    if rgb.len() != expected {
        return Err(format!(
            "RGB buffer size {} does not match {}x{}x3",
            rgb.len(),
            width,
            height
        ));
    }

    let mut raw = Vec::with_capacity(height * (width * 3 + 1));
    let stride = width * 3;
    for row in rgb.chunks_exact(stride) {
        raw.push(0); // Filter type 0 (None)
        raw.extend_from_slice(row);
    }

    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
    encoder
        .write_all(&raw)
        .map_err(|e| format!("zlib write error: {e}"))?;
    let idat = encoder
        .finish()
        .map_err(|e| format!("zlib finish error: {e}"))?;

    let mut out = Vec::with_capacity(64 + idat.len());
    out.extend_from_slice(b"\x89PNG\r\n\x1a\n");

    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&(width as u32).to_be_bytes());
    ihdr.extend_from_slice(&(height as u32).to_be_bytes());
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]); // 8-bit RGB, deflate, standard, non-interlaced
    write_png_chunk(&mut out, b"IHDR", &ihdr);
    write_png_chunk(&mut out, b"IDAT", &idat);
    write_png_chunk(&mut out, b"IEND", &[]);
    Ok(out)
}

fn write_png_chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    let mut crc_input = Vec::with_capacity(4 + data.len());
    crc_input.extend_from_slice(kind);
    crc_input.extend_from_slice(data);
    out.extend_from_slice(&crc32fast::hash(&crc_input).to_be_bytes());
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use arcweave_core::{
        OutputTarget, ProjectSpec, SCHEMA_VERSION, SafetyOptions, ToolAssignment,
        find_machine_preset, find_material_preset, run_pipeline,
    };
    use serde_json::json;

    use super::*;

    #[test]
    fn renders_valid_png_header_and_dimensions() {
        let machine = find_machine_preset("generic-klipper").unwrap();
        let material = find_material_preset("pla").unwrap();
        let mut params = BTreeMap::new();
        params.insert("height_mm".into(), json!(8.0));
        params.insert("bottom_layers".into(), json!(0));
        params.insert("segments_per_rev".into(), json!(24));
        params.insert("wave_amplitude_mm".into(), json!(0.8));
        params.insert("wave_count".into(), json!(4));

        let spec = ProjectSpec {
            schema_version: SCHEMA_VERSION.into(),
            project_name: None,
            generator_id: "nonplanar-vase".into(),
            params,
            geometry_inputs: None,
            machine_profile_id: machine.id.clone(),
            plate_type: None,
            tool_assignments: vec![ToolAssignment {
                tool_id: 0,
                material_profile_id: material.id.clone(),
                temp_offset_c: 0.0,
                flow_multiplier: 1.0,
            }],
            output_target: OutputTarget::Gcode,
            safety: SafetyOptions::default(),
        };

        let ir = run_pipeline(&spec, &machine, &[material]).unwrap();
        let png = render_toolpath_png(
            &ir,
            &RenderOptions {
                width: 160,
                height: 120,
                azimuth_deg: 35.0,
                elevation_deg: 22.0,
                radial_sides: 6,
            },
        )
        .unwrap();

        assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));
        let w = u32::from_be_bytes(png[16..20].try_into().unwrap());
        let h = u32::from_be_bytes(png[20..24].try_into().unwrap());
        assert_eq!((w, h), (160, 120));
    }
}
