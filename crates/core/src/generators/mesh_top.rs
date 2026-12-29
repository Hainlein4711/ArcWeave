//! Solid print of an arbitrary closed body with non-planar top layers (Etappe 2).
//!
//! The body is sliced into planar layers (walls plus sparse or solid infill). Where the top
//! surface is shallow enough for the print head, the planar layers stop `top_layers` beads
//! below the surface and the top skin is printed last as layers that follow the surface.
//! Steep top areas keep planar solid skins.

use crate::collision::envelope_bottom_z;
use crate::error::CoreError;
use crate::generators::mesh_vase::{brim, brim_field, extrude, finding, layer_mark, placed_mesh};
use crate::generators::nonplanar_vase::{
    build_tool_table, empty_ir_with_tools, enum_field, float_field, get_f64, get_str, get_u32,
    int_field, plate_center,
};
use crate::geom2d::{self, GridField, Path, Pt, Region};
use crate::mesh::TriMesh;
use crate::model::{
    HeadEnvelope, MachineProfile, MaterialProfile, ProjectSpec, Segment, SegmentKind,
    SegmentRole, Severity, ToolpathIR,
};
use crate::traits::{GeneratorMetadata, ParameterSchema, PathGenerator};

/// Cell size of the pipeline's collision heightfield; the surface check mirrors its rounding.
const PIPELINE_CELL_MM: f64 = 1.0;
/// Travels longer than this retract.
const RETRACT_MIN_MM: f64 = 2.0;
/// Clearance above printed material for lifted travels between non-planar paths.
const LIFT_MM: f64 = 0.8;

pub struct MeshTopGenerator;

