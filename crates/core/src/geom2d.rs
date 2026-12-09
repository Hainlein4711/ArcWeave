//! Planar polygon helpers for slicing: regions with holes, Boolean operations, insets,
//! polyline clipping, hatch lines and iso-contours of sampled fields.
//!
//! Boolean operations and offsets come from `i_overlay` (MIT OR Apache-2.0, pure Rust).
//! Regions are `i_overlay` shape lists: each shape is an outer contour (counter-clockwise)
//! followed by its holes (clockwise).

use std::collections::HashMap;

use i_overlay::core::fill_rule::FillRule;
use i_overlay::core::overlay_rule::OverlayRule;
use i_overlay::float::clip::FloatClip;
use i_overlay::float::simplify::SimplifyShape;
use i_overlay::float::single::SingleFloatOverlay;
use i_overlay::mesh::float::outline::offset::OutlineOffset;
use i_overlay::mesh::float::style::{LineJoin, OutlineStyle};
use i_overlay::string::clip::ClipRule;

pub type Pt = [f64; 2];
pub type Path = Vec<Pt>;
/// Shapes: each entry is `[outer, hole, hole, ...]`.
pub type Region = Vec<Vec<Path>>;

/// Turns loose closed contours (any orientation, holes as separate contours) into a region,
/// using the even-odd rule.
pub fn region_from_contours(contours: &[Path]) -> Region {
    let valid: Vec<Path> = contours.iter().filter(|c| c.len() >= 3).cloned().collect();
    if valid.is_empty() {
        return Vec::new();
    }
    valid.simplify_shape(FillRule::EvenOdd)
}

fn contours_of(r: &Region) -> Vec<Path> {
    r.iter().flatten().cloned().collect()
}

pub fn difference(a: &Region, b: &Region) -> Region {
    if a.is_empty() || b.is_empty() {
        return a.clone();
    }
    contours_of(a).overlay(&contours_of(b), OverlayRule::Difference, FillRule::EvenOdd)
}

pub fn intersection(a: &Region, b: &Region) -> Region {
    if a.is_empty() || b.is_empty() {
        return Vec::new();
    }
    contours_of(a).overlay(&contours_of(b), OverlayRule::Intersect, FillRule::EvenOdd)
}

pub fn union(a: &Region, b: &Region) -> Region {
    if a.is_empty() {
        return b.clone();
    }
    if b.is_empty() {
        return a.clone();
    }
    contours_of(a).overlay(&contours_of(b), OverlayRule::Union, FillRule::EvenOdd)
}

/// Shrinks a region by `d` mm (mitred corners). Parts narrower than `2 d` vanish.
pub fn inset(r: &Region, d: f64) -> Region {
    if r.is_empty() {
        return Vec::new();
    }
    if d.abs() < 1e-9 {
        return r.clone();
    }
    let style = OutlineStyle::new(-d).line_join(LineJoin::Miter(0.6));
    r.outline(&style)
}

/// Grows a region by `d` mm (shrinks for negative `d`) with rounded corners.
pub fn offset_round(r: &Region, d: f64) -> Region {
    if r.is_empty() {
        return Vec::new();
    }
    if d.abs() < 1e-9 {
        return r.clone();
    }
    let style = OutlineStyle::new(d).line_join(LineJoin::Round(0.3));
    r.outline(&style)
}

pub fn area(r: &Region) -> f64 {
    r.iter().flatten().map(|c| signed_area(c)).sum()
}

pub fn signed_area(c: &[Pt]) -> f64 {
    let n = c.len();
    0.5 * (0..n)
        .map(|i| c[i][0] * c[(i + 1) % n][1] - c[(i + 1) % n][0] * c[i][1])
        .sum::<f64>()
}

pub fn bbox(r: &Region) -> Option<(Pt, Pt)> {
    let mut it = r.iter().flatten().flatten();
    let first = *it.next()?;
    let (mut lo, mut hi) = (first, first);
    for p in it {
        lo = [lo[0].min(p[0]), lo[1].min(p[1])];
        hi = [hi[0].max(p[0]), hi[1].max(p[1])];
    }
    Some((lo, hi))
}

