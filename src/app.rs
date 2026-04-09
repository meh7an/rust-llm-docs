use anyhow::Result;
use chrono::Local;
use crossterm::event::{KeyCode, KeyEvent};
use std::path::{Path, PathBuf};

use crate::cargo_ops;
use crate::clipboard;
use crate::model::{ProjectConfig, ProjectRegistry};
use crate::prompt::LLM_REQUEST_PROMPT;
use crate::storage;
use crate::transform;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    ProjectList,
    CreateProject,
    ActionMenu,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CreateField {
    Name,
    RootDir,
}

impl CreateField {
    pub fn next(self) -> Self {
        match self {
            Self::Name => Self::RootDir,
            Self::RootDir => Self::Name,
        }
    }

    pub fn prev(self) -> Self {
        self.next()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActionItem {
    BuildApiDocs,
    CopyMini,
    CopyFull,
    CopyRequestPrompt,
    ExtractFromClipboard,
    Close,
}

impl ActionItem {
    const ITEMS: [ActionItem; 6] = [
        ActionItem::BuildApiDocs,
        ActionItem::CopyMini,
        ActionItem::CopyFull,
        ActionItem::CopyRequestPrompt,
        ActionItem::ExtractFromClipboard,
        ActionItem::Close,
    ];

    pub fn next(self) -> Self {
        let idx = Self::ITEMS.iter().position(|x| *x == self).unwrap_or(0);
        let next = (idx + 1) % Self::ITEMS.len();
        Self::ITEMS[next]
    }

    pub fn prev(self) -> Self {
        let idx = Self::ITEMS.iter().position(|x| *x == self).unwrap_or(0);
        let prev = if idx == 0 {
            Self::ITEMS.len() - 1
        } else {
            idx - 1
        };
        Self::ITEMS[prev]
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::BuildApiDocs => "Build API docs",
            Self::CopyMini => "Copy mini index",
            Self::CopyFull => "Copy full bundle",
            Self::CopyRequestPrompt => "Copy LLM request prompt",
            Self::ExtractFromClipboard => "Extract requested items",
            Self::Close => "Close",
        }
    }
}

pub struct App {
    pub registry: ProjectRegistry,
    pub selected_index: usize,
    pub screen: Screen,
    pub should_quit: bool,
    pub status: String,

    pub create_name: String,
    pub create_root_dir: String,
    pub create_field: CreateField,

    pub action_selected: ActionItem,
}

impl App {
    pub fn new() -> Result<Self> {
        let registry = storage::load_registry()?;
        Ok(Self {
            registry,
            selected_index: 0,
            screen: Screen::ProjectList,
            should_quit: false,
            status: String::from("Ready"),
            create_name: String::new(),
            create_root_dir: String::new(),
            create_field: CreateField::Name,
            action_selected: ActionItem::BuildApiDocs,
        })
    }

    pub fn on_key(&mut self, key: KeyEvent) -> Result<()> {
        match self.screen {
            Screen::ProjectList => self.handle_project_list_key(key),
            Screen::CreateProject => self.handle_create_project_key(key),
            Screen::ActionMenu => self.handle_action_menu_key(key),
        }
    }