impl PathGenerator for MeshTopGenerator {
    fn id(&self) -> &'static str {
        "mesh-nonplanar-top"
    }

    fn metadata(&self) -> GeneratorMetadata {
        GeneratorMetadata {
            id: self.id().to_string(),
            name: "Mesh Non-Planar Top".to_string(),
            description: "Solid print of a CAD body: planar walls and infill, with the top skin printed as layers that follow the body's top surface.".to_string(),
            category: "CAD Bodies".to_string(),
        }
    }

    fn parameter_schema(&self) -> ParameterSchema {
        ParameterSchema {
            fields: vec![
                float_field("layer_height_mm", "Layer Height", Some("mm"), "Extrusion", "Planar layer height and non-planar skin thickness per layer.", 0.08, 0.6, 0.02, 0.2),
                float_field("line_width_mm", "Line Width", Some("mm"), "Extrusion", "Extrusion width of walls and infill.", 0.25, 1.2, 0.05, 0.45),
                float_field("speed_mm_s", "Print Speed", Some("mm/s"), "Motion", "Infill speed; walls and the non-planar skin run slower.", 5.0, 300.0, 1.0, 60.0),
                int_field("wall_count", "Walls", "Shell", "Perimeters per layer.", 1, 6, 2),
                int_field("bottom_layers", "Solid Bottom Layers", "Shell", "Solid layers above every downward-facing surface.", 0, 10, 3),
                int_field("top_layers", "Top Layers", "Non-Planar", "Solid skin layers below the top surface; non-planar where the surface allows.", 1, 8, 3),
                int_field("infill_percent", "Infill", "Shell", "Sparse infill density in percent (0 = hollow).", 0, 100, 15),
                float_field("max_top_slope_deg", "Max. Non-Planar Slope", Some("deg"), "Non-Planar", "Steepest top surface printed non-planar. The head shape may lower it further.", 0.0, 60.0, 1.0, 30.0),
                float_field("point_spacing_mm", "Point Spacing", Some("mm"), "Quality", "Sampling distance along non-planar paths.", 0.2, 3.0, 0.1, 0.5),
                enum_field("top_pattern", "Top Skin Pattern", "Non-Planar", "Infill pattern for the non-planar top skin.", &["lines", "concentric"], "lines"),
                brim_field(),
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
        let h = get_f64(p, "layer_height_mm", (ext.nozzle_diameter_mm * 0.5).clamp(0.1, 0.4), 0.05, 1.0)?;
        let w = get_f64(p, "line_width_mm", (ext.nozzle_diameter_mm * 1.125).clamp(0.3, 1.5), 0.15, 2.0)?;
        let speed = get_f64(p, "speed_mm_s", 60.0, 2.0, 400.0)?;
        let walls = get_u32(p, "wall_count", 2, 1, 10)? as usize;
        let bottom_layers = get_u32(p, "bottom_layers", 3, 0, 20)?;
        let top_layers = get_u32(p, "top_layers", 3, 1, 12)? as usize;
        let infill = get_u32(p, "infill_percent", 15, 0, 100)?;
        let max_slope = get_f64(p, "max_top_slope_deg", 30.0, 0.0, 80.0)?;
        let top_pattern = get_str(p, "top_pattern", "lines");
        let spacing = get_f64(p, "point_spacing_mm", 0.5, 0.1, 5.0)?;
        let brim_width = get_f64(p, "brim_width_mm", 0.0, 0.0, 50.0)?;

        // Distance between neighbouring beads so they fill the area (rounded bead ends).
        let pitch = w - h * (1.0 - std::f64::consts::FRAC_PI_4);
        let mesh = placed_mesh(spec, plate_center(machine))?;
        let (_, hi) = mesh.bounds();
        let body_top = hi[2];
        if body_top < (bottom_layers as f64 + 1.0) * h {
            return Err(CoreError::InvalidSpec(format!(
                "body is {body_top:.2} mm tall, too low for the layer settings"
            )));
        }
        let mut findings = Vec::new();

        // Surface heightfields and the non-planar zone.
        let grid = SurfaceGrid::rasterize(&mesh);
        // Planar layers next to the zone may stand up to half a layer above the surface.
        let np = grid.nonplanar_field(max_slope, &ext.head_envelope, h * 0.5 + 0.1);
        let footprint = footprint(&mesh);
        let np_field = grid.field(&np);
        let mut np_region = geom2d::intersection(&footprint, &geom2d::iso_region(&np_field));
        // Opening (shrink, then grow back, rounded) removes thin spurs and outer stair corners
        // and stays inside the checked zone. A small closing afterwards fills the inner stair
        // corners and pinholes of the grid; it may reach up to 1.5 cells past the zone, which
        // the field's raster allowance (0.75 mm) and the pipeline's head check cover.
        let smooth = (grid.cell * 2.0).max(w);
        np_region = geom2d::offset_round(&geom2d::offset_round(&np_region, -smooth), smooth);
        let close = grid.cell * 1.5;
        np_region = geom2d::offset_round(&geom2d::offset_round(&np_region, close), -close);
        np_region = geom2d::intersection(&np_region, &footprint);
        np_region.retain(|s| geom2d::signed_area(&s[0]) > (2.0 * w) * (2.0 * w));
        let np_area = geom2d::area(&np_region);
        let fp_area = geom2d::area(&footprint).max(1e-9);
        if np_area < 1e-6 {
            findings.push(finding(
                Severity::Warning,
                "mesh_no_nonplanar_top",
                "No part of the top surface is shallow enough for non-planar layers with this head; the top is printed planar.",
            ));
        } else {
            findings.push(finding(
                Severity::Info,
                "mesh_nonplanar_share",
                &format!(
                    "{:.0} % of the body's top view is covered by non-planar top layers.",
                    100.0 * np_area / fp_area
                ),
            ));
        }

        let n = top_layers as f64;
        let temp = mat.nozzle_temp_c + assign.temp_offset_c;
        let fan_max = mat.cooling.max_fan_pct;
        let aux = mat.cooling.aux_fan_pct;
        let tool = assign.tool_id;
        let brim_segs = brim(&mesh, brim_width, w, h, (speed * 0.5).max(10.0), aux, temp, tool)?;
        let brim_end = brim_segs.last().map(|s| s.end_mm);
        // The brim belongs to the first layer: no layer mark between it and the body.
        let brim_len = brim_segs.len();
        let mut out = Emitter { segs: brim_segs, pos: brim_end, tool, temp };

        // 1. Planar layers. All sections first: solid skins come from comparing neighbours.
        let layer_count = ((body_top + 1e-6) / h).floor() as usize;
        let mut sections: Vec<Region> = Vec::with_capacity(layer_count);
        for k in 0..layer_count {
            let section = mesh.section_at((k as f64 + 0.5) * h)?;
            let contours: Vec<Path> = section
                .contours
                .iter()
                .map(|c| c.points_mm.iter().map(|q| [q[0], q[1]]).collect())
                .collect();
            sections.push(geom2d::region_from_contours(&contours));
        }
        // Area covered by all sections in `range` (empty when the range leaves the body).
        let covered = |range: std::ops::RangeInclusive<i64>| -> Region {
            let mut acc: Option<Region> = None;
            for j in range {
                if j < 0 || j as usize >= sections.len() {
                    return Vec::new();
                }
                let s = &sections[j as usize];
                acc = Some(match acc {
                    None => s.clone(),
                    Some(a) => geom2d::intersection(&a, s),
                });
                if acc.as_ref().is_some_and(|a| a.is_empty()) {
                    return Vec::new();
                }
            }
            acc.unwrap_or_default()
        };
        for (k, section) in sections.iter().enumerate() {
            let z = (k as f64 + 1.0) * h;
            let mut region = section.clone();
            if !np_region.is_empty() {
                let cut: Vec<f64> = (0..grid.top.len())
                    .map(|i| {
                        let t = grid.top[i];
                        if t.is_finite() && np[i] > 0.0 {
                            (z - (t - n * h) - h * 0.5).min(np[i] * 10.0)
                        } else {
                            -1.0
                        }
                    })
                    .collect();
                let cut_region =
                    geom2d::intersection(&geom2d::iso_region(&grid.field(&cut)), &np_region);
                region = geom2d::difference(&region, &cut_region);
            }
            if region.is_empty() {
                continue;
            }
            let fan = if (k as u32) < mat.cooling.first_layers_fan_off { 0.0 } else { fan_max };
            let first_layer = k == 0;
            let layer_speed = if first_layer { (speed * 0.5).max(10.0) } else { speed };
            let ctx = Bead { w, h, fan, aux };
            if out.segs.len() > brim_len {
                out.next_layer(SegmentRole::Wall);
            }

            // Walls, innermost first.
            for i in (0..walls).rev() {
                let loops = geom2d::inset(&region, w * 0.5 + pitch * i as f64);
                let wall_speed = if i == 0 { layer_speed * 0.6 } else { layer_speed * 0.8 };
                for c in loops.iter().flatten() {
                    let pts: Vec<[f64; 3]> = rotate_to_nearest(c, out.pos).into_iter().map(|q| [q[0], q[1], z]).collect();
                    out.closed_planar(&pts, &ctx, wall_speed, SegmentRole::Wall);
                }
            }

            // Infill: solid near bottom/top surfaces, sparse elsewhere.
            let area = geom2d::inset(&region, w * 0.5 + pitch * (walls as f64 - 0.5));
            if !area.is_empty() {
                // Solid where the body ends within `top_layers` above or `bottom_layers` below.
                // Under the non-planar zone the body continues, so those layers stay sparse.
                let ki = k as i64;
                let above = covered(ki + 1..=ki + top_layers as i64);
                let below = if bottom_layers == 0 {
                    area.clone()
                } else {
                    covered(ki - bottom_layers as i64..=ki - 1)
                };
                let supported = geom2d::intersection(&above, &below);
                let solid = geom2d::difference(&area, &supported);
                let sparse = geom2d::difference(&area, &solid);
                let angle = if k.is_multiple_of(2) { 45f64 } else { -45f64 }.to_radians();
                let role = if first_layer { SegmentRole::Bottom } else { SegmentRole::Infill };
                for line in geom2d::hatch(&solid, pitch, angle, 0.0) {
                    let pts: Vec<[f64; 3]> = line.iter().map(|q| [q[0], q[1], z]).collect();
                    out.open_planar(&pts, &ctx, layer_speed * 0.8, role);
                }
                if infill > 0 && !sparse.is_empty() {
                    let gap = (pitch * 100.0 / infill as f64).max(pitch);
                    for line in geom2d::hatch(&sparse, gap, angle, 0.0) {
                        let pts: Vec<[f64; 3]> = line.iter().map(|q| [q[0], q[1], z]).collect();
                        out.open_planar(&pts, &ctx, layer_speed, SegmentRole::Infill);
                    }
                }
            }
        }
        if out.segs.len() == brim_len {
            return Err(CoreError::InvalidSpec("body mesh gives no printable layers".into()));
        }

        // 2. Non-planar top layers, lowest first.
        if !np_region.is_empty() {
            let np_speed = (speed * 0.5).max(10.0);
            for j in (0..top_layers).rev() {
                let off = j as f64 * h;
                let surface = |q: Pt| -> Option<(f64, f64)> {
                    let t = grid.sample_top(q)?;
                    let zz = t - off;
                    let bead = if j + 1 == top_layers {
                        let planar_top = ((t - n * h + h * 0.5) / h + 1e-9).floor().max(0.0) * h;
                        (zz - planar_top).clamp(h * 0.4, h * 2.0)
                    } else {
                        h
                    };
                    Some((zz, bead))
                };
                out.next_layer(SegmentRole::NonPlanarTop);
                for i in (0..walls).rev() {
                    for c in geom2d::inset(&np_region, w * 0.5 + pitch * i as f64).iter().flatten() {
                        let mut ring = rotate_to_nearest(c, out.pos);
                        ring.push(ring[0]);
                        let path = drape(&ring, spacing, &surface);
                        out.nonplanar(&path, &grid, off, w, np_speed * if i == 0 { 0.8 } else { 1.0 }, fan_max, aux);
                    }
                }
                let fill = geom2d::inset(&np_region, w * 0.5 + pitch * (walls as f64 - 0.5));
                if top_pattern == "concentric" {
                    for ring_idx in 0..512 {
                        let ring_region = geom2d::inset(&fill, pitch * ring_idx as f64);
                        if ring_region.is_empty() {
                            break;
                        }
                        for c in ring_region.iter().flatten() {
                            let mut ring = rotate_to_nearest(c, out.pos);
                            ring.push(ring[0]);
                            let path = drape(&ring, spacing, &surface);
                            out.nonplanar(&path, &grid, off, w, np_speed, fan_max, aux);
                        }
                    }
                } else {
                    let angle = if j.is_multiple_of(2) { 45f64 } else { -45f64 }.to_radians();
                    for line in geom2d::hatch(&fill, pitch, angle, 0.0) {
                        let path = drape(&line, spacing, &surface);
                        out.nonplanar(&path, &grid, off, w, np_speed, fan_max, aux);
                    }
                }
            }
        }

        let mut ir = empty_ir_with_tools(build_tool_table(machine, spec), out.segs);
        ir.diagnostics.findings = findings;
        Ok(ir)
    }
}

/// Top surface height of the body on a regular XY grid.
pub(crate) struct SurfaceGrid {
    x0: f64,
    y0: f64,
    cell: f64,
    nx: usize,
    ny: usize,
    /// Highest upward-facing surface per node (NaN outside the body's top view).
    top: Vec<f64>,
}

impl SurfaceGrid {
    fn rasterize(mesh: &TriMesh) -> Self {
        let (lo, hi) = mesh.bounds();
        let size = (hi[0] - lo[0]).max(hi[1] - lo[1]);
        let cell = (size / 300.0).clamp(0.4, 2.0);
        let x0 = lo[0] - cell;
        let y0 = lo[1] - cell;
        let nx = ((hi[0] - x0) / cell).ceil() as usize + 2;
        let ny = ((hi[1] - y0) / cell).ceil() as usize + 2;
        let mut top = vec![f64::NAN; nx * ny];
        for t in &mesh.triangles {
            let [a, b, c] = t.map(|i| mesh.positions[i as usize]);
            let nz = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
            if nz < 1e-12 {
                continue;
            }
            let i0 = (((a[0].min(b[0]).min(c[0])) - x0) / cell).floor().max(0.0) as usize;
            let i1 = ((((a[0].max(b[0]).max(c[0])) - x0) / cell).ceil() as usize).min(nx - 1);
            let j0 = (((a[1].min(b[1]).min(c[1])) - y0) / cell).floor().max(0.0) as usize;
            let j1 = ((((a[1].max(b[1]).max(c[1])) - y0) / cell).ceil() as usize).min(ny - 1);
            for j in j0..=j1 {
                let y = y0 + j as f64 * cell;
                for i in i0..=i1 {
                    let x = x0 + i as f64 * cell;
                    // Barycentric coordinates in XY.
                    let l1 = ((b[0] - x) * (c[1] - y) - (b[1] - y) * (c[0] - x)) / nz;
                    let l2 = ((c[0] - x) * (a[1] - y) - (c[1] - y) * (a[0] - x)) / nz;
                    let l3 = 1.0 - l1 - l2;
                    if l1 < -1e-9 || l2 < -1e-9 || l3 < -1e-9 {
                        continue;
                    }
                    let z = l1 * a[2] + l2 * b[2] + l3 * c[2];
                    let k = j * nx + i;
                    if top[k].is_nan() || top[k] < z {
                        top[k] = z;
                    }
                }
            }
        }
        Self { x0, y0, cell, nx, ny, top }
    }

    fn field<'a>(&self, values: &'a [f64]) -> GridField<'a> {
        GridField { x0: self.x0, y0: self.y0, cell: self.cell, nx: self.nx, ny: self.ny, values }
    }

    fn idx(&self, i: i64, j: i64) -> usize {
        if i < 0 || j < 0 || i >= self.nx as i64 || j >= self.ny as i64 {
            usize::MAX
        } else {
            j as usize * self.nx + i as usize
        }
    }

    fn top_at(&self, i: i64, j: i64) -> f64 {
        if i < 0 || j < 0 || i >= self.nx as i64 || j >= self.ny as i64 {
            return f64::NAN;
        }
        self.top[j as usize * self.nx + i as usize]
    }

    /// Bilinear top height; near the outline the defined neighbours are averaged.
    fn sample_top(&self, q: Pt) -> Option<f64> {
        let fx = (q[0] - self.x0) / self.cell;
        let fy = (q[1] - self.y0) / self.cell;
        let (i, j) = (fx.floor() as i64, fy.floor() as i64);
        let (u, v) = (fx - i as f64, fy - j as f64);
        let c = [
            (self.top_at(i, j), (1.0 - u) * (1.0 - v)),
            (self.top_at(i + 1, j), u * (1.0 - v)),
            (self.top_at(i, j + 1), (1.0 - u) * v),
            (self.top_at(i + 1, j + 1), u * v),
        ];
        if c.iter().all(|(z, _)| z.is_finite()) {
            return Some(c.iter().map(|(z, wt)| z * wt).sum());
        }
        let (sum, wsum) = c
            .iter()
            .filter(|(z, _)| z.is_finite())
            .fold((0.0, 0.0), |(s, ws), (z, wt)| (s + z * (wt + 1e-6), ws + wt + 1e-6));
        (wsum > 0.0).then_some(sum / wsum)
    }

    /// Highest top surface within `r` mm of the segment `a`-`b` (bounding box test).
    fn max_top_near(&self, a: Pt, b: Pt, r: f64) -> f64 {
        let i0 = ((a[0].min(b[0]) - r - self.x0) / self.cell).floor() as i64;
        let i1 = ((a[0].max(b[0]) + r - self.x0) / self.cell).ceil() as i64;
        let j0 = ((a[1].min(b[1]) - r - self.y0) / self.cell).floor() as i64;
        let j1 = ((a[1].max(b[1]) + r - self.y0) / self.cell).ceil() as i64;
        let mut m = f64::NEG_INFINITY;
        for j in j0.max(0)..=j1.min(self.ny as i64 - 1) {
            for i in i0.max(0)..=i1.min(self.nx as i64 - 1) {
                let t = self.top_at(i, j);
                if t > m {
                    m = t;
                }
            }
        }
        m
    }

    /// Per node: positive where the top surface may be printed non-planar. The value is the
    /// slope slack `tan(max) - |grad|`; nodes the head cannot reach get -1. Material of planar
    /// neighbours may stand `planar_extra` mm above the surface.
    fn nonplanar_field(&self, max_slope_deg: f64, envelope: &HeadEnvelope, planar_extra: f64) -> Vec<f64> {
        const MARGIN: f64 = 0.1;
        let tan_max = max_slope_deg.clamp(0.0, 80.0).to_radians().tan();
        let mut out = vec![-1.0; self.top.len()];
        if max_slope_deg <= 0.0 {
            return out;
        }
        let t_max = self.top.iter().copied().filter(|z| z.is_finite()).fold(f64::NEG_INFINITY, f64::max);
        let (guard, reach) = head_reach(envelope);
        // Highest surface around each node: planar material between nodes.
        let mut dilated = vec![f64::NAN; self.top.len()];
        for j in 0..self.ny as i64 {
            for i in 0..self.nx as i64 {
                let mut m = f64::NAN;
                for b in -1..=1 {
                    for a in -1..=1 {
                        let v = self.top_at(i + a, j + b);
                        if v.is_finite() && (m.is_nan() || m < v) {
                            m = v;
                        }
                    }
                }
                dilated[j as usize * self.nx + i as usize] = m;
            }
        }
        // True when material near node (i, j) that passes `consider` rises into the head.
        let blocked = |i: i64, j: i64, margin: f64, consider: &dyn Fn(i64, i64) -> bool, dilate: bool| -> bool {
            let t = self.top_at(i, j);
            let r = reach(t_max - t);
            let rc = (r / self.cell).ceil() as i64;
            for dj in -rc..=rc {
                for di in -rc..=rc {
                    let q = if dilate {
                        dilated.get(self.idx(i + di, j + dj)).copied().unwrap_or(f64::NAN)
                    } else {
                        self.top_at(i + di, j + dj)
                    };
                    if q.is_nan() || q <= t || !consider(i + di, j + dj) {
                        continue;
                    }
                    let (rx, ry) = (di as f64 * self.cell, dj as f64 * self.cell);
                    let dist = (rx * rx + ry * ry).sqrt();
                    // The pipeline measures to 1 mm cell centres, up to 0.75 mm off.
                    let quant = PIPELINE_CELL_MM * 0.75;
                    if dist + quant <= guard || dist > r {
                        continue;
                    }
                    let de = (dist - quant).max(guard);
                    let s = de / dist;
                    let allowed = envelope_bottom_z(rx * s, ry * s, de, envelope).unwrap_or(f64::INFINITY);
                    if q - t > allowed - margin {
                        return true;
                    }
                }
            }
            false
        };
        for j in 0..self.ny as i64 {
            for i in 0..self.nx as i64 {
                let t = self.top_at(i, j);
                if !t.is_finite() {
                    continue;
                }
                let d = |a: f64, b: f64, step: f64| -> Option<f64> {
                    match (a.is_finite(), b.is_finite()) {
                        (true, true) => Some((a - b) / (2.0 * step)),
                        _ => None,
                    }
                };
                let one = |a: f64| a.is_finite().then_some(a);
                let gx = d(self.top_at(i + 1, j), self.top_at(i - 1, j), self.cell)
                    .or_else(|| one(self.top_at(i + 1, j)).map(|a| (a - t) / self.cell))
                    .or_else(|| one(self.top_at(i - 1, j)).map(|a| (t - a) / self.cell))
                    .unwrap_or(0.0);
                let gy = d(self.top_at(i, j + 1), self.top_at(i, j - 1), self.cell)
                    .or_else(|| one(self.top_at(i, j + 1)).map(|a| (a - t) / self.cell))
                    .or_else(|| one(self.top_at(i, j - 1)).map(|a| (t - a) / self.cell))
                    .unwrap_or(0.0);
                let slack = tan_max - (gx * gx + gy * gy).sqrt();
                // Keep the field continuous (contours between nodes land midway): steep nodes keep
                // their negative slack, blocked ones get it mirrored.
                let k = j as usize * self.nx + i as usize;
                out[k] = if slack <= 0.0 {
                    slack.max(-1.0)
                } else if blocked(i, j, MARGIN, &|_, _| true, false) {
                    -slack.clamp(0.02, 1.0)
                } else {
                    slack
                };
            }
        }
        // Further passes: planar neighbours stand a little higher than the surface. Every node
        // dropped here becomes planar itself, so repeat until nothing changes.
        let r_max = (reach(f64::INFINITY) / self.cell).ceil() as i64 + 2;
        let mut dirty = vec![true; self.top.len()];
        for _ in 0..50 {
            let first = out.clone();
            // Contours run between nodes, so nodes next to a planar node count as planar too.
            let is_planar = |i: i64, j: i64| {
                !(i >= 0 && j >= 0 && (i as usize) < self.nx && (j as usize) < self.ny)
                    || first[j as usize * self.nx + i as usize] <= 0.0
            };
            let planar = |i: i64, j: i64| (-1..=1).any(|dj| (-1..=1).any(|di| is_planar(i + di, j + dj)));
            let mut dropped = Vec::new();
            for j in 0..self.ny as i64 {
                for i in 0..self.nx as i64 {
                    let k = j as usize * self.nx + i as usize;
                    if dirty[k] && first[k] > 0.0 && blocked(i, j, MARGIN + planar_extra, &planar, true) {
                        out[k] = -first[k].clamp(0.02, 1.0);
                        dropped.push((i, j));
                    }
                }
            }
            if dropped.is_empty() {
                break;
            }
            dirty.iter_mut().for_each(|d| *d = false);
            for (i, j) in dropped {
                for b in (j - r_max).max(0)..=(j + r_max).min(self.ny as i64 - 1) {
                    for a in (i - r_max).max(0)..=(i + r_max).min(self.nx as i64 - 1) {
                        dirty[b as usize * self.nx + a as usize] = true;
                    }
                }
            }
        }
        out
    }
}

