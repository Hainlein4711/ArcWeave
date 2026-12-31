wit_bindgen::generate!({
    path: "../adapter-solidcraft-common/wit",
    world: "panel-plugin",
});

use arcweave_core::{MachineProfile, ProjectSpec, find_machine_preset, run_pipeline};
use arcweave_solidcraft_common::panel;
use arcweave_solidcraft_common::preview::{
    PREVIEW_SKETCH_NAME, PreviewOptions, build_preview, preview_offset, round_point,
};
use arcweave_solidcraft_common::{
    is_mesh_generator, PluginParams, attach_body_mesh, build_spec_and_profiles, encode_spec_note,
    mesh_body_name, mesh_request, parse_design_bounds, parse_sketch_outline,
    parse_spec_from_notes_json, run_diagnostics, with_next_step, EXPORTER_HINT, EXPORTER_URL,
};
use craft::plugin::types::{Datum, FieldFailure, PluginError, Value as Cell};
use craft::plugin::{commands, control, log, ui, user_storage};
use exports::craft::plugin::entry::Guest;
use exports::craft::plugin::ui_provider;
use serde_json::{Value, json};

const MAX_USER_PROFILE_BYTES: usize = 48 * 1024;

struct ArcWeaveCommandPlugin;

impl Guest for ArcWeaveCommandPlugin {
    fn execute(entry: String, params: String) -> Result<String, PluginError> {
        match entry.as_str() {
            "configure" => handle_configure(&params),
            "diagnostics" => handle_diagnostics(&params),
            "diagnostics-panel" => handle_diagnostics_panel(),
            "diagnostics-changed" => handle_diagnostics_changed(),
            "save-machine-profile" => handle_save_machine_profile(&params),
            "preview" => handle_preview(&params),
            other => Err(invalid_input("entry", format!("unknown entry '{other}'"))),
        }
    }
}

fn handle_configure(raw_params: &str) -> Result<String, PluginError> {
    let params = PluginParams::from_json_str(raw_params).map_err(|e| invalid_input("params", e))?;
    if control::cancelled() {
        return Err(PluginError::Cancelled);
    }
    control::progress(0.15, "Reading SolidCraft design state");

    let saved_spec = read_saved_spec();
    let design_bounds = if params.use_design_dimensions.unwrap_or(false) {
        read_design_bounds()
    } else {
        None
    };
    let sketch_outline = read_sketch_outline(params.sketch_name.as_deref());

    let custom_machine = load_custom_machine(params.machine_preset.as_deref())?;
    control::progress(0.45, "Generating non-planar toolpath & diagnostics");

    let (mut spec, machine, materials, derived) = build_spec_and_profiles(
        &params,
        design_bounds,
        saved_spec.as_ref(),
        custom_machine,
        sketch_outline,
    )
    .map_err(|e| invalid_input("params", e))?;
    load_body_mesh(&mut spec, &params)?;

    let payload = run_diagnostics(&spec, &machine, &materials, derived)
        .map_err(|e| invalid_input("params", e))?;

    control::progress(0.85, "Saving ArcWeave specification in design");
    let storage_args = json!({ "document": payload.spec }).to_string();
    commands::run("storage.set", &storage_args)?;
    let note_text = encode_spec_note(&payload.spec).map_err(|e| invalid_input("note", e))?;
    let existing_note_id = commands::run("note.list", "{}")
        .ok()
        .and_then(|raw| parse_spec_from_notes_json(&raw))
        .map(|(id, _)| id)
        .filter(|id| !id.is_null());
    if let Some(note_id) = existing_note_id {
        let update_args = json!({
            "note": note_id,
            "text": note_text,
            "hidden": true,
        })
        .to_string();
        commands::run("note.update", &update_args)?;
    } else {
        let add_args = json!({
            "anchor": [0.0, 0.0, 0.0],
            "text": note_text,
            "hidden": true,
        })
        .to_string();
        commands::run("note.add", &add_args)?;
    }

    log::log(
        log::Level::Info,
        &format!(
            "ArcWeave configured '{}' ({} segments, ok={}). Next: run ArcWeave › preview, then File › Export › ArcWeave Non-Planar G-code / 3MF (requires companion plugin ArcWeave Exporter: https://workshop.solidcraft.io/plugin/hainlein/arcweave-export).",
            payload.generator_id, payload.summary.segment_count, payload.ok
        ),
    );
    control::progress(1.0, "Done");
    let panel_summary = panel::build_data(&payload);
    let _ = ui::set_data(panel::PANEL, &to_data(panel_summary.data));

    reply_with_next_step(serde_json::to_value(&payload))
}

