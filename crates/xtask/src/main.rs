mod render;

use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};

use arcweave_core::{
    OutputTarget, ProjectSpec, SCHEMA_VERSION, SafetyOptions, ToolAssignment, find_machine_preset,
    find_material_preset, run_pipeline,
};
use arcweave_formats::{
    GlbMeshExporter, MeshExportOptions, MeshExporter, StlMeshExporter, ZipEntry, write_zip,
};
use arcweave_solidcraft_common::encode_spec_note;
use serde_json::{Value, json};
use wit_component::ComponentEncoder;

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let cmd = args.first().map(String::as_str).unwrap_or("build-solidcraft");
    let res = match cmd {
        "build-solidcraft" => build_solidcraft(),
        "build-wasm" => build_wasm(),
        "build-examples" => build_examples(),
        "--help" | "-h" | "help" => {
            println!(
                "Usage:\n  cargo run -p arcweave-xtask -- build-solidcraft\n  cargo run -p arcweave-xtask -- build-wasm\n  cargo run -p arcweave-xtask -- build-examples"
            );
            Ok(())
        }
        other => Err(format!("unknown xtask command '{other}'")),
    };

    match res {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("xtask error: {err}");
            ExitCode::FAILURE
        }
    }
}

fn build_solidcraft() -> Result<(), String> {
    let root = workspace_root()?;
    let cargo = env::var("CARGO").unwrap_or_else(|_| "cargo".to_string());

    println!("Building WASM plugins for wasm32-unknown-unknown (--release)...");
    let status = Command::new(cargo)
        .current_dir(&root)
        .args([
            "build",
            "--release",
            "--target",
            "wasm32-unknown-unknown",
            "-p",
            "arcweave-solidcraft",
            "-p",
            "arcweave-solidcraft-export",
        ])
        .status()
        .map_err(|e| format!("failed to invoke cargo: {e}"))?;

    if !status.success() {
        return Err("cargo build for wasm32-unknown-unknown failed".to_string());
    }

    let release_dir = root.join("target").join("wasm32-unknown-unknown").join("release");
    let dist_dir = root.join("dist");
    fs::create_dir_all(&dist_dir).map_err(|e| format!("failed to create dist/: {e}"))?;

    package_plugin(
        &release_dir.join("arcweave_solidcraft.wasm"),
        &root.join("plugins").join("arcweave"),
        "arcweave.wasm",
        &dist_dir.join("arcweave.zip"),
    )?;

    package_plugin(
        &release_dir.join("arcweave_solidcraft_export.wasm"),
        &root.join("plugins").join("arcweave-export"),
        "arcweave-export.wasm",
        &dist_dir.join("arcweave-export.zip"),
    )?;

    Ok(())
}

fn build_wasm() -> Result<(), String> {
    let root = workspace_root()?;
    let cargo = env::var("CARGO").unwrap_or_else(|_| "cargo".to_string());
    let wb_cli = locate_wasm_bindgen_cli().ok_or_else(|| {
        "wasm-bindgen CLI (version 0.2.129 matching Cargo.lock) not found; \
         install `wasm-bindgen-cli@0.2.129` or set WASM_BINDGEN"
            .to_string()
    })?;

    println!("Building arcweave-wasm for wasm32-unknown-unknown (--release)...");
    let status = Command::new(cargo)
        .current_dir(&root)
        .args([
            "build",
            "--release",
            "--target",
            "wasm32-unknown-unknown",
            "-p",
            "arcweave-wasm",
        ])
        .status()
        .map_err(|e| format!("failed to invoke cargo: {e}"))?;

    if !status.success() {
        return Err("cargo build for arcweave-wasm failed".to_string());
    }

    let wasm_in = root
        .join("target")
        .join("wasm32-unknown-unknown")
        .join("release")
        .join("arcweave_wasm.wasm");
    let out_dir = root.join("ui").join("src").join("wasm");
    fs::create_dir_all(&out_dir)
        .map_err(|e| format!("failed to create {}: {e}", out_dir.display()))?;

    let bindgen_status = Command::new(&wb_cli)
        .arg(&wasm_in)
        .args(["--target", "web", "--out-dir"])
        .arg(&out_dir)
        .status()
        .map_err(|e| format!("failed to invoke {}: {e}", wb_cli.display()))?;

    if !bindgen_status.success() {
        return Err("wasm-bindgen failed".to_string());
    }

    let wasm_out = out_dir.join("arcweave_wasm_bg.wasm");
    let size = fs::metadata(&wasm_out)
        .map(|m| m.len())
        .unwrap_or_default();
    println!(
        "Generated browser WASM bindings in {} ({:.1} KiB)",
        out_dir.display(),
        size as f64 / 1024.0
    );
    Ok(())
}

