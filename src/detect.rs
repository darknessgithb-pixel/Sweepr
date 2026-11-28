//! Detección de programas instalados (paquetes, Flatpak, Snap, AppImage, manuales).
//! Parte de los archivos .desktop (lo que ves en el menú de aplicaciones) y averigua
//! de dónde viene cada uno.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::model::{InstalledApp, Source};
use crate::util::{clean_appimage_name, data_dir, has_command, home};

struct DesktopEntry {
    name: String,
    exec: Vec<String>,
    icon: Option<String>,
    wm_class: Option<String>,
}

struct Owners {
    source: Source,
    map: HashMap<String, String>,
}

fn app_dirs() -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = [
        "/usr/share/applications",
        "/usr/local/share/applications",
        "/var/lib/flatpak/exports/share/applications",
        "/var/lib/snapd/desktop/applications",
    ]
    .iter()
    .map(PathBuf::from)
    .collect();
    v.push(home().join(".local/share/flatpak/exports/share/applications"));
    v.push(data_dir().join("applications"));
    v.dedup();
    v
}

fn split_exec(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    let mut escaped = false;
    for c in s.chars() {
        if escaped {
            cur.push(c);
            escaped = false;
            continue;
        }
        match c {
            '\\' => escaped = true,
            '"' => in_quotes = !in_quotes,
            ' ' if !in_quotes => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            }
            _ => cur.push(c),
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out.into_iter().filter(|t| !t.starts_with('%')).collect()
}

fn parse_desktop(path: &Path) -> Option<DesktopEntry> {
    let text = fs::read_to_string(path).ok()?;
    let mut in_entry = false;
    let (mut name, mut exec, mut icon, mut wm) = (None, None, None, None);
    let (mut kind, mut no_display, mut hidden) = (String::new(), false, false);
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_entry = line == "[Desktop Entry]";
            continue;
        }
        if !in_entry || line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (k, v) = match line.split_once('=') {
            Some(kv) => kv,
            None => continue,
        };
        match k {
            "Name" => name = Some(v.to_string()),
            "Exec" => exec = Some(v.to_string()),
            "Icon" => icon = Some(v.to_string()),
            "StartupWMClass" => wm = Some(v.to_string()),
            "Type" => kind = v.to_string(),
            "NoDisplay" => no_display = v.eq_ignore_ascii_case("true"),
            "Hidden" => hidden = v.eq_ignore_ascii_case("true"),
            _ => {}
        }
    }
    if kind != "Application" || no_display || hidden {
        return None;
    }
    Some(DesktopEntry {
        name: name?,
        exec: split_exec(&exec?),
        icon,
        wm_class: wm,
    })
}

fn exec_binary(exec: &[String]) -> Option<String> {
    const SKIP: [&str; 8] = ["env", "sh", "bash", "flatpak", "snap", "gtk-launch", "pkexec", "sudo"];
    for t in exec {
        if t.contains('=') && !t.starts_with('/') {
            continue; // VAR=valor
        }
        let base = Path::new(t).file_name()?.to_string_lossy().into_owned();
        if SKIP.contains(&base.as_str()) {
            continue;
        }
        return Some(base);
    }
    None
}

fn classify(
    path: &Path,
    exec: &[String],
    owners: &Owners,
) -> (Source, Option<String>, Option<PathBuf>) {
    let p = path.to_string_lossy();
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    if p.contains("/flatpak/exports/") {
        return (Source::Flatpak, Some(stem), None);
    }
    if p.starts_with("/var/lib/snapd/") {
        let snap = stem.split('_').next().unwrap_or(&stem).to_string();
        return (Source::Snap, Some(snap), None);
    }
    if let Some(img) = exec.iter().find(|t| t.to_lowercase().ends_with(".appimage")) {
        return (Source::AppImage, None, Some(PathBuf::from(img)));
    }
    if let Some(pkg) = owners.map.get(&*p) {
        return (owners.source, Some(pkg.clone()), None);
    }
    (Source::Manual, None, None)
}

fn dpkg_owners(wanted: &HashSet<String>) -> HashMap<String, String> {
    let mut map = HashMap::new();
    if let Ok(rd) = fs::read_dir("/var/lib/dpkg/info") {
        for e in rd.flatten() {
            let p = e.path();
            if p.extension().map_or(true, |x| x != "list") {
                continue;
            }
            let pkg = p
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .split(':')
                .next()
                .unwrap_or("")
                .to_string();
            if let Ok(text) = fs::read_to_string(&p) {
                for line in text.lines() {
                    if line.ends_with(".desktop") && wanted.contains(line) {
                        map.insert(line.to_string(), pkg.clone());
                    }
                }
            }
        }
    }
    map
}

