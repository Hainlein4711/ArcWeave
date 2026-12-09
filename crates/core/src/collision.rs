use std::collections::HashMap;

use crate::model::HeadEnvelope;

/// Sparse 2D heightfield over XY storing the highest printed Z coordinate per cell.
#[derive(Debug, Clone)]
pub struct HeightField {
    cell_size_mm: f64,
    cells: HashMap<(i32, i32), f64>,
    /// Highest Z per block of `BLOCK` x `BLOCK` cells, so clearance queries can skip whole
    /// blocks that lie entirely below the nozzle.
    blocks: HashMap<(i32, i32), f64>,
}

const BLOCK: i32 = 8;

/// Material at most this far above the nozzle tip is skipped. The envelope never reaches below
/// the tip, so such material can lower the clearance by at most this amount, well inside the
/// -0.05 mm collision threshold. Skipping it keeps solid layers (material at tip height
/// everywhere) from forcing a full scan of the head footprint on every segment.
const IGNORE_ABOVE_TIP_MM: f64 = 0.02;

fn block_of(k: (i32, i32)) -> (i32, i32) {
    (k.0.div_euclid(BLOCK), k.1.div_euclid(BLOCK))
}

impl HeightField {
    pub fn new(cell_size_mm: f64) -> Self {
        Self {
            cell_size_mm: cell_size_mm.max(0.25),
            cells: HashMap::new(),
            blocks: HashMap::new(),
        }
    }

    fn key(&self, x: f64, y: f64) -> (i32, i32) {
        (
            (x / self.cell_size_mm).floor() as i32,
            (y / self.cell_size_mm).floor() as i32,
        )
    }

    /// Records extruded material along a 3D line segment from `start` to `end`.
    pub fn record_segment(&mut self, start: [f64; 3], end: [f64; 3], width_mm: f64) {
        let dx = end[0] - start[0];
        let dy = end[1] - start[1];
        let len_xy = (dx * dx + dy * dy).sqrt();
        let steps = ((len_xy / (self.cell_size_mm * 0.5)).ceil() as usize).max(1);
        let radius_cells = ((width_mm * 0.5) / self.cell_size_mm).floor() as i32;

        for i in 0..=steps {
            let t = i as f64 / steps as f64;
            let x = start[0] + dx * t;
            let y = start[1] + dy * t;
            let z = start[2] + (end[2] - start[2]) * t;
            let (cx, cy) = self.key(x, y);
            for ox in -radius_cells..=radius_cells {
                for oy in -radius_cells..=radius_cells {
                    let k = (cx + ox, cy + oy);
                    let entry = self.cells.entry(k).or_insert(f64::NEG_INFINITY);
                    if z > *entry {
                        *entry = z;
                        let b = self.blocks.entry(block_of(k)).or_insert(f64::NEG_INFINITY);
                        if z > *b {
                            *b = z;
                        }
                    }
                }
            }
        }
    }

    /// Evaluates minimum vertical clearance (in mm) between already-deposited material
    /// and the print head envelope positioned at `(x, y, z)`.
    /// A negative return value indicates a collision.
    pub fn evaluate_head_clearance(&self, x: f64, y: f64, z: f64, envelope: &HeadEnvelope) -> f64 {
        if self.cells.is_empty() {
            return f64::INFINITY;
        }

        let max_radius = match envelope {
            HeadEnvelope::ConeCylinder {
                nozzle_tip_radius_mm,
                carriage_radius_mm,
                ..
            } => nozzle_tip_radius_mm.max(*carriage_radius_mm),
            HeadEnvelope::LayeredPolygon { slices } => slices
                .iter()
                .flat_map(|s| s.polygon_xy_mm.iter())
                .map(|p| (p[0] * p[0] + p[1] * p[1]).sqrt())
                .fold(0.0_f64, f64::max),
        };

        let search_cells = (max_radius / self.cell_size_mm).ceil() as i32 + 1;
        let (cx, cy) = self.key(x, y);
        let mut min_clearance = f64::INFINITY;

        let (x0, x1) = (cx - search_cells, cx + search_cells);
        let (y0, y1) = (cy - search_cells, cy + search_cells);
        let (b0, b1) = (block_of((x0, y0)), block_of((x1, y1)));
        for bx in b0.0..=b1.0 {
            for by in b0.1..=b1.1 {
                // A block whose highest material is not above the nozzle tip holds no candidate
                // cell: the envelope never reaches below the tip (see `IGNORE_ABOVE_TIP_MM`).
                match self.blocks.get(&(bx, by)) {
                    Some(&bz) if bz > z + IGNORE_ABOVE_TIP_MM => {}
                    _ => continue,
                }
                for ix in (bx * BLOCK).max(x0)..=((bx + 1) * BLOCK - 1).min(x1) {
                    for iy in (by * BLOCK).max(y0)..=((by + 1) * BLOCK - 1).min(y1) {
                        min_clearance =
                            min_clearance.min(self.cell_clearance(ix, iy, x, y, z, envelope));
                    }
                }
            }
        }

        min_clearance
    }