fn locate_wasm_bindgen_cli() -> Option<PathBuf> {
    if let Ok(custom) = env::var("WASM_BINDGEN") {
        let path = PathBuf::from(custom);
        if path.is_file() {
            return Some(path);
        }
    }
    if Command::new("wasm-bindgen")
        .arg("--version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
    {
        return Some(PathBuf::from("wasm-bindgen"));
    }
    #[cfg(windows)]
    if let Ok(profile) = env::var("USERPROFILE") {
        let cargo_bin = PathBuf::from(profile)
            .join(".cargo")
            .join("bin")
            .join("wasm-bindgen.exe");
        if cargo_bin.is_file() {
            return Some(cargo_bin);
        }
    }
    None
}

fn package_plugin(
    core_wasm_path: &Path,
    plugin_dir: &Path,
    component_filename: &str,
    zip_out_path: &Path,
) -> Result<(), String> {
    let core_bytes = fs::read(core_wasm_path)
        .map_err(|e| format!("failed to read {}: {e}", core_wasm_path.display()))?;

    let component_bytes = ComponentEncoder::default()
        .module(&core_bytes)
        .map_err(|e| format!("ComponentEncoder::module failed for {}: {e}", core_wasm_path.display()))?
        .validate(true)
        .encode()
        .map_err(|e| format!("ComponentEncoder::encode failed for {}: {e}", core_wasm_path.display()))?;

    fs::create_dir_all(plugin_dir)
        .map_err(|e| format!("failed to create {}: {e}", plugin_dir.display()))?;

    let component_out = plugin_dir.join(component_filename);
    fs::write(&component_out, &component_bytes)
        .map_err(|e| format!("failed to write {}: {e}", component_out.display()))?;

    let manifest_path = plugin_dir.join("plugin.json");
    let manifest_bytes = fs::read(&manifest_path)
        .map_err(|e| format!("failed to read {}: {e}", manifest_path.display()))?;

    let mut entries = vec![
        ZipEntry {
            name: "plugin.json".to_string(),
            data: manifest_bytes,
        },
        ZipEntry {
            name: component_filename.to_string(),
            data: component_bytes.clone(),
        },
    ];

    let icons_dir = plugin_dir.join("icons");
    if icons_dir.is_dir() {
        let mut icon_files: Vec<PathBuf> = fs::read_dir(&icons_dir)
            .map_err(|e| format!("failed to read {}: {e}", icons_dir.display()))?
            .filter_map(|res| res.ok().map(|entry| entry.path()))
            .filter(|path| path.is_file())
            .collect();
        icon_files.sort();
        for icon_path in icon_files {
            if let Some(file_name) = icon_path.file_name().and_then(|n| n.to_str()) {
                let data = fs::read(&icon_path)
                    .map_err(|e| format!("failed to read {}: {e}", icon_path.display()))?;
                entries.push(ZipEntry {
                    name: format!("icons/{file_name}"),
                    data,
                });
            }
        }
    }

    let zip_bytes = write_zip(&entries)
        .map_err(|e| format!("failed to build zip {}: {e}", zip_out_path.display()))?;

    fs::write(zip_out_path, &zip_bytes)
        .map_err(|e| format!("failed to write {}: {e}", zip_out_path.display()))?;

    println!(
        "Packaged {} (component: {:.1} KiB, zip: {:.1} KiB)",
        zip_out_path.display(),
        component_bytes.len() as f64 / 1024.0,
        zip_bytes.len() as f64 / 1024.0
    );
    Ok(())
}

fn build_examples() -> Result<(), String> {
    let root = workspace_root()?;
    let specs_dir = root.join("examples").join("specs");
    let preview_dir = root.join("examples").join("preview");
    let solidcraft_dir = root.join("examples").join("solidcraft");
    fs::create_dir_all(&specs_dir).map_err(|e| format!("failed to create examples/specs: {e}"))?;
    fs::create_dir_all(&preview_dir)
        .map_err(|e| format!("failed to create examples/preview: {e}"))?;
    fs::create_dir_all(&solidcraft_dir)
        .map_err(|e| format!("failed to create examples/solidcraft: {e}"))?;

    let machine = find_machine_preset("generic-klipper")
        .ok_or_else(|| "missing built-in 'generic-klipper' preset".to_string())?;
    let material = find_material_preset("pla")
        .ok_or_else(|| "missing built-in 'pla' preset".to_string())?;

    let vase_spec = make_demo_spec(
        "ArcWeave Demo Wave Vase",
        "nonplanar-vase",
        &machine.id,
        &material.id,
        &[
            ("height_mm", json!(28.0)),
            ("base_radius_mm", json!(20.0)),
            ("top_radius_mm", json!(24.0)),
            ("profile_shape", json!("linear")),
            ("wave_amplitude_mm", json!(1.4)),
            ("wave_count", json!(4)),
            ("twist_deg", json!(60.0)),
            ("segments_per_rev", json!(36)),
            ("layer_height_mm", json!(0.55)),
            ("line_width_mm", json!(0.7)),
            ("speed_mm_s", json!(35.0)),
            ("bottom_layers", json!(1)),
        ],
    );

    let wall_spec = make_demo_spec(
        "ArcWeave Demo Strand Wall",
        "strand-wall",
        &machine.id,
        &material.id,
        &[
            ("height_mm", json!(18.0)),
            ("base_radius_mm", json!(22.0)),
            ("top_radius_mm", json!(22.0)),
            ("profile_shape", json!("linear")),
            ("rounds", json!(2)),
            ("fields_per_rev", json!(8)),
            ("twist_deg", json!(30.0)),
            ("line_width_mm", json!(0.7)),
            ("speed_mm_s", json!(28.0)),
            ("bottom_layers", json!(1)),
        ],
    );

    let dome_spec = make_demo_spec(
        "ArcWeave Demo Non-Planar Dome",
        "nonplanar-dome",
        &machine.id,
        &material.id,
        &[
            ("base_radius_mm", json!(40.0)),
            ("height_mm", json!(35.0)),
            ("dome_shape", json!("spherical")),
            ("top_hole_radius_mm", json!(12.0)),
            ("ripple_amplitude_mm", json!(1.0)),
            ("ripple_count", json!(8)),
            ("wall_layers", json!(2)),
            ("segments_per_rev", json!(48)),
            ("layer_height_mm", json!(0.45)),
            ("line_width_mm", json!(0.65)),
            ("speed_mm_s", json!(32.0)),
            ("bottom_layers", json!(1)),
        ],
    );

    let mesh_opts = MeshExportOptions { radial_sides: 4 };
    let vase_render_opts = render::RenderOptions {
        width: 960,
        height: 720,
        azimuth_deg: 38.0,
        elevation_deg: 14.0,
        radial_sides: 8,
    };
    let wall_render_opts = render::RenderOptions {
        width: 960,
        height: 720,
        azimuth_deg: 32.0,
        elevation_deg: 16.0,
        radial_sides: 8,
    };
    let dome_render_opts = render::RenderOptions {
        width: 960,
        height: 720,
        azimuth_deg: 35.0,
        elevation_deg: 22.0,
        radial_sides: 8,
    };

    write_demo_assets(
        &vase_spec,
        &machine,
        std::slice::from_ref(&material),
        &mesh_opts,
        &vase_render_opts,
        &DemoOutputPaths {
            spec_out: &specs_dir.join("nonplanar-vase.json"),
            stl_out: &preview_dir.join("demo-wave-vase.stl"),
            glb_out: &preview_dir.join("demo-wave-vase.glb"),
            png_out: &preview_dir.join("demo-wave-vase.png"),
        },
    )?;
    let wall_stl_path = preview_dir.join("demo-strand-wall.stl");
    write_demo_assets(
        &wall_spec,
        &machine,
        std::slice::from_ref(&material),
        &mesh_opts,
        &wall_render_opts,
        &DemoOutputPaths {
            spec_out: &specs_dir.join("strand-wall.json"),
            stl_out: &wall_stl_path,
            glb_out: &preview_dir.join("demo-strand-wall.glb"),
            png_out: &preview_dir.join("demo-strand-wall.png"),
        },
    )?;
    write_demo_assets(
        &dome_spec,
        &machine,
        std::slice::from_ref(&material),
        &mesh_opts,
        &dome_render_opts,
        &DemoOutputPaths {
            spec_out: &specs_dir.join("nonplanar-dome.json"),
            stl_out: &preview_dir.join("demo-nonplanar-dome.stl"),
            glb_out: &preview_dir.join("demo-nonplanar-dome.glb"),
            png_out: &preview_dir.join("demo-nonplanar-dome.png"),
        },
    )?;

    match locate_solidcraft_cli() {
        Some(sc_cli) => {
            let vase_note = encode_spec_note(&vase_spec)?;
            let wall_note = encode_spec_note(&wall_spec)?;

            run_solidcraft_script(
                &sc_cli,
                &solidcraft_dir.join("demo-wave-vase.sc"),
                &json!([
                    { "command": "sketch.create", "params": { "plane": "XY", "name": "Outline" } },
                    { "command": "sketch.rectangle.rounded", "params": { "p0": [-20, -20], "p1": [20, 20], "radius": 8 } },
                    { "command": "sketch.finish", "params": {} },
                    { "command": "solid.extrude", "params": { "sketch": "Outline", "distance": 28, "body_name": "VaseEnvelope" } },
                    { "command": "note.add", "params": { "anchor": [0.0, 0.0, 0.0], "text": vase_note, "hidden": true } }
                ]),
            )?;

            run_solidcraft_script(
                &sc_cli,
                &solidcraft_dir.join("demo-strand-wall.sc"),
                &json!([
                    { "command": "sketch.create", "params": { "plane": "XY", "name": "Outline" } },
                    { "command": "sketch.polygon.inscribed", "params": { "center": [0, 0], "radius": 22, "sides": 8 } },
                    { "command": "sketch.finish", "params": {} },
                    { "command": "solid.extrude", "params": { "sketch": "Outline", "distance": 18, "body_name": "StrandWallEnvelope" } },
                    { "command": "note.add", "params": { "anchor": [0.0, 0.0, 0.0], "text": wall_note, "hidden": true } }
                ]),
            )?;

            let wall_stl_abs = fs::canonicalize(&wall_stl_path)
                .unwrap_or_else(|_| wall_stl_path.clone())
                .to_string_lossy()
                .replace("\\\\?\\", "");
            run_solidcraft_script(
                &sc_cli,
                &solidcraft_dir.join("demo-strand-wall-preview.sc"),
                &json!([
                    { "command": "file.insert_mesh", "params": { "path": wall_stl_abs, "units": "mm", "origin": true, "name": "ArcWeaveStrandWall" } },
                    { "command": "note.add", "params": { "anchor": [0.0, 0.0, 0.0], "text": wall_note, "hidden": true } }
                ]),
            )?;
        }
        None => {
            println!(
                "Notice: solidcraft-cli not found on host; skipped .sc generation (specs & STL/GLB previews written)."
            );
        }
    }

    Ok(())
}

fn make_demo_spec(
    project_name: &str,
    generator_id: &str,
    machine_profile_id: &str,
    material_profile_id: &str,
    entries: &[(&str, Value)],
) -> ProjectSpec {
    let mut params = BTreeMap::new();
    for (k, v) in entries {
        params.insert((*k).to_string(), v.clone());
    }
    ProjectSpec {
        schema_version: SCHEMA_VERSION.to_string(),
        project_name: Some(project_name.to_string()),
        generator_id: generator_id.to_string(),
        params,
        geometry_inputs: None,
        machine_profile_id: machine_profile_id.to_string(),
        plate_type: None,
        tool_assignments: vec![ToolAssignment {
            tool_id: 0,
            material_profile_id: material_profile_id.to_string(),
            temp_offset_c: 0.0,
            flow_multiplier: 1.0,
        }],
        output_target: OutputTarget::Gcode3mf,
        safety: SafetyOptions::default(),
    }
}

struct DemoOutputPaths<'a> {
    spec_out: &'a Path,
    stl_out: &'a Path,
    glb_out: &'a Path,
    png_out: &'a Path,
}

