use arcweave_core::model::{MachineProfile, ToolpathIR};

use crate::base64_io::decode_base64;
use crate::error::FormatError;
use crate::md5::md5_hex;
use crate::zip_io::{ZipEntry, write_zip};

/// Packages G-code, MD5 digest, diagnostics, and optional preserved 3MF metadata into `.gcode.3mf`.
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
        let gcode_md5 = md5_hex(gcode);

        if let Some(meta) = &machine.templates.container_metadata
            && let Some(preserved) = meta.get("preserved_entries").and_then(|v| v.as_object())
            && !preserved.is_empty()
        {
            let mut entries = Vec::with_capacity(preserved.len() + 3);
            let mut has_content_types = false;
            for (name, val) in preserved {
                let Some(b64) = val.as_str() else {
                    continue;
                };
                let mut data = decode_base64(b64).map_err(|e| {
                    FormatError::InvalidContainer(format!(
                        "invalid base64 for preserved 3MF entry '{name}': {e}"
                    ))
                })?;
                if name.eq_ignore_ascii_case("[Content_Types].xml") {
                    has_content_types = true;
                    data = ensure_content_types_extensions(&data);
                }
                entries.push(ZipEntry {
                    name: name.clone(),
                    data,
                });
            }
            if !has_content_types {
                entries.push(ZipEntry {
                    name: "[Content_Types].xml".to_string(),
                    data: default_content_types().into_bytes(),
                });
            }
            entries.push(ZipEntry {
                name: "Metadata/plate_1.gcode".to_string(),
                data: gcode.to_vec(),
            });
            entries.push(ZipEntry {
                name: "Metadata/plate_1.gcode.md5".to_string(),
                data: gcode_md5.into_bytes(),
            });
            entries.push(ZipEntry {
                name: "Metadata/arcweave_diagnostics.json".to_string(),
                data: diag_json,
            });
            return write_zip(&entries);
        }

        let content_types = default_content_types();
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
                data: content_types.into_bytes(),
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
                name: "Metadata/plate_1.gcode.md5".to_string(),
                data: gcode_md5.into_bytes(),
            },
            ZipEntry {
                name: "Metadata/arcweave_diagnostics.json".to_string(),
                data: diag_json,
            },
        ];

        write_zip(&entries)
    }
}

fn default_content_types() -> String {
    r#"<?xml version="1.0" encoding="UTF-8"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
  <Default Extension="model" ContentType="application/vnd.ms-package.3dmanufacturing-3dmodel+xml"/>
  <Default Extension="gcode" ContentType="text/x-gcode"/>
  <Default Extension="md5" ContentType="text/plain"/>
  <Default Extension="json" ContentType="application/json"/>
</Types>
"#
    .to_string()
}

fn ensure_content_types_extensions(raw: &[u8]) -> Vec<u8> {
    let mut text = String::from_utf8_lossy(raw).into_owned();
    let lower = text.to_ascii_lowercase();
    let mut additions = String::new();
    if !lower.contains("extension=\"gcode\"") {
        additions.push_str(
            "  <Default Extension=\"gcode\" ContentType=\"text/x-gcode\"/>\n",
        );
    }
    if !lower.contains("extension=\"md5\"") {
        additions.push_str(
            "  <Default Extension=\"md5\" ContentType=\"text/plain\"/>\n",
        );
    }
    if !lower.contains("extension=\"json\"") {
        additions.push_str(
            "  <Default Extension=\"json\" ContentType=\"application/json\"/>\n",
        );
    }
    if !additions.is_empty()
        && let Some(pos) = text.rfind("</Types>")
    {
        text.insert_str(pos, &additions);
    }
    text.into_bytes()
}

fn escape_xml(input: &str) -> String {
    input
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}
