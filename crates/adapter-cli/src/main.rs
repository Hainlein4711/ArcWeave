mod moonraker;

use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::process::ExitCode;

use arcweave_core::{
    OutputTarget, ParameterType, ProjectSpec, SCHEMA_VERSION, SafetyOptions, Severity,
    ToolAssignment, builtin_generators, builtin_machine_presets, builtin_material_presets,
    find_generator, find_machine_preset, find_material_preset, run_pipeline,
};
use arcweave_formats::{
    ContainerPacker, DialectWriter, Gcode3mfPacker, GenericDialectWriter, GlbMeshExporter,
    MeshExportOptions, MeshExporter, ProfileImporter, StlMeshExporter, UniversalProfileImporter,
    postprocess_gcode,
};

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() || matches!(args[0].as_str(), "--help" | "-h" | "help") {
        print_usage();
        return ExitCode::SUCCESS;
    }

    match run(&args[0], &args[1..]) {
        Ok(()) => ExitCode::SUCCESS,
        Err(CliOutcome::Usage(msg)) => {
            eprintln!("Usage error: {msg}\n");
            print_usage();
            ExitCode::from(2)
        }
        Err(CliOutcome::Runtime(msg)) => {
            eprintln!("Error: {msg}");
            ExitCode::from(1)
        }
    }
}

enum CliOutcome {
    Usage(String),
    Runtime(String),
}

fn run(cmd: &str, args: &[String]) -> Result<(), CliOutcome> {
    match cmd {
        "list-generators" => {
            for generator in builtin_generators() {
                let meta = generator.metadata();
                println!("{}  [{}]  {} — {}", meta.id, meta.category, meta.name, meta.description);
            }
            Ok(())
        }
        "list-presets" => {
            println!("Machine presets (clean-room minimal):");
            for m in builtin_machine_presets() {
                println!("  {}  —  {}", m.id, m.name);
            }
            println!("\nMaterial presets:");
            for mat in builtin_material_presets() {
                println!(
                    "  {}  —  {} (nozzle {:.0}C, bed {:.0}C, max flow {:.1} mm3/s)",
                    mat.id, mat.name, mat.nozzle_temp_c, mat.bed_temp_c, mat.max_volumetric_flow_mm3_s
                );
            }
            Ok(())
        }
        "sample-spec" => cmd_sample_spec(args),
        "import-profile" => cmd_import_profile(args),
        "generate" => cmd_generate(args),
        "post-process" => cmd_post_process(args),
        "upload-moonraker" => cmd_upload_moonraker(args),
        other => Err(CliOutcome::Usage(format!("unknown subcommand '{other}'"))),
    }
}

fn cmd_sample_spec(args: &[String]) -> Result<(), CliOutcome> {
    let generator_id = flag_value(args, "--generator")?.unwrap_or_else(|| "nonplanar-vase".to_string());
    let out_path = flag_value(args, "--out")?;

    let generator = find_generator(&generator_id)
        .ok_or_else(|| CliOutcome::Runtime(format!("unknown generator '{generator_id}'")))?;

    let mut params = BTreeMap::new();
    for field in generator.parameter_schema().fields {
        let val = match field.param_type {
            ParameterType::Float { default, .. } => serde_json::json!(default),
            ParameterType::Integer { default, .. } => serde_json::json!(default),
            ParameterType::Boolean { default } => serde_json::json!(default),
            ParameterType::Enum { default, .. } => serde_json::json!(default),
        };
        params.insert(field.key, val);
    }

    let spec = ProjectSpec {
        schema_version: SCHEMA_VERSION.to_string(),
        project_name: Some(format!("Sample {}", generator.metadata().name)),
        generator_id,
        params,
        geometry_inputs: None,
        machine_profile_id: "generic-klipper".to_string(),
        plate_type: None,
        tool_assignments: vec![ToolAssignment {
            tool_id: 0,
            material_profile_id: "pla".to_string(),
            temp_offset_c: 0.0,
            flow_multiplier: 1.0,
        }],
        output_target: OutputTarget::Gcode,
        safety: SafetyOptions::default(),
    };

    let json = serde_json::to_string_pretty(&spec)
        .map_err(|e| CliOutcome::Runtime(e.to_string()))?;

    if let Some(path) = out_path {
        fs::write(&path, json.as_bytes()).map_err(|e| CliOutcome::Runtime(e.to_string()))?;
        println!("Wrote sample spec to {path}");
    } else {
        println!("{json}");
    }
    Ok(())
}