/// The reply as JSON text with `next_step` naming ArcWeave Exporter.
fn reply_with_next_step(value: serde_json::Result<Value>) -> Result<String, PluginError> {
    let value = value.map_err(|e| invalid_input("reply", e))?;
    Ok(with_next_step(value).to_string())
}

fn handle_diagnostics(raw_params: &str) -> Result<String, PluginError> {
    let params = PluginParams::from_json_str(raw_params).map_err(|e| invalid_input("params", e))?;
    if control::cancelled() {
        return Err(PluginError::Cancelled);
    }

    let saved_spec = read_saved_spec();
    let design_bounds = if params.use_design_dimensions.unwrap_or(false) {
        read_design_bounds()
    } else {
        None
    };
    let sketch_outline = read_sketch_outline(params.sketch_name.as_deref());

    let custom_machine = load_custom_machine(
        params
            .machine_preset
            .as_deref()
            .or_else(|| saved_spec.as_ref().map(|s| s.machine_profile_id.as_str())),
    )?;

    let (mut spec, machine, materials, derived) = build_spec_and_profiles(
        &params,
        design_bounds,
        saved_spec.as_ref(),
        custom_machine,
        sketch_outline,
    )
    .map_err(|e| invalid_input("params", e))?;
    load_body_mesh(&mut spec, &params)?;

    let payload = run_diagnostics(&spec, &machine, &materials, derived)
        .map_err(|e| invalid_input("params", e))?;

    log::log(
        log::Level::Info,
        &format!("ArcWeave diagnostics done. {EXPORTER_HINT} {EXPORTER_URL}"),
    );
    let panel_summary = panel::build_data(&payload);
    let _ = ui::set_data(panel::PANEL, &to_data(panel_summary.data));
    reply_with_next_step(serde_json::to_value(&payload))
}

fn handle_save_machine_profile(raw_params: &str) -> Result<String, PluginError> {
    let args: Value = serde_json::from_str(raw_params).map_err(|e| invalid_input("params", e))?;
    let profile_raw = args
        .get("profile_json")
        .and_then(|v| v.as_str())
        .ok_or_else(|| invalid_input("profile_json", "expected JSON string of MachineProfile"))?;

    let profile: MachineProfile =
        serde_json::from_str(profile_raw).map_err(|e| invalid_input("profile_json", e))?;

    let compact = serde_json::to_string(&profile).map_err(|e| invalid_input("profile_json", e))?;
    if compact.len() > MAX_USER_PROFILE_BYTES {
        return Err(PluginError::LimitExceeded(
            "machine profile exceeds 48 KiB user-storage budget".to_string(),
        ));
    }

    let key = format!("machine:{}", profile.id);
    user_storage::set(&key, &compact)?;

    log::log(
        log::Level::Info,
        &format!("ArcWeave saved user machine profile '{}'", profile.id),
    );

    Ok(json!({
        "saved_id": profile.id,
        "name": profile.name,
        "dialect": profile.dialect,
    })
    .to_string())
}

