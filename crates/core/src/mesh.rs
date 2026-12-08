//! Triangle meshes from CAD hosts and planar slicing (Etappe-0-Spike).
//!
//! The mesh format matches SolidCraft's read-only `model.mesh` command:
//! `{"positions": [[x, y, z], ...], "triangles": [[a, b, c], ...]}` in millimetres,
//! corners shared between triangles, triangles wound counter-clockwise seen from outside.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::error::CoreError;

/// Indexed triangle mesh in millimetres.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TriMesh {
    pub positions: Vec<[f64; 3]>,
    pub triangles: Vec<[u32; 3]>,
}

/// One closed contour of a planar section, ordered so that material lies on the left
/// (outer boundaries counter-clockwise, holes clockwise, seen from +Z).
#[derive(Debug, Clone, PartialEq)]
pub struct Contour {
    pub points_mm: Vec<[f64; 3]>,
}

impl Contour {
    /// Signed XY area in mm² (positive for outer boundaries, negative for holes).
    pub fn signed_area_mm2(&self) -> f64 {
        let n = self.points_mm.len();
        let mut acc = 0.0;
        for i in 0..n {
            let a = self.points_mm[i];
            let b = self.points_mm[(i + 1) % n];
            acc += a[0] * b[1] - b[0] * a[1];
        }
        acc * 0.5
    }

    /// Closed XY perimeter in mm.
    pub fn perimeter_mm(&self) -> f64 {
        let n = self.points_mm.len();
        (0..n)
            .map(|i| {
                let a = self.points_mm[i];
                let b = self.points_mm[(i + 1) % n];
                ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt()
            })
            .sum()
    }
}

/// All contours of one planar section at height `z_mm`.
#[derive(Debug, Clone, PartialEq)]
pub struct Section {
    pub z_mm: f64,
    pub contours: Vec<Contour>,
}

impl TriMesh {
    /// Parses the JSON reply of SolidCraft's `model.mesh` (extra fields are ignored).
    pub fn from_model_mesh_json(raw: &str) -> Result<Self, CoreError> {
        let mesh: TriMesh = serde_json::from_str(raw)
            .map_err(|e| CoreError::InvalidSpec(format!("invalid mesh JSON: {e}")))?;
        mesh.validate()?;
        Ok(mesh)
    }

    /// Checks indices, finiteness and that every edge is shared by exactly two triangles.
    pub fn validate(&self) -> Result<(), CoreError> {
        let n = self.positions.len() as u32;
        if self.triangles.is_empty() {
            return Err(CoreError::InvalidSpec("mesh has no triangles".into()));
        }
        if self.positions.iter().flatten().any(|v| !v.is_finite()) {
            return Err(CoreError::InvalidSpec(
                "mesh has non-finite coordinates".into(),
            ));
        }
        let mut edges: HashMap<(u32, u32), i32> = HashMap::with_capacity(self.triangles.len() * 2);
        for tri in &self.triangles {
            if tri.iter().any(|&i| i >= n) {
                return Err(CoreError::InvalidSpec(
                    "mesh triangle index out of range".into(),
                ));
            }
            for (a, b) in [(tri[0], tri[1]), (tri[1], tri[2]), (tri[2], tri[0])] {
                // +1 for a→b, -1 for b→a: a closed, consistently wound mesh sums to 0 per edge.
                let (key, dir) = if a < b { ((a, b), 1) } else { ((b, a), -1) };
                *edges.entry(key).or_insert(0) += dir;
            }
        }
        if let Some(((a, b), _)) = edges.iter().find(|(_, s)| **s != 0) {
            return Err(CoreError::InvalidSpec(format!(
                "mesh is not closed or not consistently wound (edge {a}-{b})"
            )));
        }
        Ok(())
    }

    /// Axis-aligned bounds `(min, max)` in mm.
    pub fn bounds(&self) -> ([f64; 3], [f64; 3]) {
        let mut min = [f64::INFINITY; 3];
        let mut max = [f64::NEG_INFINITY; 3];
        for p in &self.positions {
            for k in 0..3 {
                min[k] = min[k].min(p[k]);
                max[k] = max[k].max(p[k]);
            }
        }
        (min, max)
    }

    /// Intersects the mesh with the plane `Z = z_mm`.
    ///
    /// Vertices lying exactly on the plane count as above it (symbolic perturbation), so every
    /// crossed triangle yields one segment between two edge points and contours close exactly.
    pub fn section_at(&self, z_mm: f64) -> Result<Section, CoreError> {
        let above = |i: u32| self.positions[i as usize][2] >= z_mm;
        // start edge key → (end edge key)
        let mut next: HashMap<(u32, u32), (u32, u32)> = HashMap::new();

        for tri in &self.triangles {
            let s = [above(tri[0]), above(tri[1]), above(tri[2])];
            if s[0] == s[1] && s[1] == s[2] {
                continue;
            }
            let mut down = None; // edge going above → below
            let mut up = None; // edge going below → above
            for k in 0..3 {
                let (a, b) = (tri[k], tri[(k + 1) % 3]);
                match (s[k], s[(k + 1) % 3]) {
                    (true, false) => down = Some(edge_key(a, b)),
                    (false, true) => up = Some(edge_key(a, b)),
                    _ => {}
                }
            }
            let (Some(down), Some(up)) = (down, up) else {
                continue;
            };
            // With outward CCW winding, walking from the down-edge to the up-edge keeps the
            // material on the left in the section plane.
            if next.insert(down, up).is_some() {
                return Err(CoreError::InvalidSpec(format!(
                    "mesh is not manifold at Z={z_mm:.3} mm"
                )));
            }
        }

        let mut contours = Vec::new();
        // Deterministic start order.
        let mut starts: Vec<(u32, u32)> = next.keys().copied().collect();
        starts.sort_unstable();
        for start in starts {
            if !next.contains_key(&start) {
                continue;
            }
            let mut pts = Vec::new();
            let mut cur = start;
            loop {
                pts.push(self.edge_point(cur, z_mm));
                let Some(n) = next.remove(&cur) else {
                    return Err(CoreError::InvalidSpec(format!(
                        "open section contour at Z={z_mm:.3} mm"
                    )));
                };
                if n == start {
                    break;
                }
                cur = n;
            }
            dedup_closed(&mut pts, 1e-9);
            if pts.len() >= 3 {
                contours.push(Contour { points_mm: pts });
            }
        }
        Ok(Section { z_mm, contours })
    }

