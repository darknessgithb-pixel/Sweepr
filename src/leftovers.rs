//! Búsqueda de restos de un programa: configuración, caché, datos y estado.
//! Solo coincide por nombre EXACTO (normalizado), nunca por subcadena, para no
//! señalar archivos de otros programas.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use crate::model::{Category, InstalledApp, Leftover, Risk, Source};
use crate::safety::is_protected;
use crate::util::{
    cache_dir, clean_appimage_name, config_dir, data_dir, dir_size, home, normalize, state_dir,
};

/// Nombres demasiado genéricos o compartidos: nunca se usan para emparejar.
const SHARED: &[&str] = &[
    "autostart", "dconf", "pulse", "pipewire", "systemd", "gtk", "gtk3", "gtk4", "gtk30",
    "gtk40", "fontconfig", "fonts", "mime", "applications", "icons", "themes", "trash",
    "keyrings", "environment", "share", "local", "cache", "config", "state", "bin", "lib",
    "user", "users", "default", "common", "data", "desktop", "settings", "terminal", "files",
    "editor", "viewer", "player", "music", "video", "videos", "pictures", "documents",
    "downloads", "menus", "xdg", "flatpak", "snap", "dbus", "gnupg", "ssh", "kde", "gnome",
];

fn strip_suffixes(s: &str) -> String {
    const SUFFIXES: [&str; 11] = [
        "-stable", "-bin", "-git", "-beta", "-nightly", "-dev", "-desktop", "-appimage", "-gtk",
        "-qt", "-browser",
    ];
    let mut cur = s.to_lowercase();
    loop {
        let mut changed = false;
        for suf in SUFFIXES {
            if let Some(stripped) = cur.strip_suffix(suf) {
                cur = stripped.to_string();
                changed = true;
            }
        }
        if !changed {
            return cur;
        }
    }
}

fn finalize(raw: Vec<String>, filter_shared: bool) -> HashSet<String> {
    raw.iter()
        .map(|s| normalize(s))
        .filter(|n| n.len() >= 3 && !(filter_shared && SHARED.contains(&n.as_str())))
        .collect()
}

fn tokens_for(app: &InstalledApp) -> HashSet<String> {
    // Flatpak guarda todo en ~/.var/app/<id>: solo el id exacto.
    if app.source == Source::Flatpak {
        let raw: Vec<String> = app.package.iter().cloned().collect();
        return finalize(raw, false);
    }
    let mut raw: Vec<String> = vec![app.name.clone()];
    if let Some(p) = &app.package {
        raw.push(p.clone());
        raw.push(strip_suffixes(p));
    }
    if let Some(w) = &app.wm_class {
        raw.push(w.clone());
    }
    if let Some(b) = &app.exec_bin {
        raw.push(b.clone());
        raw.push(strip_suffixes(b));
    }
    if let Some(bp) = &app.binary_path {
        if let Some(stem) = bp.file_stem().and_then(|s| s.to_str()) {
            raw.push(clean_appimage_name(stem));
        }
    }
    finalize(raw, true)
}

fn risk_for(cat: Category) -> Risk {
    match cat {
        Category::Cache | Category::Config | Category::State => Risk::Safe,
        Category::Data => Risk::Caution,
        Category::System => Risk::Danger,
    }
}

fn scan_dir(
    dir: &Path,
    cat: Category,
    tokens: &HashSet<String>,
    dotfiles: bool,
    out: &mut Vec<Leftover>,
    seen: &mut HashSet<PathBuf>,
) {
    let rd = match fs::read_dir(dir) {
        Ok(r) => r,
        Err(_) => return,
    };
    for e in rd.flatten() {
        let path = e.path();
        let name = e.file_name().to_string_lossy().into_owned();
        let base = if dotfiles {
            match name.strip_prefix('.') {
                Some(b) => b.to_string(),
                None => continue,
            }
        } else {
            name.clone()
        };
        let is_dir = e.file_type().map_or(false, |t| t.is_dir());
        let stem = if is_dir {
            base.clone()
        } else {
            Path::new(&base)
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| base.clone())
        };
        let mut n = normalize(&stem);
        let mut hit = tokens.contains(&n);
        if !hit && n.ends_with("rc") {
            n.truncate(n.len() - 2);
            hit = tokens.contains(&n);
        }
        if !hit || is_protected(&path) || !seen.insert(path.clone()) {
            continue;
        }
        out.push(Leftover {
            size: dir_size(&path),
            risk: risk_for(cat),
            needs_root: cat == Category::System,
            category: cat,
            path,
        });
    }
}

pub fn find_leftovers(app: &InstalledApp) -> Vec<Leftover> {
    let tokens = tokens_for(app);
    let mut out = Vec::new();
    if tokens.is_empty() {
        return out;
    }
    let mut seen = HashSet::new();
    let h = home();

    if app.source == Source::Flatpak {
        scan_dir(&h.join(".var/app"), Category::Data, &tokens, false, &mut out, &mut seen);
    } else {
        scan_dir(&config_dir(), Category::Config, &tokens, false, &mut out, &mut seen);
        scan_dir(&cache_dir(), Category::Cache, &tokens, false, &mut out, &mut seen);
        scan_dir(&data_dir(), Category::Data, &tokens, false, &mut out, &mut seen);
        scan_dir(&state_dir(), Category::State, &tokens, false, &mut out, &mut seen);
        scan_dir(&h, Category::Config, &tokens, true, &mut out, &mut seen);
        if app.source == Source::Snap {
            scan_dir(&h.join("snap"), Category::Data, &tokens, false, &mut out, &mut seen);
        }
        if matches!(app.source, Source::Dpkg | Source::Pacman | Source::Rpm) {
            scan_dir(Path::new("/etc"), Category::System, &tokens, false, &mut out, &mut seen);
        }
    }
    out.sort_by(|a, b| b.size.cmp(&a.size));
    out
}