/// Draws the generated toolpath into the design as coloured 3D brush strokes in one 3D sketch
/// ("ArcWeave Preview"), replacing the preview of an earlier run.
fn handle_preview(raw_params: &str) -> Result<String, PluginError> {
    let args: Value = if raw_params.trim().is_empty() {
        json!({})
    } else {
        serde_json::from_str(raw_params).map_err(|e| invalid_input("params", e))?
    };
    let num = |key: &str| args.get(key).and_then(Value::as_f64).filter(|v| v.is_finite());
    let flag = |key: &str, default: bool| args.get(key).and_then(Value::as_bool).unwrap_or(default);

    control::progress(0.05, "Removing the previous preview");
    let removed = remove_previous_preview()?;
    if flag("remove_only", false) {
        control::progress(1.0, "Done");
        return Ok(json!({ "removed": removed, "strokes": 0 }).to_string());
    }

    let params = PluginParams::default();
    let saved_spec = read_saved_spec();
    let custom_machine =
        load_custom_machine(saved_spec.as_ref().map(|s| s.machine_profile_id.as_str()))?;
    let (mut spec, machine, materials, _) =
        build_spec_and_profiles(&params, None, saved_spec.as_ref(), custom_machine, None)
            .map_err(|e| invalid_input("params", e))?;
    load_body_mesh(&mut spec, &params)?;
    if control::cancelled() {
        return Err(PluginError::Cancelled);
    }

    control::progress(0.3, "Generating toolpath");
    let ir = run_pipeline(&spec, &machine, &materials).map_err(|e| invalid_input("params", e))?;
    let opts = PreviewOptions {
        max_points: num("max_points").map(|v| v as usize).unwrap_or(20_000),
        z_from_mm: num("z_from_mm").filter(|z| *z > 0.0),
        z_to_mm: num("z_to_mm").filter(|z| *z > 0.0),
        show_infill: flag("show_infill", true),
        show_travel: flag("show_travel", false),
    };
    let offset = preview_offset(&spec, &machine);
    let plan = build_preview(&ir, offset, &opts);
    if plan.strokes.is_empty() {
        return Err(invalid_input(
            "z_from_mm",
            "nothing to show: no extrusion in the chosen height range",
        ));
    }

    control::progress(0.5, "Drawing preview");
    commands::run("sketch.create3d", &json!({ "name": PREVIEW_SKETCH_NAME }).to_string())?;
    let n = plan.strokes.len();
    for (i, stroke) in plan.strokes.iter().enumerate() {
        // Every host call counts against the run's limit of 256, so check and report rarely.
        if i % 25 == 24 {
            if control::cancelled() {
                return Err(PluginError::Cancelled);
            }
            control::progress(0.5 + 0.45 * (i as f32 / n as f32), "Drawing preview");
        }
        let points: Vec<[f64; 3]> = stroke.points.iter().map(|p| round_point(*p)).collect();
        let args = json!({
            "points": points,
            "diameter": (stroke.diameter_mm * 1000.0).round() / 1000.0,
            "color": stroke.color,
        });
        commands::run("sketch.brush_3d", &args.to_string())?;
    }
    commands::run("sketch.finish", "{}")?;

    log::log(
        log::Level::Info,
        &format!(
            "ArcWeave preview: {} strokes, {} of {} points, tolerance {} mm, every {}. layer. Next: export via File › Export › ArcWeave Non-Planar G-code / 3MF (companion plugin: https://workshop.solidcraft.io/plugin/hainlein/arcweave-export).",
            n, plan.drawn_points, plan.source_points, plan.tolerance_mm, plan.layer_stride
        ),
    );
    control::progress(1.0, "Done");
    Ok(with_next_step(json!({
        "generator_id": spec.generator_id,
        "sketch": PREVIEW_SKETCH_NAME,
        "removed": removed,
        "strokes": n,
        "drawn_points": plan.drawn_points,
        "source_points": plan.source_points,
        "tolerance_mm": plan.tolerance_mm,
        "layer_stride": plan.layer_stride,
        "non_planar_layer_stride": plan.non_planar_layer_stride,
        "source_strokes": plan.source_strokes,
        "offset_mm": plan.offset_mm,
        "preflight_ok": ir.diagnostics.ok,
    }))
    .to_string())
}

/// Deletes earlier preview sketches. Looks them up first: a refused host command would end the run.
fn remove_previous_preview() -> Result<usize, PluginError> {
    let raw = commands::run(
        "document.inspect",
        &json!({ "timeline": "summary", "bodies": false }).to_string(),
    )?;
    let ids = preview_feature_ids(&raw);
    if !ids.is_empty() {
        commands::run("timeline.delete", &json!({ "features": ids }).to_string())?;
    }
    Ok(ids.len())
}