    /// Clearance between the head at `(x, y, z)` and the material in cell `(ix, iy)`.
    fn cell_clearance(&self, ix: i32, iy: i32, x: f64, y: f64, z: f64, envelope: &HeadEnvelope) -> f64 {
        let Some(&mat_z) = self.cells.get(&(ix, iy)) else {
            return f64::INFINITY;
        };
        if mat_z <= z + IGNORE_ABOVE_TIP_MM {
            return f64::INFINITY;
        }
        let cell_x = (ix as f64 + 0.5) * self.cell_size_mm;
        let cell_y = (iy as f64 + 0.5) * self.cell_size_mm;
        let rel_x = cell_x - x;
        let rel_y = cell_y - y;
        let dist_xy = (rel_x * rel_x + rel_y * rel_y).sqrt();

        // Ignore the immediate active nozzle zone + grid quantization radius.
        let tip_guard = match envelope {
            HeadEnvelope::ConeCylinder {
                nozzle_tip_radius_mm,
                ..
            } => nozzle_tip_radius_mm + self.cell_size_mm * 0.75,
            HeadEnvelope::LayeredPolygon { .. } => self.cell_size_mm * 1.5,
        };
        if dist_xy <= tip_guard {
            return f64::INFINITY;
        }

        match envelope_bottom_z(rel_x, rel_y, dist_xy, envelope) {
            Some(envelope_z) => (z + envelope_z) - mat_z,
            None => f64::INFINITY,
        }
    }
}

/// Steepest path slope (degrees above horizontal) the nozzle flank tolerates when the
/// head moves along a sloped strand.
///
/// `probe_dir_xy` points from the nozzle tip towards the material that rises above the tip:
/// backwards along the travel direction for a descending strand (the strand just laid down),
/// forwards for an ascending one (the sloped layer underneath). A sloped surface at angle `a`
/// reaches height `d * tan(a)` at distance `d`; the flank sits at `bottom_z(d)`. The limit is the
/// angle at which both meet.
///
/// * `ConeCylinder`: the cone is self-similar, so the limit is `90 deg - cone_half_angle_deg`
///   in every direction (the carriage cylinder is covered by the heightfield check).
/// * `LayeredPolygon`: only the lowest slice (the nozzle tip block) is considered, using its
///   reach along `probe_dir_xy`. Higher slices are left to the heightfield, because an infinite
///   slope plane would overstate their risk for short sloped features.
///
/// Returns `None` when no limit applies (e.g. degenerate envelope or zero direction).
pub fn flank_slope_limit_deg(envelope: &HeadEnvelope, probe_dir_xy: [f64; 2]) -> Option<f64> {
    match envelope {
        HeadEnvelope::ConeCylinder {
            cone_half_angle_deg, ..
        } => {
            let limit = 90.0 - cone_half_angle_deg.clamp(0.0, 89.0);
            Some(limit)
        }
        HeadEnvelope::LayeredPolygon { slices } => {
            let len = (probe_dir_xy[0] * probe_dir_xy[0] + probe_dir_xy[1] * probe_dir_xy[1]).sqrt();
            if len < 1e-9 {
                return None;
            }
            let ux = probe_dir_xy[0] / len;
            let uy = probe_dir_xy[1] / len;
            let lowest = slices
                .iter()
                .filter(|s| s.z_above_tip_mm > 0.0 && s.polygon_xy_mm.len() >= 3)
                .min_by(|a, b| a.z_above_tip_mm.total_cmp(&b.z_above_tip_mm))?;
            if !point_in_polygon(0.0, 0.0, &lowest.polygon_xy_mm) {
                return None;
            }
            const STEP_MM: f64 = 0.05;
            const MAX_REACH_MM: f64 = 200.0;
            let mut reach = 0.0;
            while reach < MAX_REACH_MM {
                let next = reach + STEP_MM;
                if !point_in_polygon(ux * next, uy * next, &lowest.polygon_xy_mm) {
                    break;
                }
                reach = next;
            }
            if reach < 1e-6 {
                return None;
            }
            Some(lowest.z_above_tip_mm.atan2(reach).to_degrees())
        }
    }
}

pub(crate) fn envelope_bottom_z(rel_x: f64, rel_y: f64, dist_xy: f64, envelope: &HeadEnvelope) -> Option<f64> {
    match envelope {
        HeadEnvelope::ConeCylinder {
            nozzle_tip_radius_mm,
            cone_half_angle_deg,
            carriage_radius_mm,
            carriage_clearance_z_mm,
        } => {
            if dist_xy > *carriage_radius_mm {
                return None;
            }
            if dist_xy <= *nozzle_tip_radius_mm {
                return Some(0.0);
            }
            let tan_angle = cone_half_angle_deg.to_radians().tan().max(0.05);
            let cone_z = (dist_xy - nozzle_tip_radius_mm) / tan_angle;
            Some(cone_z.min(*carriage_clearance_z_mm))
        }
        HeadEnvelope::LayeredPolygon { slices } => {
            let mut lowest_z: Option<f64> = None;
            for slice in slices {
                if point_in_polygon(rel_x, rel_y, &slice.polygon_xy_mm) {
                    lowest_z = Some(match lowest_z {
                        Some(prev) => prev.min(slice.z_above_tip_mm),
                        None => slice.z_above_tip_mm,
                    });
                }
            }
            lowest_z
        }
    }
}

fn point_in_polygon(px: f64, py: f64, poly: &[[f64; 2]]) -> bool {
    if poly.len() < 3 {
        return false;
    }
    let mut inside = false;
    let mut j = poly.len() - 1;
    for i in 0..poly.len() {
        let xi = poly[i][0];
        let yi = poly[i][1];
        let xj = poly[j][0];
        let yj = poly[j][1];
        let intersect = ((yi > py) != (yj > py))
            && (px < (xj - xi) * (py - yi) / ((yj - yi).abs().max(1e-12) * (yj - yi).signum()) + xi);
        if intersect {
            inside = !inside;
        }
        j = i;
    }
    inside
}