/// Distance around the nozzle the pipeline ignores, and the search radius for material that
/// rises `rise` mm above the tip.
fn head_reach(envelope: &HeadEnvelope) -> (f64, Box<dyn Fn(f64) -> f64>) {
    match envelope {
        HeadEnvelope::ConeCylinder { nozzle_tip_radius_mm, cone_half_angle_deg, carriage_radius_mm, carriage_clearance_z_mm } => {
            let (r0, tan, rc, zc) = (*nozzle_tip_radius_mm, cone_half_angle_deg.to_radians().tan().max(0.05), *carriage_radius_mm, *carriage_clearance_z_mm);
            let guard = r0 + PIPELINE_CELL_MM * 0.75;
            (guard, Box::new(move |rise: f64| {
                if rise > zc { rc } else { (r0 + rise * tan + PIPELINE_CELL_MM).min(rc) }
            }))
        }
        HeadEnvelope::LayeredPolygon { slices } => {
            let r = slices
                .iter()
                .flat_map(|s| s.polygon_xy_mm.iter())
                .map(|p| (p[0] * p[0] + p[1] * p[1]).sqrt())
                .fold(0.0_f64, f64::max);
            (PIPELINE_CELL_MM * 1.5, Box::new(move |_| r))
        }
    }
}

/// Top view of the body: union of its upward-facing triangles.
fn footprint(mesh: &TriMesh) -> Region {
    use i_overlay::core::fill_rule::FillRule;
    use i_overlay::float::simplify::SimplifyShape;
    let tris: Vec<Path> = mesh
        .triangles
        .iter()
        .filter_map(|t| {
            let [a, b, c] = t.map(|i| mesh.positions[i as usize]);
            let nz = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
            (nz > 1e-9).then(|| vec![[a[0], a[1]], [b[0], b[1]], [c[0], c[1]]])
        })
        .collect();
    if tris.is_empty() {
        return Vec::new();
    }
    tris.simplify_shape(FillRule::NonZero)
}

