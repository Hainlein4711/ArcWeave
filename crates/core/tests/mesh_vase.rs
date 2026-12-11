//! `mesh-vase` on real SolidCraft `model.mesh` fixtures.

use std::collections::BTreeMap;

use arcweave_core::mesh::TriMesh;
use arcweave_core::model::{
    GeometryInput, GeometryRole, OutputTarget, ProjectSpec, SCHEMA_VERSION, SafetyOptions,
    SegmentKind, SegmentRole, Severity, ToolAssignment, ToolpathIR,
};
use arcweave_core::{find_machine_preset, find_material_preset, run_pipeline};
use serde_json::{Value, json};

fn mesh(name: &str) -> TriMesh {
    let path = format!(
        "{}/tests/fixtures/solidcraft_{name}.json",
        env!("CARGO_MANIFEST_DIR")
    );
    TriMesh::from_model_mesh_json(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn spec(name: &str, params: &[(&str, Value)]) -> ProjectSpec {
    let m = mesh(name);
    let mut p = BTreeMap::new();
    for (k, v) in params {
        p.insert((*k).to_string(), v.clone());
    }
    ProjectSpec {
        schema_version: SCHEMA_VERSION.into(),
        project_name: Some(name.into()),
        generator_id: "mesh-vase".into(),
        params: p,
        geometry_inputs: Some(vec![GeometryInput::Mesh {
            role: GeometryRole::Body,
            body: Some(name.into()),
            positions_mm: m.positions,
            triangles: m.triangles,
        }]),
        machine_profile_id: "generic-klipper".into(),
        plate_type: None,
        tool_assignments: vec![ToolAssignment {
            tool_id: 0,
            material_profile_id: "pla".into(),
            temp_offset_c: 0.0,
            flow_multiplier: 1.0,
        }],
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
    ir.diagnostics
        .findings
        .iter()
        .filter(|f| f.severity == Severity::Error)
        .map(|f| format!("{}: {}", f.code, f.message))
        .collect()
}

fn wall_points(ir: &ToolpathIR) -> Vec<[f64; 3]> {
    ir.segments
        .iter()
        .filter(|s| {
            s.kind == SegmentKind::Extrude
                && matches!(s.role, SegmentRole::Wall | SegmentRole::NonPlanarWall)
        })
        .map(|s| s.end_mm)
        .collect()
}

fn plate_center() -> [f64; 2] {
    let ir = run(&spec("zyl_005", &[("bottom_layers", json!(0))]));
    let pts = wall_points(&ir);
    let n = pts.len() as f64;
    [
        pts.iter().map(|p| p[0]).sum::<f64>() / n,
        pts.iter().map(|p| p[1]).sum::<f64>() / n,
    ]
}

#[test]
fn cylinder_wall_sits_half_a_line_inside_the_surface() {
    let s = spec(
        "zyl_005",
        &[
            ("line_width_mm", json!(0.6)),
            ("layer_height_mm", json!(0.2)),
        ],
    );
    let ir = run(&s);
    assert!(errors(&ir).is_empty(), "{:?}", errors(&ir));
    let c = plate_center();
    let pts = wall_points(&ir);
    assert!(pts.len() > 10_000);
    for p in &pts {
        let r = ((p[0] - c[0]).powi(2) + (p[1] - c[1]).powi(2)).sqrt();
        assert!((r - 19.7).abs() < 0.08, "radius {r} at {p:?}");
    }
    // Planar spiral: Z never decreases and ends at the body top.
    assert!(pts.windows(2).all(|w| w[1][2] >= w[0][2] - 1e-9));
    let top = pts.last().unwrap()[2];
    assert!((top - 40.0).abs() <= 0.2 + 1e-6, "top {top}");
    assert!(ir.segments.iter().any(|s| s.role == SegmentRole::Bottom));
}

#[test]
fn is_deterministic() {
    let s = spec("gehaeuse_005", &[]);
    assert_eq!(run(&s), run(&s));
}

#[test]
fn box_with_hole_reports_ignored_hole_and_keeps_square_corners() {
    let ir = run(&spec("kasten_005", &[("bottom_layers", json!(0))]));
    assert!(errors(&ir).is_empty(), "{:?}", errors(&ir));
    assert!(
        ir.diagnostics
            .findings
            .iter()
            .any(|f| f.code == "mesh_holes_ignored")
    );
    let pts = wall_points(&ir);
    let (mut minx, mut maxx) = (f64::INFINITY, f64::NEG_INFINITY);
    for p in &pts {
        minx = minx.min(p[0]);
        maxx = maxx.max(p[0]);
    }
    assert!((maxx - minx - 39.5).abs() < 0.05, "width {}", maxx - minx);
}

#[test]
fn filleted_housing_follows_rounded_top() {
    let ir = run(&spec("gehaeuse_005", &[("layer_height_mm", json!(0.24))]));
    assert!(errors(&ir).is_empty(), "{:?}", errors(&ir));
    let pts = wall_points(&ir);
    let width_at = |z0: f64| {
        let row: Vec<_> = pts.iter().filter(|p| (p[2] - z0).abs() < 0.12).collect();
        let lo = row.iter().map(|p| p[0]).fold(f64::INFINITY, f64::min);
        let hi = row.iter().map(|p| p[0]).fold(f64::NEG_INFINITY, f64::max);
        hi - lo
    };
    // Straight side at 20 mm, pulled in by the r 12 top fillet near 39 mm.
    assert!((width_at(20.0) - 119.4).abs() < 0.1, "{}", width_at(20.0));
    assert!(width_at(39.0) < 112.0, "{}", width_at(39.0));
}

#[test]
fn wave_makes_nonplanar_wall() {
    let ir = run(&spec(
        "zyl_005",
        &[
            ("wave_amplitude_mm", json!(1.0)),
            ("wave_count", json!(4)),
            ("nonplanar_start_z_mm", json!(5.0)),
        ],
    ));
    assert!(errors(&ir).is_empty(), "{:?}", errors(&ir));
    assert!(
        ir.segments
            .iter()
            .any(|s| s.role == SegmentRole::NonPlanarWall)
    );
}

#[test]
fn torus_prints_outer_skin() {
    let ir = run(&spec("torus_005", &[("bottom_layers", json!(0))]));
    assert!(errors(&ir).is_empty(), "{:?}", errors(&ir));
    let c = plate_center();
    let max_r = wall_points(&ir)
        .iter()
        .map(|p| ((p[0] - c[0]).powi(2) + (p[1] - c[1]).powi(2)).sqrt())
        .fold(0.0, f64::max);
    assert!((max_r - 39.7).abs() < 0.1, "{max_r}");
}

#[test]
fn missing_mesh_is_a_clear_error() {
    let mut s = spec("zyl_005", &[]);
    s.geometry_inputs = None;
    let machine = find_machine_preset("generic-klipper").unwrap();
    let pla = find_material_preset("pla").unwrap();
    let err = run_pipeline(&s, &machine, &[pla]).unwrap_err().to_string();
    assert!(err.contains("mesh"), "{err}");
}

#[test]
fn brim_rings_surround_the_first_layer() {
    let ir = run(&spec(
        "zyl_005",
        &[("line_width_mm", json!(0.6)), ("layer_height_mm", json!(0.2)), ("brim_width_mm", json!(4.0))],
    ));
    assert!(errors(&ir).is_empty(), "{:?}", errors(&ir));
    let c = plate_center();
    let extrudes: Vec<_> = ir.segments.iter().filter(|s| s.kind == SegmentKind::Extrude).collect();
    let brim: Vec<_> = extrudes.iter().filter(|s| s.role == SegmentRole::Skirt).collect();
    assert!(brim.len() > 100, "{}", brim.len());
    // The brim comes first, lies on the first layer and fills the band outside the cylinder (r 20).
    assert!(extrudes.iter().take(brim.len()).all(|s| s.role == SegmentRole::Skirt));
    let radii: Vec<f64> = brim.iter().map(|s| ((s.end_mm[0] - c[0]).powi(2) + (s.end_mm[1] - c[1]).powi(2)).sqrt()).collect();
    assert!(brim.iter().all(|s| (s.end_mm[2] - 0.2).abs() < 1e-9));
    let (rmin, rmax) = radii.iter().fold((f64::MAX, f64::MIN), |a, r| (a.0.min(*r), a.1.max(*r)));
    assert!((rmin - 20.3).abs() < 0.1, "{rmin}");
    assert!(rmax > 23.9 && rmax < 24.6, "{rmax}");
    // Printed outside-in: the last ring hugs the body.
    assert!((radii.last().unwrap() - 20.3).abs() < 0.1);

    // Without the field nothing changes.
    let plain = run(&spec("zyl_005", &[("line_width_mm", json!(0.6)), ("layer_height_mm", json!(0.2))]));
    assert!(!plain.segments.iter().any(|s| s.role == SegmentRole::Skirt));
}