/// Parts of the open polylines that lie inside the region.
pub fn clip_paths(paths: &[Path], r: &Region) -> Vec<Path> {
    if paths.is_empty() || r.is_empty() {
        return Vec::new();
    }
    let rule = ClipRule {
        invert: false,
        boundary_included: false,
    };
    paths
        .clip_by(&contours_of(r), FillRule::EvenOdd, rule)
        .into_iter()
        .filter(|p| p.len() >= 2)
        .collect()
}

/// Parallel lines `spacing` mm apart at `angle_rad`, covering the region, clipped to it.
/// Lines are returned in sweep order, alternating direction (zig-zag order).
pub fn hatch(r: &Region, spacing: f64, angle_rad: f64, phase: f64) -> Vec<Path> {
    let Some((lo, hi)) = bbox(r) else {
        return Vec::new();
    };
    let (dx, dy) = (angle_rad.cos(), angle_rad.sin());
    // Normal of the lines.
    let (nx, ny) = (-dy, dx);
    let corners = [lo, [hi[0], lo[1]], hi, [lo[0], hi[1]]];
    let proj = |p: &Pt, ax: f64, ay: f64| p[0] * ax + p[1] * ay;
    let cmin = corners.iter().map(|p| proj(p, nx, ny)).fold(f64::INFINITY, f64::min);
    let cmax = corners.iter().map(|p| proj(p, nx, ny)).fold(f64::NEG_INFINITY, f64::max);
    let tmin = corners.iter().map(|p| proj(p, dx, dy)).fold(f64::INFINITY, f64::min) - 1.0;
    let tmax = corners.iter().map(|p| proj(p, dx, dy)).fold(f64::NEG_INFINITY, f64::max) + 1.0;
    let k0 = ((cmin - phase) / spacing).ceil() as i64;
    let k1 = ((cmax - phase) / spacing).floor() as i64;
    if k1 < k0 {
        return Vec::new();
    }
    let lines: Vec<Path> = (k0..=k1)
        .map(|k| {
            let c = phase + k as f64 * spacing;
            vec![[nx * c + dx * tmin, ny * c + dy * tmin], [nx * c + dx * tmax, ny * c + dy * tmax]]
        })
        .collect();
    // One clip call for all lines; pieces are sorted back by line and position along it.
    let mut keyed: Vec<(i64, f64, Path)> = clip_paths(&lines, r)
        .into_iter()
        .map(|mut p| {
            let first = p[0];
            let last = p[p.len() - 1];
            if (last[0] - first[0]) * dx + (last[1] - first[1]) * dy < 0.0 {
                p.reverse();
            }
            let mid = [(first[0] + last[0]) * 0.5, (first[1] + last[1]) * 0.5];
            let k = ((proj(&mid, nx, ny) - phase) / spacing).round() as i64;
            let t = proj(&p[0], dx, dy);
            (k, t, p)
        })
        .collect();
    keyed.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
    // Zig-zag: every other line runs backwards.
    let mut out = Vec::with_capacity(keyed.len());
    let mut i = 0;
    while i < keyed.len() {
        let k = keyed[i].0;
        let mut j = i;
        while j < keyed.len() && keyed[j].0 == k {
            j += 1;
        }
        let group: Vec<Path> = keyed[i..j].iter().map(|e| e.2.clone()).collect();
        if (k - k0).rem_euclid(2) == 1 {
            out.extend(group.into_iter().rev().map(|mut p| {
                p.reverse();
                p
            }));
        } else {
            out.extend(group);
        }
        i = j;
    }
    out
}

/// Scalar field sampled on a regular grid of nodes `(x0 + i * cell, y0 + j * cell)`.
/// Non-finite values count as outside.
#[derive(Debug, Clone)]
pub struct GridField<'a> {
    pub x0: f64,
    pub y0: f64,
    pub cell: f64,
    pub nx: usize,
    pub ny: usize,
    pub values: &'a [f64],
}