fn cmd_import_profile(args: &[String]) -> Result<(), CliOutcome> {
    let in_path = flag_value(args, "--in")?
        .ok_or_else(|| CliOutcome::Usage("missing --in <file.gcode|file.gcode.3mf>".into()))?;
    let out_path = flag_value(args, "--out")?
        .ok_or_else(|| CliOutcome::Usage("missing --out <profile.json>".into()))?;
    let custom_name = flag_value(args, "--name")?;

    let bytes = fs::read(&in_path).map_err(|e| CliOutcome::Runtime(format!("failed to read '{in_path}': {e}")))?;
    let mut imported = UniversalProfileImporter
        .import_profile(&bytes)
        .map_err(|e| CliOutcome::Runtime(e.to_string()))?;

    if let Some(name) = custom_name {
        imported.profile.name = name;
    }

    let json = serde_json::to_string_pretty(&imported.profile)
        .map_err(|e| CliOutcome::Runtime(e.to_string()))?;
    fs::write(&out_path, json.as_bytes()).map_err(|e| CliOutcome::Runtime(e.to_string()))?;

    println!("Imported profile -> {out_path} (dialect: {:?})", imported.profile.dialect);
    for w in &imported.warnings {
        eprintln!("Warning: {w}");
    }
    Ok(())
}

fn cmd_generate(args: &[String]) -> Result<(), CliOutcome> {
    let spec_path = flag_value(args, "--spec")?
        .ok_or_else(|| CliOutcome::Usage("missing --spec <spec.json>".into()))?;
    let out_path = flag_value(args, "--out")?
        .ok_or_else(|| CliOutcome::Usage("missing --out <output-file>".into()))?;
    let machine_path = flag_value(args, "--machine")?;
    let machine_preset_flag = flag_value(args, "--machine-preset")?;
    let material_path = flag_value(args, "--material")?;
    let material_preset_flag = flag_value(args, "--material-preset")?;
    let report_path = flag_value(args, "--report")?;

    let spec_bytes = fs::read(&spec_path)
        .map_err(|e| CliOutcome::Runtime(format!("failed to read spec '{spec_path}': {e}")))?;
    let spec: ProjectSpec = serde_json::from_slice(&spec_bytes)
        .map_err(|e| CliOutcome::Runtime(format!("invalid spec JSON: {e}")))?;

    let machine = if let Some(path) = machine_path {
        let bytes = fs::read(&path)
            .map_err(|e| CliOutcome::Runtime(format!("failed to read machine '{path}': {e}")))?;
        serde_json::from_slice(&bytes)
            .map_err(|e| CliOutcome::Runtime(format!("invalid machine JSON: {e}")))?
    } else {
        let preset_id = machine_preset_flag.as_deref().unwrap_or(&spec.machine_profile_id);
        find_machine_preset(preset_id)
            .ok_or_else(|| CliOutcome::Runtime(format!("unknown machine preset '{preset_id}'")))?
    };

    let materials = if let Some(path) = material_path {
        let mut loaded = Vec::new();
        for p in path.split(',').map(str::trim).filter(|s| !s.is_empty()) {
            let bytes = fs::read(p)
                .map_err(|e| CliOutcome::Runtime(format!("failed to read material '{p}': {e}")))?;
            loaded.push(
                serde_json::from_slice(&bytes)
                    .map_err(|e| CliOutcome::Runtime(format!("invalid material JSON: {e}")))?,
            );
        }
        loaded
    } else if let Some(preset_ids) = material_preset_flag {
        let mut loaded = Vec::new();
        for preset_id in preset_ids.split(',').map(str::trim).filter(|s| !s.is_empty()) {
            loaded.push(
                find_material_preset(preset_id)
                    .ok_or_else(|| CliOutcome::Runtime(format!("unknown material preset '{preset_id}'")))?,
            );
        }
        loaded
    } else {
        let mut loaded = Vec::new();
        for assign in &spec.tool_assignments {
            let mat = find_material_preset(&assign.material_profile_id).ok_or_else(|| {
                CliOutcome::Runtime(format!(
                    "unknown material preset '{}' (pass --material <file>)",
                    assign.material_profile_id
                ))
            })?;
            loaded.push(mat);
        }
        loaded
    };

    let ir = run_pipeline(&spec, &machine, &materials)
        .map_err(|e| CliOutcome::Runtime(e.to_string()))?;

    if let Some(rpath) = report_path {
        let rjson = serde_json::to_string_pretty(&ir.diagnostics)
            .map_err(|e| CliOutcome::Runtime(e.to_string()))?;
        fs::write(&rpath, rjson.as_bytes()).map_err(|e| CliOutcome::Runtime(e.to_string()))?;
    }

    for finding in &ir.diagnostics.findings {
        let tag = match finding.severity {
            Severity::Info => "INFO",
            Severity::Warning => "WARN",
            Severity::Error => "ERROR",
        };
        eprintln!("[{tag}] {}: {}", finding.code, finding.message);
    }

    if !ir.diagnostics.ok {
        return Err(CliOutcome::Runtime("preflight validation reported errors; output aborted".into()));
    }

    let output_bytes = match spec.output_target {
        OutputTarget::Gcode => {
            GenericDialectWriter::for_machine(&machine)
                .write_gcode(&ir, &machine, &materials)
                .map_err(|e| CliOutcome::Runtime(e.to_string()))?
        }
        OutputTarget::Gcode3mf => {
            let gcode = GenericDialectWriter::for_machine(&machine)
                .write_gcode(&ir, &machine, &materials)
                .map_err(|e| CliOutcome::Runtime(e.to_string()))?;
            Gcode3mfPacker
                .pack(&gcode, &ir, &machine)
                .map_err(|e| CliOutcome::Runtime(e.to_string()))?
        }
        OutputTarget::Stl => StlMeshExporter
            .export_mesh(&ir, &MeshExportOptions::default())
            .map_err(|e| CliOutcome::Runtime(e.to_string()))?,
        OutputTarget::Ir => serde_json::to_vec_pretty(&ir)
            .map_err(|e| CliOutcome::Runtime(e.to_string()))?,
        OutputTarget::Glb => GlbMeshExporter
            .export_mesh(&ir, &MeshExportOptions::default())
            .map_err(|e| CliOutcome::Runtime(e.to_string()))?,
    };

    fs::write(&out_path, &output_bytes)
        .map_err(|e| CliOutcome::Runtime(format!("failed to write '{out_path}': {e}")))?;

    println!(
        "Generated {} ({} bytes, {} segments, {:.1} s, {:.2} g)",
        out_path,
        output_bytes.len(),
        ir.diagnostics.summary.segment_count,
        ir.diagnostics.summary.estimated_time_s,
        ir.diagnostics.summary.total_filament_g
    );
    Ok(())
}