fn write_demo_assets(
    spec: &ProjectSpec,
    machine: &arcweave_core::MachineProfile,
    materials: &[arcweave_core::MaterialProfile],
    mesh_opts: &MeshExportOptions,
    render_opts: &render::RenderOptions,
    paths: &DemoOutputPaths<'_>,
) -> Result<(), String> {
    let ir = run_pipeline(spec, machine, materials).map_err(|e| e.to_string())?;
    if !ir.diagnostics.ok {
        let msgs: Vec<String> = ir
            .diagnostics
            .findings
            .iter()
            .map(|f| format!("{}: {}", f.code, f.message))
            .collect();
        return Err(format!(
            "preflight validation failed for '{}': {}",
            spec.generator_id,
            msgs.join("; ")
        ));
    }

    let spec_bytes = serde_json::to_vec_pretty(spec)
        .map_err(|e| format!("failed to serialize spec: {e}"))?;
    fs::write(paths.spec_out, &spec_bytes)
        .map_err(|e| format!("failed to write {}: {e}", paths.spec_out.display()))?;
    println!(
        "Wrote {} ({:.1} KiB)",
        paths.spec_out.display(),
        spec_bytes.len() as f64 / 1024.0
    );

    let stl_bytes = StlMeshExporter
        .export_mesh(&ir, mesh_opts)
        .map_err(|e| e.to_string())?;
    fs::write(paths.stl_out, &stl_bytes)
        .map_err(|e| format!("failed to write {}: {e}", paths.stl_out.display()))?;
    println!(
        "Wrote {} ({:.1} KiB, {} segments)",
        paths.stl_out.display(),
        stl_bytes.len() as f64 / 1024.0,
        ir.diagnostics.summary.segment_count
    );

    let glb_bytes = GlbMeshExporter
        .export_mesh(&ir, mesh_opts)
        .map_err(|e| e.to_string())?;
    fs::write(paths.glb_out, &glb_bytes)
        .map_err(|e| format!("failed to write {}: {e}", paths.glb_out.display()))?;
    println!(
        "Wrote {} ({:.1} KiB)",
        paths.glb_out.display(),
        glb_bytes.len() as f64 / 1024.0
    );

    let png_bytes = render::render_toolpath_png(&ir, render_opts)?;
    fs::write(paths.png_out, &png_bytes)
        .map_err(|e| format!("failed to write {}: {e}", paths.png_out.display()))?;
    println!(
        "Wrote {} ({:.1} KiB, {}x{} PNG)",
        paths.png_out.display(),
        png_bytes.len() as f64 / 1024.0,
        render_opts.width,
        render_opts.height
    );

    Ok(())
}