/// Starts a closed contour at the vertex closest to `from`.
fn rotate_to_nearest(c: &[Pt], from: Option<[f64; 3]>) -> Vec<Pt> {
    let Some(f) = from else {
        return c.to_vec();
    };
    let best = (0..c.len())
        .min_by(|&a, &b| {
            let da = (c[a][0] - f[0]).powi(2) + (c[a][1] - f[1]).powi(2);
            let db = (c[b][0] - f[0]).powi(2) + (c[b][1] - f[1]).powi(2);
            da.total_cmp(&db)
        })
        .unwrap_or(0);
    let mut out = c[best..].to_vec();
    out.extend_from_slice(&c[..best]);
    out
}

/// Samples an XY polyline every `spacing` mm onto the surface and drops points that a straight
/// line through their neighbours already reproduces (within 0.01 mm in Z and bead height).
fn drape(path: &[Pt], spacing: f64, surface: &dyn Fn(Pt) -> Option<(f64, f64)>) -> Vec<([f64; 3], f64)> {
    let mut dense: Vec<([f64; 3], f64)> = Vec::new();
    for s in 0..path.len().saturating_sub(1) {
        let (a, b) = (path[s], path[s + 1]);
        let len = ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt();
        let steps = ((len / spacing).ceil() as usize).max(1);
        let first = if s == 0 { 0 } else { 1 };
        for k in first..=steps {
            let t = k as f64 / steps as f64;
            let q = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
            if let Some((z, bead)) = surface(q) {
                dense.push(([q[0], q[1], z], bead));
            }
        }
    }
    if dense.len() <= 2 {
        return dense;
    }
    let mut out = vec![dense[0]];
    let mut anchor = 0;
    for i in 1..dense.len() - 1 {
        // Can `anchor` connect straight to `i + 1`, covering every point in between?
        let (a, c) = (dense[anchor], dense[i + 1]);
        let fits = (anchor + 1..=i).all(|m| {
            let b = dense[m];
            let (ex, ey) = (c.0[0] - a.0[0], c.0[1] - a.0[1]);
            let l2 = ex * ex + ey * ey;
            let t = if l2 < 1e-12 { 0.0 } else { (((b.0[0] - a.0[0]) * ex + (b.0[1] - a.0[1]) * ey) / l2).clamp(0.0, 1.0) };
            let z = a.0[2] + (c.0[2] - a.0[2]) * t;
            let bead = a.1 + (c.1 - a.1) * t;
            let off_line = ((b.0[0] - a.0[0]) * ey - (b.0[1] - a.0[1]) * ex).abs() / l2.sqrt().max(1e-12);
            (z - b.0[2]).abs() < 0.01 && (bead - b.1).abs() < 0.01 && off_line < 0.01
        });
        if !fits {
            out.push(dense[i]);
            anchor = i;
        }
    }
    out.push(dense[dense.len() - 1]);
    out
}

