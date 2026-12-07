//! Presets: os de fábrica (`hope_graph::presets::all`) e os do usuário, guardados como JSON em
//! `<pasta de dados>/hope/presets/` (`~/.local/share` no Linux, `%APPDATA%` no Windows).

use hope_graph::{presets, Patch};
use std::path::{Path, PathBuf};

pub fn user_dir() -> Option<PathBuf> {
    dirs::data_dir().map(|d| d.join("hope").join("presets"))
}

/// Nome de arquivo seguro (sem barras nem caracteres que o Windows recusa).
fn file_stem(name: &str) -> String {
    let s: String = name
        .chars()
        .map(|c| if c.is_alphanumeric() || c == ' ' || c == '-' || c == '_' { c } else { '_' })
        .collect();
    let s = s.trim().to_string();
    if s.is_empty() {
        "PRESET".to_string()
    } else {
        s
    }
}

/// Presets do usuário numa pasta, em ordem alfabética. Arquivos que não abrem são ignorados.
pub fn list_user_in(dir: &Path) -> Vec<Patch> {
    let mut files: Vec<PathBuf> = match std::fs::read_dir(dir) {
        Ok(rd) => rd.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "json")).collect(),
        Err(_) => return Vec::new(),
    };
    files.sort_by_key(|p| p.file_stem().map(|s| s.to_string_lossy().to_lowercase()));
    files
        .iter()
        .filter_map(|p| std::fs::read_to_string(p).ok())
        .filter_map(|s| Patch::from_json(&s).ok())
        .collect()
}

/// Fábrica primeiro, depois os do usuário.
pub fn list_presets_in(dir: Option<&Path>) -> Vec<Patch> {
    let mut all = presets::all();
    if let Some(d) = dir {
        all.extend(list_user_in(d));
    }
    all
}

pub fn list_presets() -> Vec<Patch> {
    list_presets_in(user_dir().as_deref())
}

/// Grava o patch com um nome livre (não sobrescreve: acrescenta " 2", " 3"… se já existir).
/// Devolve o nome usado.
pub fn save_in(dir: &Path, patch: &Patch) -> std::io::Result<String> {
    std::fs::create_dir_all(dir)?;
    let base = file_stem(&patch.name);
    let mut name = base.clone();
    let mut n = 2;
    while dir.join(format!("{name}.json")).exists() {
        name = format!("{base} {n}");
        n += 1;
    }
    let mut p = patch.clone();
    p.name = name.clone();
    std::fs::write(dir.join(format!("{name}.json")), p.to_json())?;
    Ok(name)
}

pub fn save(patch: &Patch) -> std::io::Result<String> {
    match user_dir() {
        Some(d) => save_in(&d, patch),
        None => Err(std::io::Error::new(std::io::ErrorKind::NotFound, "sem pasta de dados")),
    }
}
