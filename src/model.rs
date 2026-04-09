use chrono::{DateTime, Local};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectConfig {
    pub name: String,
    pub root_dir: PathBuf,
    pub manifest_path: PathBuf,
    pub output_dir: PathBuf,
    pub workspace: bool,
    pub all_features: bool,
    pub packages: Vec<String>,
    pub last_indexed_at: Option<DateTime<Local>>,
    pub last_api_stats: Option<ApiStats>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ProjectRegistry {
    pub projects: Vec<ProjectConfig>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ApiStats {
    pub functions: usize,
    pub structs: usize,
    pub enums: usize,
    pub traits: usize,
    pub aliases: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ApiBundle {
    pub functions: Vec<ApiFunction>,
    pub structs: Vec<ApiStruct>,
    pub enums: Vec<ApiEnum>,
    pub traits: Vec<ApiTrait>,
    pub aliases: Vec<ApiAlias>,
}

impl ApiBundle {
    pub fn stats(&self) -> ApiStats {
        ApiStats {
            functions: self.functions.len(),
            structs: self.structs.len(),
            enums: self.enums.len(),
            traits: self.traits.len(),
            aliases: self.aliases.len(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiSignature {
    pub inputs: Vec<ApiParam>,
    pub output: String,
    pub is_async: bool,
    pub is_const: bool,
    pub is_unsafe: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiParam {
    pub name: String,
    pub ty: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiFunction {
    pub kind: String,
    pub name: String,
    pub full_path: String,
    pub docs: String,
    pub source: String,
    pub signature: ApiSignature,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiField {
    pub name: String,
    pub docs: String,
    pub visibility: String,
    pub ty: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiMethod {
    pub name: String,
    pub full_path: String,
    pub docs: String,
    pub source: String,
    pub signature: ApiSignature,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiStruct {
    pub kind: String,
    pub name: String,
    pub full_path: String,
    pub docs: String,
    pub source: String,
    pub fields: Vec<ApiField>,
    pub methods: Vec<ApiMethod>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiVariant {
    pub name: String,
    pub docs: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiEnum {
    pub kind: String,
    pub name: String,
    pub full_path: String,
    pub docs: String,
    pub source: String,
    pub variants: Vec<ApiVariant>,
    pub methods: Vec<ApiMethod>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiTraitMethod {
    pub name: String,
    pub docs: String,
    pub signature: ApiSignature,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiTrait {
    pub kind: String,
    pub name: String,
    pub full_path: String,
    pub docs: String,
    pub source: String,
    pub items: Vec<ApiTraitMethod>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiAlias {
    pub kind: String,
    pub name: String,
    pub full_path: String,
    pub docs: String,
    pub source: String,
    pub ty: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct MiniApiBundle {
    pub functions: Vec<MiniFunction>,
    pub structs: Vec<MiniStruct>,
    pub enums: Vec<MiniEnum>,
    pub traits: Vec<MiniTrait>,
    pub aliases: Vec<MiniAlias>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MiniFunction {
    pub kind: String,
    pub full_path: String,
    pub docs: String,
    pub signature: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MiniStruct {
    pub kind: String,
    pub full_path: String,
    pub docs: String,
    pub fields: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MiniEnum {
    pub kind: String,
    pub full_path: String,
    pub docs: String,
    pub variants: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MiniTrait {
    pub kind: String,
    pub full_path: String,
    pub docs: String,
    pub items: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MiniAlias {
    pub kind: String,
    pub full_path: String,
    pub docs: String,
    pub ty: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MissingSuggestion {
    pub requested: String,
    pub suggestions: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ExtractionMetadata {
    pub requested_count: usize,
    pub matched_count: usize,
    pub missing_count: usize,
    pub prefix_mode: bool,
    pub include_related: bool,
}