    /// Sections at `first_z_mm, first_z_mm + layer_height_mm, …` up to the mesh top.
    pub fn section_stack(
        &self,
        first_z_mm: f64,
        layer_height_mm: f64,
    ) -> Result<Vec<Section>, CoreError> {
        if layer_height_mm.is_nan() || layer_height_mm <= 0.0 {
            return Err(CoreError::InvalidParameter {
                field: "layer_height_mm".into(),
                reason: "must be > 0".into(),
            });
        }
        let (_, max) = self.bounds();
        let mut out = Vec::new();
        let mut i = 0usize;
        loop {
            let z = first_z_mm + i as f64 * layer_height_mm;
            if z >= max[2] {
                break;
            }
            out.push(self.section_at(z)?);
            i += 1;
        }
        Ok(out)
    }

    fn edge_point(&self, (a, b): (u32, u32), z: f64) -> [f64; 3] {
        let pa = self.positions[a as usize];
        let pb = self.positions[b as usize];
        let dz = pb[2] - pa[2];
        let t = if dz.abs() < 1e-15 {
            0.5
        } else {
            ((z - pa[2]) / dz).clamp(0.0, 1.0)
        };
        [pa[0] + (pb[0] - pa[0]) * t, pa[1] + (pb[1] - pa[1]) * t, z]
    }
}

fn edge_key(a: u32, b: u32) -> (u32, u32) {
    if a < b { (a, b) } else { (b, a) }
}

fn dedup_closed(pts: &mut Vec<[f64; 3]>, eps: f64) {
    let close = |p: &[f64; 3], q: &[f64; 3]| (p[0] - q[0]).abs() < eps && (p[1] - q[1]).abs() < eps;
    pts.dedup_by(|a, b| close(a, b));
    while pts.len() > 1 && close(&pts[0], pts.last().unwrap()) {
        pts.pop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cube(size: f64) -> TriMesh {
        let s = size;
        let positions = vec![
            [0.0, 0.0, 0.0],
            [s, 0.0, 0.0],
            [s, s, 0.0],
            [0.0, s, 0.0],
            [0.0, 0.0, s],
            [s, 0.0, s],
            [s, s, s],
            [0.0, s, s],
        ];
        let triangles = vec![
            [0, 2, 1],
            [0, 3, 2], // bottom (-Z)
            [4, 5, 6],
            [4, 6, 7], // top (+Z)
            [0, 1, 5],
            [0, 5, 4], // -Y
            [1, 2, 6],
            [1, 6, 5], // +X
            [2, 3, 7],
            [2, 7, 6], // +Y
            [3, 0, 4],
            [3, 4, 7], // -X
        ];
        TriMesh {
            positions,
            triangles,
        }
    }

    #[test]
    fn cube_section_is_one_ccw_square() {
        let m = cube(10.0);
        m.validate().unwrap();
        let sec = m.section_at(5.0).unwrap();
        assert_eq!(sec.contours.len(), 1);
        let c = &sec.contours[0];
        assert!(
            (c.signed_area_mm2() - 100.0).abs() < 1e-9,
            "area {}",
            c.signed_area_mm2()
        );
        assert!((c.perimeter_mm() - 40.0).abs() < 1e-9);
    }

    #[test]
    fn section_through_vertices_stays_closed() {
        // Octahedron: four vertices lie exactly on Z = 0.
        let m = TriMesh {
            positions: vec![
                [1.0, 0.0, 0.0],
                [0.0, 1.0, 0.0],
                [-1.0, 0.0, 0.0],
                [0.0, -1.0, 0.0],
                [0.0, 0.0, 1.0],
                [0.0, 0.0, -1.0],
            ],
            triangles: vec![
                [0, 1, 4],
                [1, 2, 4],
                [2, 3, 4],
                [3, 0, 4],
                [1, 0, 5],
                [2, 1, 5],
                [3, 2, 5],
                [0, 3, 5],
            ],
        };
        m.validate().unwrap();
        let sec = m.section_at(0.0).unwrap();
        assert_eq!(sec.contours.len(), 1);
        assert!((sec.contours[0].signed_area_mm2() - 2.0).abs() < 1e-9);
        // On-plane vertices count as above: the bottom face gives no contour,
        // the top face gives the section just below it.
        assert!(cube(10.0).section_at(0.0).unwrap().contours.is_empty());
        assert_eq!(cube(10.0).section_at(10.0).unwrap().contours.len(), 1);
    }

    #[test]
    fn rejects_open_mesh() {
        let mut m = cube(10.0);
        m.triangles.pop();
        assert!(m.validate().is_err());
    }

    #[test]
    fn stack_is_deterministic() {
        let m = cube(10.0);
        let a = m.section_stack(0.1, 0.2).unwrap();
        let b = m.section_stack(0.1, 0.2).unwrap();
        assert_eq!(a, b);
        assert_eq!(a.len(), 50);
    }
}