fn pacman_owners(wanted: &HashSet<String>) -> HashMap<String, String> {
    let mut map = HashMap::new();
    if let Ok(rd) = fs::read_dir("/var/lib/pacman/local") {
        for e in rd.flatten() {
            let dir = e.path();
            let dirname = e.file_name().to_string_lossy().into_owned();
            // nombre-version-release
            let mut it = dirname.rsplitn(3, '-');
            it.next();
            it.next();
            let pkg = match it.next() {
                Some(n) => n.to_string(),
                None => continue,
            };
            if let Ok(text) = fs::read_to_string(dir.join("files")) {
                for line in text.lines() {
                    if line.ends_with(".desktop") {
                        let full = format!("/{}", line);
                        if wanted.contains(&full) {
                            map.insert(full, pkg.clone());
                        }
                    }
                }
            }
        }
    }
    map
}

fn rpm_owners(wanted: &HashSet<String>) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let paths: Vec<&String> = wanted.iter().collect();
    if paths.is_empty() {
        return map;
    }
    let out = Command::new("rpm")
        .args(["-qf", "--qf", "%{NAME}\n"])
        .args(&paths)
        .output();
    if let Ok(o) = out {
        let text = String::from_utf8_lossy(&o.stdout).into_owned();
        let lines: Vec<&str> = text.lines().collect();
        // Si no hay una línea por ruta, no nos fiamos del emparejamiento.
        if lines.len() == paths.len() {
            for (path, line) in paths.iter().zip(lines) {
                if !line.starts_with("file ") && !line.is_empty() {
                    map.insert((*path).clone(), line.to_string());
                }
            }
        }
    }
    map
}

fn package_owners(wanted: &HashSet<String>) -> Owners {
    if Path::new("/var/lib/dpkg/info").is_dir() {
        return Owners { source: Source::Dpkg, map: dpkg_owners(wanted) };
    }
    if Path::new("/var/lib/pacman/local").is_dir() {
        return Owners { source: Source::Pacman, map: pacman_owners(wanted) };
    }
    if has_command("rpm") {
        return Owners { source: Source::Rpm, map: rpm_owners(wanted) };
    }
    Owners { source: Source::Manual, map: HashMap::new() }
}

fn scan_appimages(known: &HashSet<PathBuf>) -> Vec<InstalledApp> {
    let h = home();
    let dirs = [
        h.join("Applications"),
        h.join("AppImages"),
        h.join(".local/bin"),
        h.join("bin"),
        h.join("Downloads"),
        h.join("Desktop"),
        h.join(".local/share/AppImages"),
        PathBuf::from("/opt"),
    ];
    let mut out = Vec::new();
    for dir in dirs {
        let rd = match fs::read_dir(&dir) {
            Ok(r) => r,
            Err(_) => continue,
        };
        for e in rd.flatten() {
            let p = e.path();
            let is_img = p
                .extension()
                .map_or(false, |x| x.to_string_lossy().eq_ignore_ascii_case("appimage"));
            if !is_img || !p.is_file() || known.contains(&p) {
                continue;
            }
            let stem = p
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            out.push(InstalledApp {
                id: p.to_string_lossy().into_owned(),
                name: clean_appimage_name(&stem),
                source: Source::AppImage,
                package: None,
                exec_bin: None,
                icon: None,
                wm_class: None,
                desktop_file: None,
                binary_path: Some(p),
            });
        }
    }
    out
}

pub fn installed_apps() -> Vec<InstalledApp> {
    let mut entries: Vec<(PathBuf, DesktopEntry)> = Vec::new();
    for dir in app_dirs() {
        if let Ok(rd) = fs::read_dir(&dir) {
            for e in rd.flatten() {
                let p = e.path();
                if p.extension().map_or(false, |x| x == "desktop") {
                    if let Some(d) = parse_desktop(&p) {
                        entries.push((p, d));
                    }
                }
            }
        }
    }

    let wanted: HashSet<String> = entries
        .iter()
        .map(|(p, _)| p.to_string_lossy().into_owned())
        .filter(|p| p.starts_with("/usr/") || p.starts_with("/opt/"))
        .collect();
    let owners = package_owners(&wanted);

    let mut apps: Vec<InstalledApp> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut known_images: HashSet<PathBuf> = HashSet::new();

    for (path, d) in entries {
        let (source, package, binary_path) = classify(&path, &d.exec, &owners);
        let key = format!("{:?}|{}|{}", source, package.clone().unwrap_or_default(), d.name);
        if !seen.insert(key) {
            continue;
        }
        if let Some(b) = &binary_path {
            known_images.insert(b.clone());
        }
        apps.push(InstalledApp {
            id: path.to_string_lossy().into_owned(),
            name: d.name,
            source,
            package,
            exec_bin: exec_binary(&d.exec),
            icon: d.icon,
            wm_class: d.wm_class,
            desktop_file: Some(path),
            binary_path,
        });
    }

    apps.extend(scan_appimages(&known_images));
    apps.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    apps
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_exec_lines() {
        let v = split_exec("\"/home/u/My Apps/foo.AppImage\" --no-sandbox %U");
        assert_eq!(v, vec!["/home/u/My Apps/foo.AppImage", "--no-sandbox"]);
    }

    #[test]
    fn finds_exec_binary() {
        let v = split_exec("env FOO=1 /usr/bin/firefox %u");
        assert_eq!(exec_binary(&v).as_deref(), Some("firefox"));
    }
}
