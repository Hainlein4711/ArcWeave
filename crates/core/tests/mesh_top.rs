//! `mesh-nonplanar-top` on synthetic and real SolidCraft meshes.

use std::collections::BTreeMap;

use arcweave_core::mesh::TriMesh;
use arcweave_core::model::{
    GeometryInput, GeometryRole, OutputTarget, ProjectSpec, SCHEMA_VERSION, SafetyOptions,
    SegmentKind, SegmentRole, Severity, ToolAssignment, ToolpathIR,
};
use arcweave_core::{find_machine_preset, find_material_preset, run_pipeline};
use serde_json::{Value, json};

fn fixture(name: &str) -> TriMesh {
    let path = format!("{}/tests/fixtures/solidcraft_{name}.json", env!("CARGO_MANIFEST_DIR"));
    TriMesh::from_model_mesh_json(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// Closed solid over [-sx, sx] x [-sy, sy] with top z = f(x, y) and a flat bottom at z = 0.
fn heightfield_solid(sx: f64, sy: f64, n: usize, f: impl Fn(f64, f64) -> f64) -> TriMesh {
    let m = n; // nodes per side
    let mut positions = Vec::new();
    let idx = |i: usize, j: usize, top: bool| (if top { 0 } else { m * m } + j * m + i) as u32;
    for top in [true, false] {
        for j in 0..m {
            for i in 0..m {
                let x = -sx + 2.0 * sx * i as f64 / (m - 1) as f64;
                let y = -sy + 2.0 * sy * j as f64 / (m - 1) as f64;
                positions.push([x, y, if top { f(x, y) } else { 0.0 }]);
            }
        }
    }
    let mut triangles = Vec::new();
    for j in 0..m - 1 {
        for i in 0..m - 1 {
            let (a, b, c, d) = (idx(i, j, true), idx(i + 1, j, true), idx(i + 1, j + 1, true), idx(i, j + 1, true));
            triangles.push([a, b, c]);
            triangles.push([a, c, d]);
            let (a, b, c, d) = (idx(i, j, false), idx(i + 1, j, false), idx(i + 1, j + 1, false), idx(i, j + 1, false));
            triangles.push([a, c, b]);
            triangles.push([a, d, c]);
        }
    }
    // Side walls along the boundary, walking counter-clockwise seen from above.
    let mut ring = Vec::new();
    for i in 0..m - 1 { ring.push((i, 0)); }
    for j in 0..m - 1 { ring.push((m - 1, j)); }
    for i in (1..m).rev() { ring.push((i, m - 1)); }
    for j in (1..m).rev() { ring.push((0, j)); }
    for k in 0..ring.len() {
        let (p, q) = (ring[k], ring[(k + 1) % ring.len()]);
        let (pt, qt, pb, qb) = (idx(p.0, p.1, true), idx(q.0, q.1, true), idx(p.0, p.1, false), idx(q.0, q.1, false));
        triangles.push([pb, qb, qt]);
        triangles.push([pb, qt, pt]);
    }
    let mesh = TriMesh { positions, triangles };
    mesh.validate().unwrap();
    mesh
}

fn dome() -> TriMesh {
    use std::f64::consts::PI;
    heightfield_solid(30.0, 20.0, 41, |x, y| 10.0 + 4.0 * (PI * x / 60.0).cos() * (PI * y / 40.0).cos())
}

fn spec(m: TriMesh, params: &[(&str, Value)]) -> ProjectSpec {
    let mut p = BTreeMap::new();
    for (k, v) in params {
        p.insert((*k).to_string(), v.clone());
    }
    ProjectSpec {
        schema_version: SCHEMA_VERSION.into(),
        project_name: Some("t".into()),
        generator_id: "mesh-nonplanar-top".into(),
        params: p,
        geometry_inputs: Some(vec![GeometryInput::Mesh {
            role: GeometryRole::Body,
            body: Some("t".into()),
            positions_mm: m.positions,
            triangles: m.triangles,
        }]),
        machine_profile_id: "generic-klipper".into(),
        plate_type: None,
        tool_assignments: vec![ToolAssignment { tool_id: 0, material_profile_id: "pla".into(), temp_offset_c: 0.0, flow_multiplier: 1.0 }],
        output_target: OutputTarget::Gcode,
        safety: SafetyOptions::default(),
    }
}

fn run(s: &ProjectSpec) -> ToolpathIR {
    let machine = find_machine_preset("generic-klipper").unwrap();
    let pla = find_material_preset("pla").unwrap();
    run_pipeline(s, &machine, &[pla]).unwrap()
}

fn errors(ir: &ToolpathIR) -> Vec<String> {
    ir.diagnostics.findings.iter().filter(|f| f.severity == Severity::Error).map(|f| format!("{}: {}", f.code, f.message)).take(5).collect()
}

fn summary(ir: &ToolpathIR) -> String {
    let count = |r: SegmentRole| ir.segments.iter().filter(|s| s.kind == SegmentKind::Extrude && s.role == r).count();
    format!(
        "segs {} wall {} infill {} bottom {} np {} findings {:?}",
        ir.segments.len(), count(SegmentRole::Wall), count(SegmentRole::Infill), count(SegmentRole::Bottom), count(SegmentRole::NonPlanarTop),
        ir.diagnostics.findings.iter().filter(|f| f.severity != Severity::Error).map(|f| f.code.clone()).collect::<Vec<_>>()
    )
}

#[test]
fn dome_gets_nonplanar_top_without_collisions() {
    let ir = run(&spec(dome(), &[]));
    println!("{}", summary(&ir));
    assert!(errors(&ir).is_empty(), "{:?}", errors(&ir));
    let np: Vec<_> = ir.segments.iter().filter(|s| s.kind == SegmentKind::Extrude && s.role == SegmentRole::NonPlanarTop).collect();
    assert!(!np.is_empty());
    // The skin follows the dome: top points near the crown sit at 14 mm, at the edge lower.
    let zmax = np.iter().map(|s| s.end_mm[2]).fold(f64::MIN, f64::max);
    assert!((zmax - 14.0).abs() < 0.05, "{zmax}");
    let zmin = np.iter().map(|s| s.end_mm[2]).fold(f64::MAX, f64::min);
    assert!(zmin < 11.0, "{zmin}");
}

#[test]
fn solidcraft_bodies_run_without_errors() {
    for name in ["gehaeuse_005", "kasten_005", "torus_005"] {
        let ir = run(&spec(fixture(name), &[("layer_height_mm", json!(0.3)), ("line_width_mm", json!(0.5))]));
        println!("{name}: {}", summary(&ir));
        assert!(errors(&ir).is_empty(), "{name}: {:?}", errors(&ir));
        assert!(ir.segments.iter().any(|s| s.role == SegmentRole::NonPlanarTop), "{name}");
    }
}

#[test]
fn step_keeps_head_clear_of_the_higher_level() {
    // Two flat levels, 10 mm and 20 mm, joined by a steep ramp.
    let m = heightfield_solid(25.0, 15.0, 51, |x, _| 15.0 + 5.0 * (x / 0.5).clamp(-1.0, 1.0));
    let ir = run(&spec(m, &[]));
    println!("{}", summary(&ir));
    assert!(errors(&ir).is_empty(), "{:?}", errors(&ir));
    // Both levels get non-planar (here: flat) top layers, but not next to the ramp's foot.
    let np: Vec<_> = ir.segments.iter().filter(|s| s.kind == SegmentKind::Extrude && s.role == SegmentRole::NonPlanarTop).collect();
    assert!(np.iter().any(|s| s.end_mm[2] > 19.9));
    assert!(np.iter().any(|s| s.end_mm[2] < 10.1));
    let x0 = 125.0; // plate centre
    assert!(np.iter().filter(|s| s.end_mm[2] < 10.1).all(|s| s.end_mm[0] < x0 - 2.0));
}

#[test]
fn zero_slope_prints_a_planar_top() {
    let ir = run(&spec(dome(), &[("max_top_slope_deg", json!(0))]));
    assert!(errors(&ir).is_empty(), "{:?}", errors(&ir));
    assert!(!ir.segments.iter().any(|s| s.role == SegmentRole::NonPlanarTop));
    assert!(ir.diagnostics.findings.iter().any(|f| f.code == "mesh_no_nonplanar_top"));
}

#[test]
fn lowest_skin_layer_fills_the_staircase() {
    let ir = run(&spec(dome(), &[]));
    let h = 0.2;
    let beads: Vec<f64> = ir.segments.iter().filter(|s| s.role == SegmentRole::NonPlanarTop).filter_map(|s| s.height_mm).collect();
    assert!(beads.iter().all(|b| (h * 0.4 - 1e-9..=h * 2.0 + 1e-9).contains(b)));
    assert!(beads.iter().any(|b| (b - h).abs() > 0.03), "first skin layer should vary");
}

#[test]
fn deterministic() {
    let a = run(&spec(dome(), &[("top_layers", json!(2))]));
    let b = run(&spec(dome(), &[("top_layers", json!(2))]));
    assert_eq!(a.segments, b.segments);
}

fn mesh_volume(m: &TriMesh) -> f64 {
    m.triangles.iter().map(|t| {
        let [a, b, c] = t.map(|i| m.positions[i as usize]);
        (a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0]) + a[2] * (b[0] * c[1] - b[1] * c[0])) / 6.0
    }).sum()
}

fn extruded_volume(ir: &ToolpathIR) -> f64 {
    let mut cur = [0.0; 3];
    let mut v = 0.0;
    for s in &ir.segments {
        if s.kind == SegmentKind::Extrude {
            let d = ((s.end_mm[0] - cur[0]).powi(2) + (s.end_mm[1] - cur[1]).powi(2) + (s.end_mm[2] - cur[2]).powi(2)).sqrt();
            v += arcweave_core::pipeline::cross_section_area_mm2(s.width_mm.unwrap(), s.height_mm.unwrap()) * d;
        }
        if s.kind != SegmentKind::LayerMark { cur = s.end_mm; }
    }
    v
}

#[test]
fn full_infill_matches_body_volume() {
    for (name, m) in [("dome", dome()), ("gehaeuse", fixture("gehaeuse_005"))] {
        let body = mesh_volume(&m);
        let ir = run(&spec(m, &[("infill_percent", json!(100))]));
        let printed = extruded_volume(&ir);
        println!("{name}: body {body:.0} mm3, printed {printed:.0} mm3, ratio {:.3}", printed / body);
        assert!((printed / body - 1.0).abs() < 0.03, "{name}");
    }
}
