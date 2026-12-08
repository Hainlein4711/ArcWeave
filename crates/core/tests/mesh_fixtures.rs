//! Planar sections of real `model.mesh` replies captured from SolidCraft 0.58 (tolerance 0.05 mm).

use std::f64::consts::PI;
use std::time::Instant;

use arcweave_core::mesh::TriMesh;

fn load(name: &str) -> TriMesh {
    let path = format!(
        "{}/tests/fixtures/solidcraft_{name}.json",
        env!("CARGO_MANIFEST_DIR")
    );
    let raw = std::fs::read_to_string(&path).unwrap();
    TriMesh::from_model_mesh_json(&raw).unwrap()
}

fn areas(mesh: &TriMesh, z: f64) -> Vec<f64> {
    let mut a: Vec<f64> = mesh
        .section_at(z)
        .unwrap()
        .contours
        .iter()
        .map(|c| c.signed_area_mm2())
        .collect();
    a.sort_by(|x, y| y.partial_cmp(x).unwrap());
    a
}

fn close(actual: f64, expected: f64, rel: f64) -> bool {
    (actual - expected).abs() <= expected.abs() * rel
}

#[test]
fn cylinder_r20_section_is_one_disc() {
    let m = load("zyl_005");
    let a = areas(&m, 20.0);
    assert_eq!(a.len(), 1);
    assert!(close(a[0], PI * 400.0, 0.002), "{a:?}");
}

#[test]
fn box_with_hole_has_outer_ccw_and_hole_cw() {
    let m = load("kasten_005");
    let a = areas(&m, 15.0);
    assert_eq!(a.len(), 2, "{a:?}");
    assert!(close(a[0], 1600.0, 1e-9), "{a:?}");
    assert!(close(a[1], -PI * 64.0, 0.01), "{a:?}");
}

#[test]
fn torus_midplane_has_two_rings() {
    let m = load("torus_005");
    let a = areas(&m, 10.0);
    assert_eq!(a.len(), 2, "{a:?}");
    assert!(close(a[0], PI * 1600.0, 0.002), "{a:?}");
    assert!(close(a[1], -PI * 400.0, 0.002), "{a:?}");
}

#[test]
fn filleted_housing_matches_rounded_rectangle() {
    let m = load("gehaeuse_005");
    let a = areas(&m, 20.0);
    assert_eq!(a.len(), 1, "{a:?}");
    let expected = 120.0 * 80.0 - 4.0 * (64.0 - PI * 16.0);
    assert!(close(a[0], expected, 0.001), "{a:?} vs {expected}");
}

/// Laufzeitmessung: `cargo test -p arcweave-core --release --test mesh_fixtures -- --ignored --nocapture`
#[test]
#[ignore]
fn timing_full_stacks() {
    for name in ["kasten_005", "zyl_005", "gehaeuse_005", "torus_005"] {
        let raw = std::fs::read_to_string(format!(
            "{}/tests/fixtures/solidcraft_{name}.json",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap();
        let t0 = Instant::now();
        let m = TriMesh::from_model_mesh_json(&raw).unwrap();
        let t1 = Instant::now();
        let stack = m.section_stack(0.1, 0.2).unwrap();
        let t2 = Instant::now();
        let pts: usize = stack
            .iter()
            .flat_map(|s| &s.contours)
            .map(|c| c.points_mm.len())
            .sum();
        println!(
            "{name}: {} tris, parse {:.1} ms, {} layers / {} contour pts in {:.1} ms",
            m.triangles.len(),
            (t1 - t0).as_secs_f64() * 1e3,
            stack.len(),
            pts,
            (t2 - t1).as_secs_f64() * 1e3
        );
    }
}
