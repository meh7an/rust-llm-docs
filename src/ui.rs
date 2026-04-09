use ratatui::{
    Frame,
    layout::{Constraint, Direction, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Clear, List, ListItem, ListState, Paragraph, Wrap},
};

use crate::app::{ActionItem, App, CreateField, Screen};

pub fn draw(frame: &mut Frame, app: &App) {
    draw_project_list(frame, app);

    match app.screen {
        Screen::ProjectList => {}
        Screen::CreateProject => draw_create_project_modal(frame, app),
        Screen::ActionMenu => draw_action_menu_modal(frame, app),
    }
}

fn draw_project_list(frame: &mut Frame, app: &App) {
    let root_chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Min(8),
            Constraint::Length(3),
        ])
        .split(frame.area());

    let body_chunks = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(45), Constraint::Percentage(55)])
        .split(root_chunks[1]);

    let title =
        Paragraph::new("Rust LLM Docs").block(Block::default().borders(Borders::ALL).title("App"));
    frame.render_widget(title, root_chunks[0]);

    let items: Vec<ListItem> = if app.registry.projects.is_empty() {
        vec![ListItem::new("No projects yet. Press 'n' to create one.")]
    } else {
        app.registry
            .projects
            .iter()
            .map(|p| {
                ListItem::new(vec![
                    Line::from(Span::styled(
                        p.name.clone(),
                        Style::default().add_modifier(Modifier::BOLD),
                    )),
                    Line::from(format!("{}", p.root_dir.display())),
                ])
            })
            .collect()
    };

    let list = List::new(items)
        .block(Block::default().borders(Borders::ALL).title("Projects"))
        .highlight_style(Style::default().add_modifier(Modifier::REVERSED))
        .highlight_symbol("> ");

    let mut state = ListState::default();
    if !app.registry.projects.is_empty() {
        state.select(Some(app.selected_index));
    }
    frame.render_stateful_widget(list, body_chunks[0], &mut state);

    let details_text = if let Some(project) = app.selected_project() {
        let packages = if project.packages.is_empty() {
            String::from("(none discovered)")
        } else {
            project.packages.join("\n")
        };

        let indexed = project
            .last_indexed_at
            .map(|t| t.format("%Y-%m-%d %H:%M:%S").to_string())
            .unwrap_or_else(|| String::from("never"));

        let stats_text = project
            .last_api_stats
            .as_ref()
            .map(|s| {
                format!(
                    "functions={}  structs={}  enums={}  traits={}  aliases={}",
                    s.functions, s.structs, s.enums, s.traits, s.aliases
                )
            })
            .unwrap_or_else(|| String::from("not built yet"));

        let raw_exists = if App::exists(&app.raw_dir(project)) {
            "yes"
        } else {
            "no"
        };
        let full_exists = if App::exists(&app.full_json_path(project)) {
            "yes"
        } else {
            "no"
        };
        let mini_exists = if App::exists(&app.mini_json_path(project)) {
            "yes"
        } else {
            "no"
        };
        let extract_exists = if App::exists(&app.last_extract_path(project)) {
            "yes"
        } else {
            "no"
        };

        format!(
            "Name: {}\n\nRoot: {}\n\nManifest: {}\n\nOutput: {}\n\nWorkspace: {}\n\nAll features: {}\n\nLast indexed: {}\n\nAPI stats: {}\n\nArtifacts:\n  raw/: {}\n  full.json: {}\n  mini.json: {}\n  last-extract.json: {}\n\nPackages ({}):\n{}",
            project.name,
            project.root_dir.display(),
            project.manifest_path.display(),
            project.output_dir.display(),
            if project.workspace { "yes" } else { "no" },
            if project.all_features { "yes" } else { "no" },
            indexed,
            stats_text,
            raw_exists,
            full_exists,
            mini_exists,
            extract_exists,
            project.packages.len(),
            packages,
        )
    } else {
        String::from("Select or create a project to see details.")
    };

    let details = Paragraph::new(details_text)
        .wrap(Wrap { trim: false })
        .block(Block::default().borders(Borders::ALL).title("Details"));
    frame.render_widget(details, body_chunks[1]);

    let footer = Paragraph::new("n: new project   Enter: actions   j/k or ↑/↓: move   q: quit")
        .block(Block::default().borders(Borders::ALL).title("Help"));
    frame.render_widget(footer, root_chunks[2]);

    let status_area = Rect {
        x: root_chunks[2].x,
        y: root_chunks[2].y.saturating_sub(1),
        width: root_chunks[2].width,
        height: 1,
    };
    let status = Paragraph::new(app.status.as_str());
    frame.render_widget(status, status_area);
}

fn draw_create_project_modal(frame: &mut Frame, app: &App) {
    let area = centered_rect(70, 40, frame.area());
    frame.render_widget(Clear, area);

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Length(3),
            Constraint::Length(3),
            Constraint::Min(1),
        ])
        .split(area);

    let name_title = if app.create_field == CreateField::Name {
        "Name *"
    } else {
        "Name"
    };

    let root_title = if app.create_field == CreateField::RootDir {
        "Root directory *"
    } else {
        "Root directory"
    };

    let block = Block::default()
        .borders(Borders::ALL)
        .title("Create Project");
    frame.render_widget(block, area);

    let name = Paragraph::new(app.create_name.as_str())
        .block(Block::default().borders(Borders::ALL).title(name_title));
    frame.render_widget(name, chunks[0]);

    let root = Paragraph::new(app.create_root_dir.as_str())
        .block(Block::default().borders(Borders::ALL).title(root_title));
    frame.render_widget(root, chunks[1]);

    let help = Paragraph::new("Tab: switch field   Enter: validate and save   Esc: cancel")
        .block(Block::default().borders(Borders::ALL).title("Create Help"));
    frame.render_widget(help, chunks[2]);
}

fn draw_action_menu_modal(frame: &mut Frame, app: &App) {
    let area = centered_rect(50, 34, frame.area());
    frame.render_widget(Clear, area);

    let items = [
        ActionItem::BuildApiDocs,
        ActionItem::CopyMini,
        ActionItem::CopyFull,
        ActionItem::CopyRequestPrompt,
        ActionItem::ExtractFromClipboard,
        ActionItem::Close,
    ]
    .into_iter()
    .map(|item| ListItem::new(item.title()))
    .collect::<Vec<_>>();

    let list = List::new(items)
        .block(
            Block::default()
                .borders(Borders::ALL)
                .title("Project Actions"),
        )
        .highlight_style(Style::default().add_modifier(Modifier::REVERSED))
        .highlight_symbol("> ");

    let mut state = ListState::default();
    let selected = match app.action_selected {
        ActionItem::BuildApiDocs => 0,
        ActionItem::CopyMini => 1,
        ActionItem::CopyFull => 2,
        ActionItem::CopyRequestPrompt => 3,
        ActionItem::ExtractFromClipboard => 4,
        ActionItem::Close => 5,
    };
    state.select(Some(selected));

    frame.render_stateful_widget(list, area, &mut state);
}

fn centered_rect(percent_x: u16, percent_y: u16, area: Rect) -> Rect {
    let popup_layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Percentage((100 - percent_y) / 2),
            Constraint::Percentage(percent_y),
            Constraint::Percentage((100 - percent_y) / 2),
        ])
        .split(area);

    Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage((100 - percent_x) / 2),
            Constraint::Percentage(percent_x),
            Constraint::Percentage((100 - percent_x) / 2),
        ])
        .split(popup_layout[1])[1]
}