fn preview_feature_ids(inspect_json: &str) -> Vec<Value> {
    let Ok(val) = serde_json::from_str::<Value>(inspect_json) else {
        return Vec::new();
    };
    val.get("timeline")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter(|f| {
                    f.get("name").and_then(Value::as_str) == Some(PREVIEW_SKETCH_NAME)
                        && f.get("type").and_then(Value::as_str) == Some("Sketch")
                })
                .filter_map(|f| f.get("id").cloned())
                .collect()
        })
        .unwrap_or_default()
}

/// For mesh generators: reads the body's mesh via `model.mesh` and puts it into the spec.
fn load_body_mesh(spec: &mut ProjectSpec, params: &PluginParams) -> Result<(), PluginError> {
    if !is_mesh_generator(&spec.generator_id) {
        return Ok(());
    }
    let body = mesh_body_name(params, Some(spec)).ok_or_else(|| {
        invalid_input(
            "mesh_body",
            "the Mesh Spiral Vase needs the name of the body to print (e.g. Body1)",
        )
    })?;
    let bounds = commands::run("inspect.measure", &json!({ "body": body }).to_string())
        .ok()
        .and_then(|raw| parse_design_bounds(&raw));
    let Some((body, tolerance)) = mesh_request(spec, params, bounds) else {
        return Ok(());
    };
    control::progress(0.3, "Reading body mesh");
    let raw = commands::run(
        "model.mesh",
        &json!({ "body": body, "tolerance": tolerance }).to_string(),
    )?;
    attach_body_mesh(spec, &raw).map_err(|e| invalid_input("mesh_body", e))
}

fn read_saved_spec() -> Option<ProjectSpec> {
    let raw = commands::run("storage.get", "{}").ok()?;
    let val: Value = serde_json::from_str(&raw).ok()?;
    let doc = val.get("document")?;
    if doc.is_null() {
        return None;
    }
    serde_json::from_value::<ProjectSpec>(doc.clone()).ok()
}

fn read_design_bounds() -> Option<arcweave_solidcraft_common::DesignBounds> {
    let raw = commands::run("inspect.measure", "{}").ok()?;
    parse_design_bounds(&raw)
}

fn read_sketch_outline(sketch_name: Option<&str>) -> Option<Vec<[f64; 3]>> {
    let name = sketch_name.map(str::trim).filter(|s| !s.is_empty())?;
    let raw = commands::run("sketch.inspect", &json!({ "sketch": name }).to_string()).ok()?;
    parse_sketch_outline(&raw)
}

fn load_custom_machine(machine_id: Option<&str>) -> Result<Option<MachineProfile>, PluginError> {
    let Some(id) = machine_id else {
        return Ok(None);
    };
    if find_machine_preset(id).is_some() {
        return Ok(None);
    }
    let key = format!("machine:{id}");
    if let Some(raw) = user_storage::get(&key)? {
        let profile = serde_json::from_str::<MachineProfile>(&raw)
            .map_err(|e| invalid_input("machine_preset", format!("corrupt saved profile: {e}")))?;
        return Ok(Some(profile));
    }
    Ok(None)
}

fn invalid_input(field: &str, reason: impl ToString) -> PluginError {
    PluginError::InvalidInput(FieldFailure {
        field: field.to_string(),
        reason: reason.to_string(),
    })
}

fn handle_diagnostics_panel() -> Result<String, PluginError> {
    let params = PluginParams::default();
    let saved_spec = read_saved_spec();
    let design_bounds = read_design_bounds();
    let custom_machine = load_custom_machine(
        saved_spec
            .as_ref()
            .map(|s| s.machine_profile_id.as_str()),
    )?;
    let (mut spec, machine, materials, derived) =
        build_spec_and_profiles(&params, design_bounds, saved_spec.as_ref(), custom_machine, None)
            .map_err(|e| invalid_input("params", e))?;
    load_body_mesh(&mut spec, &params)?;
    let payload = run_diagnostics(&spec, &machine, &materials, derived)
        .map_err(|e| invalid_input("params", e))?;
    let summary = panel::build_data(&payload);
    let _ = ui::show_panel(panel::PANEL, true);
    ui::set_data(panel::PANEL, &to_data(summary.data))?;
    Ok(json!({
        "panel": panel::PANEL,
        "ok": payload.ok,
        "findings": summary.findings,
    })
    .to_string())
}

