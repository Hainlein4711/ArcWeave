use arcweave_core::model::{MachineProfile, ToolpathIR};

use crate::error::FormatError;
use crate::zip_io::{ZipEntry, write_zip};

/// Packages G-code and diagnostics into a container format such as `.gcode.3mf`.
pub trait ContainerPacker: Send + Sync {
    fn format_id(&self) -> &'static str;
    fn pack(
        &self,
        gcode: &[u8],
        toolpath: &ToolpathIR,
        machine: &MachineProfile,
    ) -> Result<Vec<u8>, FormatError>;
}

pub struct Gcode3mfPacker;

impl ContainerPacker for Gcode3mfPacker {
    fn format_id(&self) -> &'static str {
        "gcode3mf"
    }

    fn pack(
        &self,
        gcode: &[u8],
        toolpath: &ToolpathIR,
        machine: &MachineProfile,
    ) -> Result<Vec<u8>, FormatError> {
        let diag_json = serde_json::to_vec_pretty(&toolpath.diagnostics)
            .map_err(|e| FormatError::Serialization(e.to_string()))?;

        let content_types = r#"<?xml version="1.0" encoding="UTF-8"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
  <Default Extension="model" ContentType="application/vnd.ms-package.3dmanufacturing-3dmodel+xml"/>
  <Default Extension="gcode" ContentType="text/x-gcode"/>
  <Default Extension="json" ContentType="application/json"/>
</Types>
"#;

        let rels = r#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Target="/3D/3dmodel.model" Id="rel-1" Type="http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel"/>
</Relationships>
"#;

        let model_xml = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<model unit="millimeter" xml:lang="en-US" xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02">
  <metadata name="Application">ArcWeave</metadata>
  <metadata name="MachineProfile">{}</metadata>
  <resources/>
  <build/>
</model>
"#,
            escape_xml(&machine.name)
        );

        let entries = vec![
            ZipEntry {
                name: "[Content_Types].xml".to_string(),
                data: content_types.as_bytes().to_vec(),
            },
            ZipEntry {
                name: "_rels/.rels".to_string(),
                data: rels.as_bytes().to_vec(),
            },
            ZipEntry {
                name: "3D/3dmodel.model".to_string(),
                data: model_xml.into_bytes(),
            },
            ZipEntry {
                name: "Metadata/plate_1.gcode".to_string(),
                data: gcode.to_vec(),
            },
            ZipEntry {
                name: "Metadata/arcweave_diagnostics.json".to_string(),
                data: diag_json,
            },
        ];

        write_zip(&entries)
    }
}

fn escape_xml(input: &str) -> String {
    input
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}
