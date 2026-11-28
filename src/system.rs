//! Evaluación de seguridad de un programa antes de desinstalarlo:
//! ¿es del sistema?, ¿qué más se quitaría con él?, ¿está en marcha alguno de sus archivos?

use std::collections::HashSet;
use std::fs;
use std::process::Command;

use crate::i18n::{fmt, tr};
use crate::model::{InstalledApp, Source};
use crate::running::{self, Snapshot};

#[derive(Default)]
pub struct Assessment {
    /// Si está protegido: motivo (no se permite desinstalar desde Sweepr).
    pub blocked: Option<String>,
    /// Otros paquetes que el gestor quitaría junto con este.
    pub also_removed: Vec<String>,
}

const CRITICAL: &[&str] = &[
    "linux", "linux-lts", "linux-zen", "linux-hardened", "linux-firmware", "linux-api-headers",
    "systemd", "systemd-libs", "systemd-sysvcompat", "glibc", "bash", "coreutils", "filesystem",
    "base", "pacman", "apt", "dpkg", "dnf", "rpm", "sudo", "polkit", "grub", "systemd-boot",
    "networkmanager", "dbus", "util-linux", "shadow", "pam", "mesa", "gtk4", "libadwaita",
    "glib2", "glib", "kernel", "kernel-core", "ubuntu-minimal", "ubuntu-standard",
];

pub fn is_critical_name(name: &str) -> bool {
    let n = name.to_lowercase();
    CRITICAL.contains(&n.as_str())
        || n.starts_with("linux-cachyos")
        || n.starts_with("linux-image")
        || n.starts_with("linux-modules")
}

fn is_sweepr(app: &InstalledApp) -> bool {
    app.exec_bin.as_deref() == Some("sweepr")
        || app.package.as_deref() == Some("sweepr")
        || app.name.eq_ignore_ascii_case("sweepr")
}

/// Comprobación instantánea (sin ejecutar nada): sirve para marcar la lista.
pub fn quick_blocked(app: &InstalledApp) -> Option<String> {
    if is_sweepr(app) {
        return Some(tr("Es Sweepr: no puede desinstalarse a sí misma.", "This is Sweepr: it cannot uninstall itself.").into());
    }
    if let Some(p) = &app.package {
        if app.source != Source::Flatpak && app.source != Source::Snap && is_critical_name(p) {
            return Some(fmt(tr("«{}» es un componente esencial del sistema.", "“{}” is an essential system component."), &[p]));
        }
    }
    None
}

fn dpkg_essential(pkg: &str) -> bool {
    let text = match fs::read_to_string("/var/lib/dpkg/status") {
        Ok(t) => t,
        Err(_) => return false,
    };
    for stanza in text.split("\n\n") {
        let mut is_pkg = false;
        let mut essential = false;
        for line in stanza.lines() {
            if let Some(v) = line.strip_prefix("Package: ") {
                is_pkg = v.trim() == pkg;
            }
            if line == "Essential: yes" || line == "Priority: required" {
                essential = true;
            }
        }
        if is_pkg {
            return essential;
        }
    }
    false
}

fn apt_preview(pkg: &str) -> Vec<String> {
    let out = Command::new("apt-get")
        .env("LC_ALL", "C")
        .args(["-s", "purge", pkg])
        .output();
    let mut names: Vec<String> = Vec::new();
    if let Ok(o) = out {
        let text = String::from_utf8_lossy(&o.stdout).into_owned();
        for line in text.lines() {
            let rest = line.strip_prefix("Remv ").or_else(|| line.strip_prefix("Purg "));
            if let Some(rest) = rest {
                if let Some(name) = rest.split_whitespace().next() {
                    if name != pkg && !names.iter().any(|n| n == name) {
                        names.push(name.to_string());
                    }
                }
            }
        }
    }
    names
}

fn pacman_preview(pkg: &str) -> Result<Vec<String>, String> {
    let out = Command::new("pacman")
        .env("LC_ALL", "C")
        .args(["-Rns", "-p", "--print-format", "%n", pkg])
        .output()
        .map_err(|e| e.to_string())?;
    if out.status.success() {
        let text = String::from_utf8_lossy(&out.stdout).into_owned();
        return Ok(text
            .lines()
            .map(|l| l.trim().to_string())
            .filter(|l| !l.is_empty() && l != pkg)
            .collect());
    }
    let err = String::from_utf8_lossy(&out.stderr).into_owned();
    let deps: Vec<String> = err
        .lines()
        .filter(|l| l.contains("breaks dependency"))
        .map(|l| l.trim_start_matches(':').trim().to_string())
        .take(5)
        .collect();
    if deps.is_empty() {
        Ok(vec![])
    } else {
        Err(deps.join("\n"))
    }
}