fn handle_diagnostics_changed() -> Result<String, PluginError> {
    let _ = ui::set_data(panel::PANEL, &to_data(panel::stale_data()));
    Ok(json!({ "stale": true }).to_string())
}

fn to_data(cells: Vec<(String, panel::Cell)>) -> Vec<Datum> {
    cells
        .into_iter()
        .map(|(path, cell)| Datum {
            path,
            value: match cell {
                panel::Cell::Text(t) => Cell::Text(t),
                panel::Cell::Number(n) => Cell::Number(n),
            },
        })
        .collect()
}

impl ui_provider::Guest for ArcWeaveCommandPlugin {
    fn describe() -> ui::Declarations {
        declarations()
    }
    fn on_event(_event: ui::UiEvent) -> Result<(), PluginError> {
        Ok(())
    }
    fn on_enter(_workspace: String) -> Result<(), PluginError> {
        let _ = handle_diagnostics_panel();
        Ok(())
    }
    fn on_exit(_workspace: String) -> Result<(), PluginError> {
        Ok(())
    }
}

fn declarations() -> ui::Declarations {
    use ui::{
        ButtonSpec, Column, Declarations, DesignKind, DockZone, Field, FieldKind, FormSpec,
        Layout, Node, PanelSpec, RibbonGroup, RibbonTab, SelectionMode, TableSpec, Widget,
        WorkspaceSpec,
    };
    let col = |key: &str, label: &str, unit: Option<&str>| Column {
        key: key.into(),
        label: label.into(),
        unit: unit.map(str::to_string),
    };
    let field = |key: &str, label: &str| Field {
        key: key.into(),
        label: label.into(),
        kind: FieldKind::Text,
        choices: Vec::new(),
        on_change: None,
    };
    Declarations {
        ui_version: 1,
        panels: vec![PanelSpec {
            id: panel::PANEL.into(),
            title: "ArcWeave Diagnostics".into(),
            zones: vec![DockZone::Bottom, DockZone::Right],
            layout: Layout {
                root: 0,
                nodes: vec![
                    Node {
                        widget: Widget::Group(vec![1, 2, 3]),
                    },
                    Node {
                        widget: Widget::Toolbar(vec![
                            ButtonSpec {
                                label: "Refresh".into(),
                                icon: None,
                                entry: "diagnostics-panel".into(),
                            },
                            ButtonSpec {
                                label: "Preview".into(),
                                icon: None,
                                entry: "preview".into(),
                            },
                        ]),
                    },
                    Node {
                        widget: Widget::Table(TableSpec {
                            bind: "/checks".into(),
                            row_id: "id".into(),
                            columns: vec![
                                col("code", "Check", None),
                                col("severity", "Status", None),
                                col("detail", "Detail", None),
                            ],
                            select: SelectionMode::None,
                            on_select: None,
                            on_edit: None,
                        }),
                    },
                    Node {
                        widget: Widget::Form(FormSpec {
                            bind: "/summary".into(),
                            fields: vec![
                                field("state", "Preflight"),
                                field("setup", "Setup"),
                                field("stats", "Toolpath"),
                            ],
                        }),
                    },
                ],
            },
        }],
        workspaces: vec![WorkspaceSpec {
            id: "arcweave".into(),
            name: "ArcWeave".into(),
            icon: "ws_design".into(),
            applies_to: vec![DesignKind::Part, DesignKind::Assembly],
            ribbon: vec![RibbonTab {
                name: "ArcWeave".into(),
                groups: vec![
                    RibbonGroup {
                        name: "Toolpaths".into(),
                        entries: vec!["configure".into(), "preview".into()],
                    },
                    RibbonGroup {
                        name: "Analysis & Setup".into(),
                        entries: vec!["diagnostics".into(), "save-machine-profile".into()],
                    },
                ],
            }],
            panels: vec![(DockZone::Right, vec![panel::PANEL.into()])],
            builtin_panels: vec!["browser".into()],
            on_enter: Some("diagnostics-panel".into()),
            on_exit: None,
        }],
    }
}

export!(ArcWeaveCommandPlugin);
