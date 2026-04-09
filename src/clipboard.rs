use anyhow::{Context, Result};
use arboard::Clipboard;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

use crate::model::{
    ApiAlias, ApiEnum, ApiFunction, ApiStruct, ApiTrait, ExtractionMetadata, MissingSuggestion,
};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ExtractedBundle {
    pub functions: Vec<ApiFunction>,
    pub structs: Vec<ApiStruct>,
    pub enums: Vec<ApiEnum>,
    pub traits: Vec<ApiTrait>,
    pub aliases: Vec<ApiAlias>,
    pub missing: Vec<String>,
    pub suggestions: Vec<MissingSuggestion>,
    pub meta: ExtractionMetadata,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum ClipboardRequest {
    Array(Vec<String>),
    Wrapped {
        items: Vec<String>,
        #[serde(default)]
        prefix_mode: bool,
        #[serde(default)]
        include_related: bool,
    },
}

#[derive(Debug, Clone)]
pub struct ParsedClipboardRequest {
    pub items: Vec<String>,
    pub prefix_mode: bool,
    pub include_related: bool,
}

pub fn copy_file_to_clipboard(path: &Path) -> Result<()> {
    let content =
        fs::read_to_string(path).with_context(|| format!("failed to read {}", path.display()))?;
    copy_text_to_clipboard(&content)
}

pub fn copy_text_to_clipboard(text: &str) -> Result<()> {
    let mut clipboard = Clipboard::new().context("failed to access clipboard")?;
    clipboard
        .set_text(text.to_string())
        .context("failed to write to clipboard")?;
    Ok(())
}

pub fn read_text_from_clipboard() -> Result<String> {
    let mut clipboard = Clipboard::new().context("failed to access clipboard")?;
    clipboard
        .get_text()
        .context("failed to read text from clipboard")
}

pub fn parse_requested_paths_from_clipboard() -> Result<ParsedClipboardRequest> {
    let text = read_text_from_clipboard()?;
    let request: ClipboardRequest = serde_json::from_str(&text)
        .context("clipboard content is not a valid JSON array or request object")?;

    let parsed = match request {
        ClipboardRequest::Array(items) => ParsedClipboardRequest {
            items,
            prefix_mode: false,
            include_related: false,
        },
        ClipboardRequest::Wrapped {
            items,
            prefix_mode,
            include_related,
        } => ParsedClipboardRequest {
            items,
            prefix_mode,
            include_related,
        },
    };

    Ok(parsed)
}
