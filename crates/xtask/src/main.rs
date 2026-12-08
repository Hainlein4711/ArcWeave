use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use arcweave_formats::{ZipEntry, write_zip};
use wit_component::ComponentEncoder;

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let cmd = args.first().map(String::as_str).unwrap_or("build-solidcraft");
    let res = match cmd {
        "build-solidcraft" => build_solidcraft(),
        "--help" | "-h" | "help" => {
            println!("Usage: cargo run -p arcweave-xtask -- build-solidcraft");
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
        &dist_dir.join("arcweave-solidcraft.zip"),
    )?;

    package_plugin(
        &release_dir.join("arcweave_solidcraft_export.wasm"),
        &root.join("plugins").join("arcweave-export"),
        "arcweave-export.wasm",
        &dist_dir.join("arcweave-export-solidcraft.zip"),
    )?;

    Ok(())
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

fn workspace_root() -> Result<PathBuf, String> {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    manifest_dir
        .parent()
        .and_then(|p| p.parent())
        .map(Path::to_path_buf)
        .ok_or_else(|| "unable to resolve workspace root".to_string())
}