struct Bead {
    w: f64,
    h: f64,
    fan: f64,
    aux: f64,
}

/// Collects segments and tracks the nozzle position.
struct Emitter {
    segs: Vec<Segment>,
    pos: Option<[f64; 3]>,
    tool: u8,
    temp: f64,
}

impl Emitter {
    fn travel(&mut self, to: [f64; 3], retract: bool) {
        self.segs.push(Segment {
            kind: SegmentKind::Travel,
            tool_id: self.tool,
            end_mm: to,
            width_mm: None,
            height_mm: None,
            speed_mm_s: 150.0,
            dwell_s: None,
            fan_part_pct: None,
            fan_aux_pct: None,
            nozzle_temp_c: Some(self.temp),
            retract,
            role: SegmentRole::Travel,
            flags: Vec::new(),
        });
        self.pos = Some(to);
    }

    fn next_layer(&mut self, role: SegmentRole) {
        if let Some(p) = self.pos {
            self.segs.push(layer_mark(self.tool, p, role));
        }
    }

    /// Planar travel to `to` (same layer), retracting on longer moves.
    fn move_planar(&mut self, to: [f64; 3]) {
        match self.pos {
            None => self.travel(to, false),
            Some(p) => {
                let d = ((to[0] - p[0]).powi(2) + (to[1] - p[1]).powi(2)).sqrt();
                if d > 1e-6 || (to[2] - p[2]).abs() > 1e-6 {
                    self.travel(to, d > RETRACT_MIN_MM);
                }
            }
        }
    }