    fn handle_project_list_key(&mut self, key: KeyEvent) -> Result<()> {
        match key.code {
            KeyCode::Char('q') => self.should_quit = true,
            KeyCode::Down | KeyCode::Char('j') => self.next_project(),
            KeyCode::Up | KeyCode::Char('k') => self.previous_project(),
            KeyCode::Char('n') => {
                self.screen = Screen::CreateProject;
                self.create_name.clear();
                self.create_root_dir.clear();
                self.create_field = CreateField::Name;
                self.status = String::from("Create a new project");
            }
            KeyCode::Enter => {
                if self.selected_project().is_some() {
                    self.screen = Screen::ActionMenu;
                    self.action_selected = ActionItem::BuildApiDocs;
                    self.status = String::from("Choose an action");
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn handle_create_project_key(&mut self, key: KeyEvent) -> Result<()> {
        match key.code {
            KeyCode::Esc => {
                self.screen = Screen::ProjectList;
                self.status = String::from("Create project cancelled");
            }
            KeyCode::Tab | KeyCode::Down => {
                self.create_field = self.create_field.next();
            }
            KeyCode::BackTab | KeyCode::Up => {
                self.create_field = self.create_field.prev();
            }
            KeyCode::Enter => {
                self.submit_project()?;
            }
            KeyCode::Backspace => match self.create_field {
                CreateField::Name => {
                    self.create_name.pop();
                }
                CreateField::RootDir => {
                    self.create_root_dir.pop();
                }
            },
            KeyCode::Char(c) => match self.create_field {
                CreateField::Name => self.create_name.push(c),
                CreateField::RootDir => self.create_root_dir.push(c),
            },
            _ => {}
        }
        Ok(())
    }

    fn handle_action_menu_key(&mut self, key: KeyEvent) -> Result<()> {
        match key.code {
            KeyCode::Esc => {
                self.screen = Screen::ProjectList;
                self.status = String::from("Action menu closed");
            }
            KeyCode::Down | KeyCode::Char('j') | KeyCode::Tab => {
                self.action_selected = self.action_selected.next();
            }
            KeyCode::Up | KeyCode::Char('k') | KeyCode::BackTab => {
                self.action_selected = self.action_selected.prev();
            }
            KeyCode::Enter => match self.action_selected {
                ActionItem::BuildApiDocs => {
                    self.build_selected_project_api_docs()?;
                    self.screen = Screen::ProjectList;
                }
                ActionItem::CopyMini => {
                    self.copy_selected_project_mini()?;
                    self.screen = Screen::ProjectList;
                }
                ActionItem::CopyFull => {
                    self.copy_selected_project_full()?;
                    self.screen = Screen::ProjectList;
                }
                ActionItem::CopyRequestPrompt => {
                    self.copy_request_prompt()?;
                    self.screen = Screen::ProjectList;
                }
                ActionItem::ExtractFromClipboard => {
                    self.extract_selected_project_from_clipboard()?;
                    self.screen = Screen::ProjectList;
                }
                ActionItem::Close => {
                    self.screen = Screen::ProjectList;
                    self.status = String::from("Action menu closed");
                }
            },
            _ => {}
        }
        Ok(())
    }

    fn submit_project(&mut self) -> Result<()> {
        let name = self.create_name.trim();
        let root = self.create_root_dir.trim();

        if name.is_empty() {
            self.status = String::from("Project name cannot be empty");
            return Ok(());
        }

        if root.is_empty() {
            self.status = String::from("Project root directory cannot be empty");
            return Ok(());
        }

        if self.registry.projects.iter().any(|p| p.name == name) {
            self.status = format!("A project named '{}' already exists", name);
            return Ok(());
        }

        let root_dir = PathBuf::from(root);
        let discovered = match cargo_ops::discover_project(&root_dir) {
            Ok(project) => project,
            Err(err) => {
                self.status = format!("Validation failed: {err}");
                return Ok(());
            }
        };

        let output_dir = storage::data_dir()?.join(name);

        let project = ProjectConfig {
            name: name.to_string(),
            root_dir: discovered.root_dir,
            manifest_path: discovered.manifest_path,
            output_dir,
            workspace: discovered.workspace,
            all_features: true,
            packages: discovered.packages,
            last_indexed_at: None,
            last_api_stats: None,
        };

        self.registry.projects.push(project);
        self.registry.projects.sort_by(|a, b| a.name.cmp(&b.name));
        storage::save_registry(&self.registry)?;

        self.selected_index = self
            .registry
            .projects
            .iter()
            .position(|p| p.name == name)
            .unwrap_or(0);

        let selected = &self.registry.projects[self.selected_index];
        self.screen = Screen::ProjectList;
        self.status = format!(
            "Project '{}' added ({} package{})",
            selected.name,
            selected.packages.len(),
            if selected.packages.len() == 1 {
                ""
            } else {
                "s"
            }
        );
        Ok(())
    }

    fn build_selected_project_api_docs(&mut self) -> Result<()> {
        let Some(project) = self.selected_project().cloned() else {
            self.status = String::from("No project selected");
            return Ok(());
        };

        self.status = format!("Building API docs for '{}'...", project.name);

        let _artifacts = match cargo_ops::build_rustdoc_json(
            &project.manifest_path,
            &project.packages,
            project.all_features,
            &project.output_dir,
        ) {
            Ok(artifacts) => artifacts,
            Err(err) => {
                self.status = format!("Raw build failed: {err}");
                return Ok(());
            }
        };

        let raw_dir = self.raw_dir(&project);
        let raw_crates = match transform::load_raw_crates(&raw_dir) {
            Ok(raw) => raw,
            Err(err) => {
                self.status = format!("Load failed: {err}");
                return Ok(());
            }
        };

        let full = transform::build_full_bundle(&raw_crates);
        let mini = transform::build_mini_bundle(&full);
        let stats = full.stats();

        let full_path = self.full_json_path(&project);
        let mini_path = self.mini_json_path(&project);

        if let Err(err) = transform::write_json_file(&full_path, &full) {
            self.status = format!("Failed to write full.json: {err}");
            return Ok(());
        }

        if let Err(err) = transform::write_json_file(&mini_path, &mini) {
            self.status = format!("Failed to write mini.json: {err}");
            return Ok(());
        }

        if let Some(selected) = self.registry.projects.get_mut(self.selected_index) {
            selected.last_indexed_at = Some(Local::now());
            selected.last_api_stats = Some(stats.clone());
        }
        storage::save_registry(&self.registry)?;

        self.status = format!(
            "Built docs: fns={} structs={} enums={} traits={} aliases={}",
            stats.functions, stats.structs, stats.enums, stats.traits, stats.aliases,
        );
        Ok(())
    }

    fn copy_selected_project_mini(&mut self) -> Result<()> {
        let Some(project) = self.selected_project() else {
            self.status = String::from("No project selected");
            return Ok(());
        };

        let path = self.mini_json_path(project);
        if !path.exists() {
            self.status = String::from("mini.json not built yet");
            return Ok(());
        }

        match clipboard::copy_file_to_clipboard(&path) {
            Ok(()) => self.status = String::from("Copied mini index to clipboard"),
            Err(err) => self.status = format!("Copy mini failed: {err}"),
        }
        Ok(())
    }

    fn copy_selected_project_full(&mut self) -> Result<()> {
        let Some(project) = self.selected_project() else {
            self.status = String::from("No project selected");
            return Ok(());
        };

        let path = self.full_json_path(project);
        if !path.exists() {
            self.status = String::from("full.json not built yet");
            return Ok(());
        }

        match clipboard::copy_file_to_clipboard(&path) {
            Ok(()) => self.status = String::from("Copied full bundle to clipboard"),
            Err(err) => self.status = format!("Copy full failed: {err}"),
        }
        Ok(())
    }

    fn copy_request_prompt(&mut self) -> Result<()> {
        match clipboard::copy_text_to_clipboard(LLM_REQUEST_PROMPT) {
            Ok(()) => self.status = String::from("Copied LLM request prompt to clipboard"),
            Err(err) => self.status = format!("Copy prompt failed: {err}"),
        }
        Ok(())
    }

    fn extract_selected_project_from_clipboard(&mut self) -> Result<()> {
        let Some(project) = self.selected_project() else {
            self.status = String::from("No project selected");
            return Ok(());
        };

        let full_path = self.full_json_path(project);
        if !full_path.exists() {
            self.status = String::from("full.json not built yet");
            return Ok(());
        }

        let request = match clipboard::parse_requested_paths_from_clipboard() {
            Ok(request) => request,
            Err(err) => {
                self.status = format!("Clipboard parse failed: {err}");
                return Ok(());
            }
        };

        let full = match transform::load_full_bundle(&full_path) {
            Ok(bundle) => bundle,
            Err(err) => {
                self.status = format!("Failed to load full.json: {err}");
                return Ok(());
            }
        };

        let extracted = transform::extract_requested_items_smart(
            &full,
            &request.items,
            request.prefix_mode,
            request.include_related,
        );
        let result_path = self.last_extract_path(project);

        if let Err(err) = transform::write_json_file(&result_path, &extracted) {
            self.status = format!("Failed to save last-extract.json: {err}");
            return Ok(());
        }

        let json = match serde_json::to_string_pretty(&extracted) {
            Ok(json) => json,
            Err(err) => {
                self.status = format!("Failed to serialize extraction result: {err}");
                return Ok(());
            }
        };

        match clipboard::copy_text_to_clipboard(&json) {
            Ok(()) => {
                self.status = format!(
                    "Extracted {}/{}; missing {}; suggestions {}; copied result",
                    extracted.meta.matched_count,
                    extracted.meta.requested_count,
                    extracted.meta.missing_count,
                    extracted
                        .suggestions
                        .iter()
                        .filter(|s| !s.suggestions.is_empty())
                        .count(),
                );
            }
            Err(err) => {
                self.status = format!("Saved extract, but clipboard copy failed: {err}");
            }
        }

        Ok(())
    }

    fn next_project(&mut self) {
        if self.registry.projects.is_empty() {
            self.selected_index = 0;
            return;
        }
        self.selected_index = (self.selected_index + 1) % self.registry.projects.len();
    }

    fn previous_project(&mut self) {
        if self.registry.projects.is_empty() {
            self.selected_index = 0;
            return;
        }
        self.selected_index = if self.selected_index == 0 {
            self.registry.projects.len() - 1
        } else {
            self.selected_index - 1
        };
    }

    pub fn selected_project(&self) -> Option<&ProjectConfig> {
        self.registry.projects.get(self.selected_index)
    }

    pub fn raw_dir(&self, project: &ProjectConfig) -> PathBuf {
        project.output_dir.join("raw")
    }

    pub fn full_json_path(&self, project: &ProjectConfig) -> PathBuf {
        project.output_dir.join("full.json")
    }

    pub fn mini_json_path(&self, project: &ProjectConfig) -> PathBuf {
        project.output_dir.join("mini.json")
    }

    pub fn last_extract_path(&self, project: &ProjectConfig) -> PathBuf {
        project.output_dir.join("last-extract.json")
    }

    pub fn exists(path: &Path) -> bool {
        path.exists()
    }
}
