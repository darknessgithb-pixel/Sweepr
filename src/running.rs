//! Detección de procesos en ejecución leyendo /proc (sin dependencias externas).

use std::collections::HashSet;
use std::fs;
use std::path::Path;

use crate::model::{InstalledApp, Source};

#[derive(Default, Clone)]
pub struct Snapshot {
    /// Nombres en minúsculas: ejecutable, comm y argv[0].
    pub names: HashSet<String>,
    /// Rutas completas de los ejecutables en marcha.
    pub exe_paths: HashSet<String>,
    pub appimages: HashSet<String>,
    pub flatpak_ids: HashSet<String>,
    pub snaps: HashSet<String>,
}

fn base(s: &str) -> String {
    Path::new(s)
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

pub fn snapshot() -> Snapshot {
    let mut snap = Snapshot::default();
    let rd = match fs::read_dir("/proc") {
        Ok(r) => r,
        Err(_) => return snap,
    };
    for e in rd.flatten() {
        let fname = e.file_name().to_string_lossy().into_owned();
        if fname.is_empty() || !fname.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        let dir = e.path();
        if let Ok(exe) = fs::read_link(dir.join("exe")) {
            let s = exe.to_string_lossy().trim_end_matches(" (deleted)").to_string();
            snap.names.insert(base(&s));
            snap.exe_paths.insert(s);
        }
        if let Ok(c) = fs::read_to_string(dir.join("comm")) {
            snap.names.insert(c.trim().to_lowercase());
        }
        if let Ok(bytes) = fs::read(dir.join("cmdline")) {
            let text = String::from_utf8_lossy(&bytes).into_owned();
            if let Some(c0) = text.split('\0').next() {
                if !c0.is_empty() {
                    snap.names.insert(base(c0));
                    if c0.to_lowercase().ends_with(".appimage") {
                        snap.appimages.insert(c0.to_string());
                    }
                }
            }
        }
        // Solo legible para procesos del mismo usuario; si falla, se ignora.
        if let Ok(bytes) = fs::read(dir.join("environ")) {
            let text = String::from_utf8_lossy(&bytes).into_owned();
            for var in text.split('\0') {
                if let Some(v) = var.strip_prefix("APPIMAGE=") {
                    snap.appimages.insert(v.to_string());
                } else if let Some(v) = var.strip_prefix("FLATPAK_ID=") {
                    snap.flatpak_ids.insert(v.to_string());
                } else if let Some(v) = var.strip_prefix("SNAP_NAME=") {
                    snap.snaps.insert(v.to_string());
                }
            }
        }
    }
    snap
}

/// Comprobación rápida (por nombres, sin leer listas de archivos de paquetes).
pub fn is_running(app: &InstalledApp, snap: &Snapshot) -> bool {
    match app.source {
        Source::Flatpak => {
            if let Some(id) = &app.package {
                return snap.flatpak_ids.contains(id);
            }
            false
        }
        Source::Snap => {
            if let Some(name) = &app.package {
                if snap.snaps.contains(name) {
                    return true;
                }
                let prefix = format!("/snap/{}/", name);
                return snap.exe_paths.iter().any(|p| p.starts_with(&prefix));
            }
            false
        }
        _ => {
            if let Some(bin) = &app.binary_path {
                if snap.appimages.contains(&bin.to_string_lossy().into_owned()) {
                    return true;
                }
            }
            let mut candidates: Vec<String> = Vec::new();
            if let Some(b) = &app.exec_bin {
                candidates.push(b.to_lowercase());
            }
            if app.source != Source::AppImage {
                if let Some(p) = &app.package {
                    candidates.push(p.to_lowercase());
                }
            }
            if let Some(w) = &app.wm_class {
                candidates.push(w.to_lowercase());
            }
            candidates.iter().any(|c| !c.is_empty() && snap.names.contains(c))
        }
    }
}
