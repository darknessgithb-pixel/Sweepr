//! Utilidades pequeñas: rutas XDG, tamaños y normalización de nombres.

use std::fs;
use std::path::{Path, PathBuf};

pub fn home() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/"))
}

fn xdg(var: &str, fallback: &str) -> PathBuf {
    match std::env::var_os(var) {
        Some(v) if !v.is_empty() => PathBuf::from(v),
        _ => home().join(fallback),
    }
}

pub fn config_dir() -> PathBuf {
    xdg("XDG_CONFIG_HOME", ".config")
}
pub fn cache_dir() -> PathBuf {
    xdg("XDG_CACHE_HOME", ".cache")
}
pub fn data_dir() -> PathBuf {
    xdg("XDG_DATA_HOME", ".local/share")
}
pub fn state_dir() -> PathBuf {
    xdg("XDG_STATE_HOME", ".local/state")
}

/// Minúsculas y solo letras/números: "Google-Chrome" -> "googlechrome".
pub fn normalize(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(|c| c.to_lowercase())
        .collect()
}

/// Tamaño total en bytes (sin seguir enlaces simbólicos).
pub fn dir_size(path: &Path) -> u64 {
    let meta = match fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(_) => return 0,
    };
    if meta.is_dir() {
        let mut total = 0;
        if let Ok(rd) = fs::read_dir(path) {
            for e in rd.flatten() {
                total += dir_size(&e.path());
            }
        }
        total
    } else if meta.is_file() {
        meta.len()
    } else {
        0
    }
}

pub fn human_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut v = bytes as f64;
    let mut i = 0;
    while v >= 1024.0 && i < UNITS.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    if i == 0 {
        format!("{} B", bytes)
    } else {
        format!("{:.1} {}", v, UNITS[i])
    }
}

pub fn has_command(cmd: &str) -> bool {
    std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).any(|d| d.join(cmd).is_file()))
        .unwrap_or(false)
}

/// "Obsidian-1.5.3-x86_64" -> "Obsidian"
pub fn clean_appimage_name(stem: &str) -> String {
    let parts: Vec<&str> = stem.split(|c| c == '-' || c == '_' || c == ' ').collect();
    let mut kept: Vec<&str> = Vec::new();
    for (i, p) in parts.iter().enumerate() {
        let l = p.to_lowercase();
        let starts_digit = l.chars().next().map_or(false, |c| c.is_ascii_digit());
        let is_version = l.starts_with('v') && l.chars().nth(1).map_or(false, |c| c.is_ascii_digit());
        let is_arch = matches!(
            l.as_str(),
            "x86" | "amd64" | "linux" | "appimage" | "arm64" | "aarch64" | "i386"
        );
        if i > 0 && (starts_digit || is_version || is_arch) {
            break;
        }
        kept.push(p);
    }
    let name = kept.join(" ");
    if name.is_empty() {
        stem.to_string()
    } else {
        name
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes() {
        assert_eq!(normalize("Google-Chrome"), "googlechrome");
        assert_eq!(normalize("gtk-3.0"), "gtk30");
    }

    #[test]
    fn cleans_appimage_names() {
        assert_eq!(clean_appimage_name("Obsidian-1.5.3"), "Obsidian");
        assert_eq!(clean_appimage_name("Kdenlive-24.02.0-x86_64"), "Kdenlive");
        assert_eq!(clean_appimage_name("balenaEtcher-linux-x64-1.0"), "balenaEtcher");
    }

    #[test]
    fn formats_sizes() {
        assert_eq!(human_size(512), "512 B");
        assert_eq!(human_size(2048), "2.0 KB");
    }
}