fn locate_solidcraft_cli() -> Option<PathBuf> {
    if let Ok(custom) = env::var("SOLIDCRAFT_CLI") {
        let path = PathBuf::from(custom);
        if path.is_file() {
            return Some(path);
        }
    }
    if Command::new("solidcraft-cli")
        .arg("--version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
    {
        return Some(PathBuf::from("solidcraft-cli"));
    }
    #[cfg(windows)]
    {
        let win_default = PathBuf::from(r"C:\Program Files\SolidCraft\solidcraft-cli.exe");
        if win_default.is_file() {
            return Some(win_default);
        }
    }
    None
}

fn run_solidcraft_script(sc_cli: &Path, out_path: &Path, script: &Value) -> Result<(), String> {
    let payload = serde_json::to_vec(script)
        .map_err(|e| format!("failed to encode SolidCraft script: {e}"))?;
    let mut child = Command::new(sc_cli)
        .args(["run", "-", "--out"])
        .arg(out_path)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("failed to launch {}: {e}", sc_cli.display()))?;

    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(&payload)
            .map_err(|e| format!("failed writing SolidCraft script to stdin: {e}"))?;
    }
    let output = child
        .wait_with_output()
        .map_err(|e| format!("failed waiting on SolidCraft CLI: {e}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        return Err(format!(
            "solidcraft-cli failed for {}: {stderr}\n{stdout}",
            out_path.display()
        ));
    }
    let size = fs::metadata(out_path)
        .map(|m| m.len())
        .unwrap_or_default();
    println!(
        "Wrote {} ({:.1} KiB)",
        out_path.display(),
        size as f64 / 1024.0
    );
    Ok(())
}

fn workspace_root() -> Result<PathBuf, String> {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    manifest_dir
        .parent()
        .and_then(|p| p.parent())
        .map(Path::to_path_buf)
        .ok_or_else(|| "unable to resolve workspace root".to_string())
}
