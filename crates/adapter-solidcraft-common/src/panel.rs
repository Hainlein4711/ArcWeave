use arcweave_core::model::Severity;

use crate::DiagnosticsPayload;

pub const PANEL: &str = "arcweave-diagnostics";

#[derive(Debug, Clone, PartialEq)]
pub enum Cell {
    Text(String),
    Number(f64),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Summary {
    pub data: Vec<(String, Cell)>,
    pub findings: usize,
}

fn severity_label(s: Severity) -> &'static str {
    match s {
        Severity::Info => "Info",
        Severity::Warning => "Warning",
        Severity::Error => "Error",
    }
}

pub fn build_data(payload: &DiagnosticsPayload) -> Summary {
    let mut data = Vec::new();
    let s = &payload.summary;
    let b = &s.bounds_mm;
    let dx = (b.max[0] - b.min[0]).max(0.0);
    let dy = (b.max[1] - b.min[1]).max(0.0);
    let dz = (b.max[2] - b.min[2]).max(0.0);

    let mut row = 0usize;
    if payload.findings.is_empty() {
        data.push(("/checks/0/id".into(), Cell::Text("ok:0".into())));
        data.push(("/checks/0/code".into(), Cell::Text("PREFLIGHT".into())));
        data.push(("/checks/0/severity".into(), Cell::Text("OK".into())));
        data.push((
            "/checks/0/detail".into(),
            Cell::Text("No head collisions or flow/overhang issues found".into()),
        ));
        row += 1;
    } else {
        for (i, f) in payload.findings.iter().take(32).enumerate() {
            let prefix = format!("/checks/{i}");
            data.push((format!("{prefix}/id"), Cell::Text(format!("f:{i}:{}", f.code))));
            data.push((format!("{prefix}/code"), Cell::Text(f.code.clone())));
            data.push((
                format!("{prefix}/severity"),
                Cell::Text(severity_label(f.severity).into()),
            ));
            data.push((format!("{prefix}/detail"), Cell::Text(f.message.clone())));
            row += 1;
        }
    }

    let bounds_prefix = format!("/checks/{row}");
    data.push((format!("{bounds_prefix}/id"), Cell::Text("bounds:0".into())));
    data.push((format!("{bounds_prefix}/code"), Cell::Text("BOUNDS".into())));
    data.push((format!("{bounds_prefix}/severity"), Cell::Text("Info".into())));
    data.push((
        format!("{bounds_prefix}/detail"),
        Cell::Text(format!(
            "{dx:.1} x {dy:.1} x {dz:.1} mm | min layer {:.1} s",
            s.min_layer_time_s
        )),
    ));

    data.push((
        "/summary/state".into(),
        Cell::Text(if payload.ok {
            "Ready to print".into()
        } else {
            "Check warnings/errors".into()
        }),
    ));
    data.push((
        "/summary/setup".into(),
        Cell::Text(format!(
            "{} | {} | {}",
            payload.generator_id, payload.machine_id, payload.material_id
        )),
    ));
    data.push((
        "/summary/stats".into(),
        Cell::Text(format!(
            "{} segs | {:.1} min | {:.1} g | {:.1} mm3/s max",
            s.segment_count,
            s.estimated_time_s / 60.0,
            s.total_filament_g,
            s.max_volumetric_flow_mm3_s
        )),
    ));

    Summary {
        data,
        findings: payload.findings.len(),
    }
}

pub fn stale_data() -> Vec<(String, Cell)> {
    vec![(
        "/summary/state".into(),
        Cell::Text("Design changed - click Refresh".into()),
    )]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{PluginParams, build_spec_and_profiles, run_diagnostics};

    #[test]
    fn builds_arcweave_diagnostics_panel_data() {
        let params = PluginParams::default();
        let (spec, machine, materials, derived) =
            build_spec_and_profiles(&params, None, None, None, None).unwrap();
        let payload = run_diagnostics(&spec, &machine, &materials, derived).unwrap();
        let s = build_data(&payload);
        assert!(s.data.iter().any(|(k, _)| k == "/summary/state"));
        assert!(s.data.iter().any(|(k, _)| k == "/summary/setup"));
        assert!(s.data.iter().any(|(k, _)| k == "/summary/stats"));
        assert!(s.data.iter().any(|(k, _)| k == "/checks/0/code"));
        assert_eq!(stale_data().len(), 1);
    }
}
