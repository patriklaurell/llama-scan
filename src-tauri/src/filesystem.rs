use serde::Serialize;
use std::path::{Path, PathBuf};

const DEFAULT_MAX_DEPTH: usize = 3;
const DEFAULT_MAX_ENTRIES: usize = 200;

#[derive(Debug, Serialize, Clone)]
pub struct DirectoryNode {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub children: Vec<DirectoryNode>,
}

pub fn expand_tilde(path: &str) -> PathBuf {
    if path == "~" || path.starts_with("~/") {
        if let Ok(home) = std::env::var("HOME") {
            let trimmed = path.trim_start_matches("~/");
            return PathBuf::from(home).join(trimmed);
        }
    }
    PathBuf::from(path)
}

fn read_dir_sorted(path: &Path) -> Result<Vec<PathBuf>, String> {
    let mut entries = Vec::new();
    let read_dir = std::fs::read_dir(path).map_err(|e| format!("Failed to read {}: {}", path.display(), e))?;
    for entry in read_dir {
        let entry = entry.map_err(|e| format!("Failed to read entry in {}: {}", path.display(), e))?;
        entries.push(entry.path());
    }
    entries.sort_by_key(|path| path.file_name().map(|name| name.to_string_lossy().to_string()));
    Ok(entries)
}

fn build_tree(
    path: &Path,
    depth: usize,
    max_depth: usize,
    max_entries: usize,
) -> Result<DirectoryNode, String> {
    let metadata = std::fs::metadata(path)
        .map_err(|e| format!("Failed to access {}: {}", path.display(), e))?;
    let is_dir = metadata.is_dir();
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_else(|| path.display().to_string());

    let mut children = Vec::new();
    if is_dir && depth < max_depth {
        let entries = read_dir_sorted(path)?;
        for entry_path in entries.into_iter().take(max_entries) {
            if let Some(name) = entry_path.file_name().map(|name| name.to_string_lossy().to_string()) {
                if name.starts_with('.') {
                    continue;
                }
            }
            let child = build_tree(&entry_path, depth + 1, max_depth, max_entries)?;
            children.push(child);
        }
    }

    Ok(DirectoryNode {
        name,
        path: path.display().to_string(),
        is_dir,
        children,
    })
}

fn render_tree_lines(node: &DirectoryNode, indent: usize, lines: &mut Vec<String>) {
    let prefix = "  ".repeat(indent);
    let label = if node.is_dir {
        format!("{}{}/", prefix, node.name)
    } else {
        format!("{}{}", prefix, node.name)
    };
    lines.push(label);
    for child in &node.children {
        render_tree_lines(child, indent + 1, lines);
    }
}

pub fn directory_tree_for_prompt(root_folder: &str) -> Result<String, String> {
    let root_path = expand_tilde(root_folder);
    let tree = build_tree(&root_path, 0, DEFAULT_MAX_DEPTH, DEFAULT_MAX_ENTRIES)?;
    let mut lines = Vec::new();
    render_tree_lines(&tree, 0, &mut lines);
    Ok(lines.join("\n"))
}

pub fn directory_tree_for_prompt_multi(root_folders: &[String]) -> Result<String, String> {
    let mut lines = Vec::new();
    for root in root_folders {
        let root_path = expand_tilde(root);
        let label = root_path
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_else(|| root_path.display().to_string());
        lines.push(format!("{} => {}", label, root_path.display()));
    }
    Ok(lines.join("\n"))
}

#[tauri::command]
pub async fn get_directory_tree(
    root_folder: String,
    max_depth: Option<usize>,
) -> Result<DirectoryNode, String> {
    let depth = max_depth.unwrap_or(DEFAULT_MAX_DEPTH);
    let root_path = expand_tilde(&root_folder);
    tauri::async_runtime::spawn_blocking(move || build_tree(&root_path, 0, depth, DEFAULT_MAX_ENTRIES))
        .await
        .map_err(|e| format!("Failed to build directory tree: {}", e))?
}
