//! Desinstalación del programa y borrado de restos.
//! Nunca borra nada sin pasar por `safety::validate_removal`, y por defecto manda
//! los archivos a la papelera (si falla, NO borra de forma permanente por su cuenta).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::i18n::{fmt, tr};
use crate::model::{InstalledApp, Source};
use crate::safety::validate_removal;
use crate::util::{has_command, home};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Trash,
    Permanent,
}

pub struct Outcome {
    pub removed: usize,
    pub errors: Vec<String>,
}

fn run(cmd: &str, args: &[&str]) -> Result<(), String> {
    match Command::new(cmd).args(args).status() {
        Ok(s) if s.success() => Ok(()),
        Ok(s) => Err(fmt(tr("`{}` terminó con error ({})", "`{}` failed ({})"), &[cmd, &s.to_string()])),
        Err(e) => Err(fmt(tr("no se pudo ejecutar `{}`: {}", "could not run `{}`: {}"), &[cmd, &e.to_string()])),
    }
}

fn trash(path: &Path) -> Result<(), String> {
    let status = Command::new("gio").arg("trash").arg(path).status();
    match status {
        Ok(s) if s.success() => Ok(()),
        _ => Err(tr("no se pudo mover a la papelera (¿está `gio` instalado?)", "could not move to the trash (is `gio` installed?)").into()),
    }
}

pub fn permanent(path: &Path) -> Result<(), String> {
    let meta = fs::symlink_metadata(path).map_err(|e| e.to_string())?;
    if meta.is_dir() {
        fs::remove_dir_all(path).map_err(|e| e.to_string())
    } else {
        fs::remove_file(path).map_err(|e| e.to_string())
    }
}

pub fn remove_paths(items: &[(PathBuf, bool)], mode: Mode) -> Outcome {
    let mut out = Outcome { removed: 0, errors: Vec::new() };
    for (path, needs_root) in items {
        if let Err(e) = validate_removal(path) {
            out.errors.push(format!("{}: {}", path.display(), e));
            continue;
        }
        let res = if *needs_root {
            run("pkexec", &["rm", "-rf", "--", &path.to_string_lossy()])
        } else if mode == Mode::Trash {
            trash(path)
        } else {
            permanent(path)
        };
        match res {
            Ok(()) => out.removed += 1,
            Err(e) => out.errors.push(format!("{}: {}", path.display(), e)),
        }
    }
    out
}

/// Texto que explica cómo se va a quitar el programa.
pub fn program_hint(app: &InstalledApp) -> String {
    match app.source {
        Source::Dpkg => tr("Se sweeprrá con apt (pedirá contraseña de administrador)", "Will be purged with apt (asks for the administrator password)").into(),
        Source::Pacman => tr("Se quitará con pacman -Rns (pedirá contraseña de administrador)", "Will be removed with pacman -Rns (asks for the administrator password)").into(),
        Source::Rpm => tr("Se quitará con el gestor de paquetes (pedirá contraseña de administrador)", "Will be removed with the package manager (asks for the administrator password)").into(),
        Source::Flatpak => tr("Se desinstalará con flatpak", "Will be uninstalled with flatpak").into(),
        Source::Snap => tr("Se quitará con snap (pedirá contraseña de administrador)", "Will be removed with snap (asks for the administrator password)").into(),
        Source::AppImage => tr("Se borrará el archivo .AppImage y su acceso directo", "The .AppImage file and its shortcut will be deleted").into(),
        Source::Manual => tr("Solo se puede quitar su acceso directo, si es tuyo", "Only its shortcut can be removed, if it is yours").into(),
    }
}

fn remove_home_file(path: &Path) {
    // Solo archivos concretos dentro del home.
    if path.starts_with(home()) && path.is_file() {
        let _ = trash(path).or_else(|_| permanent(path));
    }
}

pub fn uninstall_program(app: &InstalledApp) -> Result<(), String> {
    let pkg = app.package.clone().unwrap_or_default();
    match app.source {
        Source::Dpkg => run("pkexec", &["apt-get", "purge", "-y", &pkg]),
        Source::Pacman => run("pkexec", &["pacman", "-Rns", "--noconfirm", &pkg]),
        Source::Rpm => {
            if has_command("dnf") {
                run("pkexec", &["dnf", "remove", "-y", &pkg])
            } else if has_command("zypper") {
                run("pkexec", &["zypper", "--non-interactive", "remove", &pkg])
            } else {
                run("pkexec", &["rpm", "-e", &pkg])
            }
        }
        Source::Flatpak => run("flatpak", &["uninstall", "-y", &pkg]),
        Source::Snap => run("pkexec", &["snap", "remove", &pkg]),
        Source::AppImage => {
            if let Some(bin) = &app.binary_path {
                if bin.starts_with(home()) {
                    trash(bin).or_else(|_| permanent(bin))?;
                } else {
                    run("pkexec", &["rm", "--", &bin.to_string_lossy()])?;
                }
            }
            if let Some(d) = &app.desktop_file {
                remove_home_file(d);
            }
            Ok(())
        }
        Source::Manual => match &app.desktop_file {
            Some(d) if d.starts_with(home()) => {
                remove_home_file(d);
                Ok(())
            }
            _ => Err(tr("este programa no se puede desinstalar automáticamente", "this program cannot be uninstalled automatically").into()),
        },
    }
}