    fn closed_planar(&mut self, pts: &[[f64; 3]], b: &Bead, speed: f64, role: SegmentRole) {
        if pts.len() < 3 {
            return;
        }
        self.move_planar(pts[0]);
        for q in pts[1..].iter().chain(std::iter::once(&pts[0])) {
            self.segs.push(extrude(self.tool, *q, b.w, b.h, speed, b.fan, b.aux, self.temp, role));
        }
        self.pos = Some(pts[0]);
    }

    fn open_planar(&mut self, pts: &[[f64; 3]], b: &Bead, speed: f64, role: SegmentRole) {
        if pts.len() < 2 {
            return;
        }
        self.move_planar(pts[0]);
        for q in &pts[1..] {
            self.segs.push(extrude(self.tool, *q, b.w, b.h, speed, b.fan, b.aux, self.temp, role));
        }
        self.pos = pts.last().copied();
    }

    /// Prints a draped path. Travels between paths lift above the surface nearby.
    #[allow(clippy::too_many_arguments)]
    fn nonplanar(&mut self, path: &[([f64; 3], f64)], grid: &SurfaceGrid, off: f64, w: f64, speed: f64, fan: f64, aux: f64) {
        if path.len() < 2 {
            return;
        }
        let start = path[0].0;
        match self.pos {
            None => self.travel(start, false),
            Some(p) => {
                let d = ((start[0] - p[0]).powi(2) + (start[1] - p[1]).powi(2)).sqrt();
                if d <= w * 2.5 {
                    // Neighbouring line: short hop over the surface.
                    let hop = p[2].max(start[2]) + 0.2;
                    if hop > p[2] + 1e-6 {
                        self.travel([p[0], p[1], hop], false);
                    }
                    self.travel([start[0], start[1], hop], false);
                    self.travel(start, false);
                } else {
                    let safe = grid.max_top_near([p[0], p[1]], [start[0], start[1]], 5.0) - off + LIFT_MM;
                    let safe = safe.max(p[2] + LIFT_MM).max(start[2] + LIFT_MM);
                    self.travel([p[0], p[1], safe], false);
                    self.travel([start[0], start[1], safe], true);
                    self.travel(start, false);
                }
            }
        }
        for (q, bead) in &path[1..] {
            self.segs.push(extrude(self.tool, *q, w, *bead, speed, fan, aux, self.temp, SegmentRole::NonPlanarTop));
        }
        self.pos = path.last().map(|p| p.0);
    }
}

