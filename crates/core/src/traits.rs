use serde::{Deserialize, Serialize};

use crate::error::CoreError;
use crate::model::{MachineProfile, MaterialProfile, ProjectSpec, ToolpathIR};

/// Static metadata describing a parametric toolpath generator.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GeneratorMetadata {
    pub id: String,
    pub name: String,
    pub description: String,
    pub category: String,
}

/// Declarative parameter type used by SolidCraft UI, CLI, and browser UIs.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ParameterType {
    Float {
        min: f64,
        max: f64,
        step: f64,
        default: f64,
    },
    Integer {
        min: i64,
        max: i64,
        default: i64,
    },
    Boolean {
        default: bool,
    },
    Enum {
        options: Vec<String>,
        default: String,
    },
}

/// One parameter field in a generator's schema.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParameterField {
    pub key: String,
    pub label: String,
    pub unit: Option<String>,
    pub group: String,
    pub description: String,
    pub param_type: ParameterType,
}

/// Single-source-of-truth parameter schema for a generator.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParameterSchema {
    pub fields: Vec<ParameterField>,
}

/// Describes a parametric non-planar or calibration toolpath generator.
pub trait PathGenerator: Send + Sync {
    fn id(&self) -> &'static str;
    fn metadata(&self) -> GeneratorMetadata;
    fn parameter_schema(&self) -> ParameterSchema;
    fn generate(
        &self,
        spec: &ProjectSpec,
        machine: &MachineProfile,
        materials: &[MaterialProfile],
    ) -> Result<ToolpathIR, CoreError>;
}