pub fn assess(app: &InstalledApp) -> Assessment {
    let mut a = Assessment { blocked: quick_blocked(app), also_removed: vec![] };
    if a.blocked.is_some() {
        return a;
    }
    let pkg = app.package.clone().unwrap_or_default();
    match app.source {
        Source::Dpkg => {
            if dpkg_essential(&pkg) {
                a.blocked = Some(tr("Paquete esencial del sistema (Debian lo marca como requerido).", "Essential system package (Debian marks it as required).").into());
            } else {
                a.also_removed = apt_preview(&pkg);
            }
        }
        Source::Pacman => match pacman_preview(&pkg) {
            Ok(v) => a.also_removed = v,
            Err(e) => a.blocked = Some(fmt(tr("Otros paquetes dependen de él:\n{}", "Other packages depend on it:\n{}"), &[&e])),
        },
        Source::Manual => {
            if let Some(d) = &app.desktop_file {
                if d.starts_with("/usr") || d.starts_with("/opt") {
                    a.blocked = Some(
                        tr(
                            "Programa del sistema sin paquete asociado: no se puede desinstalar de forma segura.",
                            "System program with no associated package: it cannot be uninstalled safely.",
                        )
                        .into(),
                    );
                }
            }
        }
        _ => {}
    }
    a
}

fn canon(p: &str) -> String {
    let s = p.strip_prefix("/usr").unwrap_or(p);
    match s.strip_prefix("/sbin/") {
        Some(r) => format!("/bin/{}", r),
        None => s.to_string(),
    }
}

/// Archivos que instaló el paquete (dpkg / pacman / rpm).
pub fn package_files(app: &InstalledApp) -> HashSet<String> {
    let mut files = HashSet::new();
    let pkg = match &app.package {
        Some(p) => p.clone(),
        None => return files,
    };
    match app.source {
        Source::Dpkg => {
            if let Ok(rd) = fs::read_dir("/var/lib/dpkg/info") {
                for e in rd.flatten() {
                    let p = e.path();
                    if p.extension().map_or(true, |x| x != "list") {
                        continue;
                    }
                    let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("");
                    if stem.split(':').next() == Some(pkg.as_str()) {
                        if let Ok(text) = fs::read_to_string(&p) {
                            files.extend(text.lines().map(|l| l.to_string()));
                        }
                    }
                }
            }
        }
        Source::Pacman => {
            if let Ok(rd) = fs::read_dir("/var/lib/pacman/local") {
                for e in rd.flatten() {
                    let dirname = e.file_name().to_string_lossy().into_owned();
                    let mut it = dirname.rsplitn(3, '-');
                    it.next();
                    it.next();
                    if it.next() == Some(pkg.as_str()) {
                        if let Ok(text) = fs::read_to_string(e.path().join("files")) {
                            for l in text.lines() {
                                if !l.ends_with('/') && !l.starts_with('%') && !l.is_empty() {
                                    files.insert(format!("/{}", l));
                                }
                            }
                        }
                    }
                }
            }
        }
        Source::Rpm => {
            if let Ok(o) = Command::new("rpm").args(["-ql", &pkg]).output() {
                let text = String::from_utf8_lossy(&o.stdout).into_owned();
                files.extend(text.lines().map(|l| l.to_string()));
            }
        }
        _ => {}
    }
    files
}

/// Comprobación completa: además de los nombres, mira si algún proceso en marcha
/// ejecuta un archivo que pertenece al paquete (demonios incluidos).
pub fn is_running_deep(app: &InstalledApp, snap: &Snapshot) -> bool {
    if running::is_running(app, snap) {
        return true;
    }
    if !matches!(app.source, Source::Dpkg | Source::Pacman | Source::Rpm) {
        return false;
    }
    let exe: HashSet<String> = snap.exe_paths.iter().map(|p| canon(p)).collect();
    package_files(app).iter().any(|f| exe.contains(&canon(f)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_critical_names() {
        assert!(is_critical_name("glibc"));
        assert!(is_critical_name("linux-cachyos-bore"));
        assert!(!is_critical_name("firefox"));
    }

    #[test]
    fn canonicalizes_usr_merge() {
        assert_eq!(canon("/usr/bin/foo"), "/bin/foo");
        assert_eq!(canon("/bin/foo"), "/bin/foo");
        assert_eq!(canon("/usr/sbin/foo"), "/bin/foo");
    }
}