fn cmd_post_process(args: &[String]) -> Result<(), CliOutcome> {
    let in_path = flag_value(args, "--in")?
        .ok_or_else(|| CliOutcome::Usage("missing --in <file.gcode>".into()))?;
    let out_path = flag_value(args, "--out")?.unwrap_or_else(|| in_path.clone());

    let input = fs::read(&in_path)
        .map_err(|e| CliOutcome::Runtime(format!("failed to read '{in_path}': {e}")))?;
    let (processed, summary) = postprocess_gcode(&input, None, None, &[])
        .map_err(|e| CliOutcome::Runtime(e.to_string()))?;

    fs::write(&out_path, &processed)
        .map_err(|e| CliOutcome::Runtime(format!("failed to write '{out_path}': {e}")))?;

    println!(
        "Post-processed {} -> {} ({} extrude moves, {:.2} mm E, Z [{:.2}, {:.2}] mm)",
        in_path,
        out_path,
        summary.extrude_moves,
        summary.total_e_mm,
        summary.min_xyz_mm[2],
        summary.max_xyz_mm[2]
    );
    Ok(())
}

fn cmd_upload_moonraker(args: &[String]) -> Result<(), CliOutcome> {
    let host = flag_value(args, "--host")?.ok_or_else(|| {
        CliOutcome::Usage("upload-moonraker requires --host <http://ip:7125>".into())
    })?;
    let file_path = flag_value(args, "--in")?
        .ok_or_else(|| CliOutcome::Usage("upload-moonraker requires --in <file.gcode>".into()))?;
    let remote_filename = flag_value(args, "--filename")?;
    let api_key = flag_value(args, "--api-key")?;
    let start_print = args.iter().any(|a| a == "--start");

    let reply = moonraker::upload_to_moonraker(&moonraker::MoonrakerUploadOptions {
        host: host.clone(),
        file_path: file_path.clone(),
        remote_filename,
        api_key,
        start_print,
    })
    .map_err(CliOutcome::Runtime)?;

    println!("Uploaded {file_path} to {host} (start={start_print}): {reply}");
    Ok(())
}

fn flag_value(args: &[String], flag: &str) -> Result<Option<String>, CliOutcome> {
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        if arg == flag {
            let val = iter
                .next()
                .ok_or_else(|| CliOutcome::Usage(format!("flag '{flag}' requires a value")))?;
            return Ok(Some(val.clone()));
        }
    }
    Ok(None)
}

fn print_usage() {
    println!(
        "arcweave — printer-agnostic non-planar toolpath generator CLI\n\n\
        USAGE:\n  \
          arcweave list-generators\n  \
          arcweave list-presets\n  \
          arcweave sample-spec [--generator <id>] [--out <spec.json>]\n  \
          arcweave import-profile --in <file.gcode|file.gcode.3mf> --out <profile.json> [--name <label>]\n  \
          arcweave generate --spec <spec.json> [--machine <file>|--machine-preset <id>] [--material <file>|--material-preset <id[,id2]>] --out <out-file> [--report <report.json>]\n  \
          arcweave post-process --in <file.gcode> [--out <file.gcode>]\n  \
          arcweave upload-moonraker --host <http://ip:7125> --in <file.gcode> [--filename <remote.gcode>] [--api-key <key>] [--start]\n\n\
        DISCLAIMER: Non-planar G-code can cause hardware collisions if misconfigured. Always verify G-code before printing; provided AS IS at your own risk.\n"
    );
}