impl GridField<'_> {
    fn at(&self, i: i64, j: i64) -> f64 {
        if i < 0 || j < 0 || i >= self.nx as i64 || j >= self.ny as i64 {
            return -1.0;
        }
        let v = self.values[j as usize * self.nx + i as usize];
        if v.is_finite() { v } else { -1.0 }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum EdgeId {
    H(i64, i64),
    V(i64, i64),
}

/// Closed contours of `{field > 0}` (marching squares, linear interpolation), as a region.
/// Outside the grid the field counts as negative, so every contour closes.
pub fn iso_region(f: &GridField) -> Region {
    // Only the nodes around positive values matter.
    let (mut i0, mut i1, mut j0, mut j1) = (usize::MAX, 0usize, usize::MAX, 0usize);
    for j in 0..f.ny {
        for i in 0..f.nx {
            let v = f.values[j * f.nx + i];
            if v.is_finite() && v > 0.0 {
                i0 = i0.min(i);
                i1 = i1.max(i);
                j0 = j0.min(j);
                j1 = j1.max(j);
            }
        }
    }
    if i0 == usize::MAX {
        return Vec::new();
    }
    let (i0, j0) = (i0.saturating_sub(1), j0.saturating_sub(1));
    let (i1, j1) = ((i1 + 1).min(f.nx - 1), (j1 + 1).min(f.ny - 1));
    let (cnx, cny) = (i1 - i0 + 1, j1 - j0 + 1);
    let mut crop = Vec::with_capacity(cnx * cny);
    for j in j0..=j1 {
        crop.extend_from_slice(&f.values[j * f.nx + i0..=j * f.nx + i1]);
    }
    let cf = GridField {
        x0: f.x0 + i0 as f64 * f.cell,
        y0: f.y0 + j0 as f64 * f.cell,
        cell: f.cell,
        nx: cnx,
        ny: cny,
        values: &crop,
    };
    iso_region_full(&cf)
}

fn iso_region_full(f: &GridField) -> Region {
    let mut next: HashMap<EdgeId, (EdgeId, Pt)> = HashMap::new();
    let pos = |i: i64, j: i64| [f.x0 + i as f64 * f.cell, f.y0 + j as f64 * f.cell];
    let cross = |a: Pt, b: Pt, va: f64, vb: f64| {
        let t = (va / (va - vb)).clamp(0.0, 1.0);
        [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
    };
    for j in -1..f.ny as i64 {
        for i in -1..f.nx as i64 {
            // Corners counter-clockwise: bl, br, tr, tl.
            let c = [(i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1)];
            let v = c.map(|(a, b)| f.at(a, b));
            let inside = v.map(|x| x > 0.0);
            if inside.iter().all(|&b| b) || inside.iter().all(|&b| !b) {
                continue;
            }
            // Edges counter-clockwise: bottom, right, top, left (edge k from corner k to k+1).
            let ids = [
                EdgeId::H(i, j),
                EdgeId::V(i + 1, j),
                EdgeId::H(i, j + 1),
                EdgeId::V(i, j),
            ];
            let mut crossings: Vec<(usize, bool, Pt)> = Vec::new(); // (edge, in->out, point)
            for k in 0..4 {
                let (a, b) = (k, (k + 1) % 4);
                if inside[a] != inside[b] {
                    let p = cross(pos(c[a].0, c[a].1), pos(c[b].0, c[b].1), v[a], v[b]);
                    crossings.push((k, inside[a], p));
                }
            }
            let saddle = crossings.len() == 4;
            let center_in = saddle && v.iter().sum::<f64>() > 0.0;
            let m = crossings.len();
            for s in 0..m {
                let (e_out, in_to_out, p) = crossings[s];
                if !in_to_out {
                    continue;
                }
                // Pair with the next (centre inside) or previous out->in crossing.
                let partner = if center_in {
                    (1..m).map(|d| (s + d) % m).find(|&t| !crossings[t].1)
                } else {
                    (1..m).map(|d| (s + m - d) % m).find(|&t| !crossings[t].1)
                };
                if let Some(t) = partner {
                    next.insert(ids[e_out], (ids[crossings[t].0], p));
                }
            }
        }
    }
    // Chain segments into loops.
    let mut contours: Vec<Path> = Vec::new();
    let mut keys: Vec<EdgeId> = next.keys().copied().collect();
    keys.sort_by_key(|k| match *k {
        EdgeId::H(a, b) => (0, b, a),
        EdgeId::V(a, b) => (1, b, a),
    });
    for start in keys {
        if !next.contains_key(&start) {
            continue;
        }
        let mut loop_pts = Vec::new();
        let mut cur = start;
        while let Some((to, p)) = next.remove(&cur) {
            loop_pts.push(p);
            cur = to;
            if cur == start {
                break;
            }
        }
        if loop_pts.len() >= 3 {
            contours.push(dedup(loop_pts));
        }
    }
    region_from_contours(&contours)
}

fn dedup(pts: Path) -> Path {
    let mut out: Path = Vec::with_capacity(pts.len());
    for p in pts {
        if out
            .last()
            .is_none_or(|q: &Pt| (q[0] - p[0]).abs() > 1e-9 || (q[1] - p[1]).abs() > 1e-9)
        {
            out.push(p);
        }
    }
    out
}

/// True when the point lies inside the region (even-odd over all contours).
pub fn contains(r: &Region, p: Pt) -> bool {
    let mut inside = false;
    for c in r.iter().flatten() {
        let n = c.len();
        let mut j = n - 1;
        for i in 0..n {
            let (a, b) = (c[i], c[j]);
            if (a[1] > p[1]) != (b[1] > p[1])
                && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0]
            {
                inside = !inside;
            }
            j = i;
        }
    }
    inside
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(c: Pt, s: f64) -> Path {
        vec![
            [c[0] - s, c[1] - s],
            [c[0] + s, c[1] - s],
            [c[0] + s, c[1] + s],
            [c[0] - s, c[1] + s],
        ]
    }

    #[test]
    fn region_with_hole_insets_and_clips() {
        let mut hole = square([0.0, 0.0], 2.0);
        hole.reverse();
        let r = region_from_contours(&[square([0.0, 0.0], 10.0), hole.clone()]);
        assert!((area(&r) - (400.0 - 16.0)).abs() < 1e-6);
        let i = inset(&r, 1.0);
        assert!((area(&i) - (324.0 - 36.0)).abs() < 1e-3, "{}", area(&i));
        let lines = hatch(&r, 1.0, 0.0, 0.5);
        // y = -9.5 .. 9.5: 20 lines, 4 of them cut in two by the hole.
        assert_eq!(lines.len(), 24);
        let total: f64 = lines.iter().map(|l| (l[1][0] - l[0][0]).abs()).sum();
        assert!((total - (20.0 * 20.0 - 4.0 * 4.0)).abs() < 1e-6, "{total}");
    }

    #[test]
    fn iso_region_of_disc_field() {
        let (n, cell) = (41usize, 0.5);
        let values: Vec<f64> = (0..n * n)
            .map(|k| {
                let (i, j) = ((k % n) as f64, (k / n) as f64);
                let (x, y) = (i * cell - 10.0, j * cell - 10.0);
                25.0 - (x * x + y * y) // disc of radius 5
            })
            .collect();
        let f = GridField { x0: -10.0, y0: -10.0, cell, nx: n, ny: n, values: &values };
        let r = iso_region(&f);
        assert_eq!(r.len(), 1);
        let a = area(&r);
        assert!((a - std::f64::consts::PI * 25.0).abs() < 0.5, "{a}");
        assert!(contains(&r, [0.0, 0.0]));
        assert!(!contains(&r, [6.0, 0.0]));
    }

    #[test]
    fn iso_region_keeps_holes() {
        let (n, cell) = (41usize, 0.5);
        let values: Vec<f64> = (0..n * n)
            .map(|k| {
                let (i, j) = ((k % n) as f64, (k / n) as f64);
                let (x, y) = (i * cell - 10.0, j * cell - 10.0);
                let r2 = x * x + y * y;
                (64.0 - r2).min(r2 - 9.0) // ring 3..8
            })
            .collect();
        let f = GridField { x0: -10.0, y0: -10.0, cell, nx: n, ny: n, values: &values };
        let r = iso_region(&f);
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].len(), 2);
        let want = std::f64::consts::PI * (64.0 - 9.0);
        assert!((area(&r) - want).abs() < 1.0, "{}", area(&r));
    }
}
