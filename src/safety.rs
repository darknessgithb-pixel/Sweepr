//! Reglas de seguridad: rutas que Sweepr nunca toca, pase lo que pase.

use std::path::{Component, Path, PathBuf};

use crate::i18n::tr;
use crate::util::{config_dir, data_dir, home};

pub fn is_protected(path: &Path) -> bool {
    let h = home();
    let exact: Vec<PathBuf> = vec![
        PathBuf::from("/"),
        PathBuf::from("/etc"),
        PathBuf::from("/usr"),
        PathBuf::from("/var"),
        PathBuf::from("/opt"),
        PathBuf::from("/home"),
        h.clone(),
        config_dir(),
        data_dir(),
        crate::util::cache_dir(),
        crate::util::state_dir(),
        h.join(".local"),
        h.join(".var"),
        h.join(".var/app"),
        h.join("snap"),
        h.join(".bashrc"),
        h.join(".bash_profile"),
        h.join(".bash_logout"),
        h.join(".profile"),
        h.join(".zshrc"),
        h.join(".zshenv"),
        h.join(".zprofile"),
        h.join(".inputrc"),
    ];
    if exact.iter().any(|p| p == path) {
        return true;
    }
    let c = config_dir();
    let d = data_dir();
    let prefixes: Vec<PathBuf> = vec![
        h.join(".ssh"),
        h.join(".gnupg"),
        h.join(".password-store"),
        d.join("keyrings"),
        d.join("applications"),
        d.join("icons"),
        d.join("fonts"),
        d.join("Trash"),
        c.join("systemd"),
        c.join("dconf"),
        c.join("pulse"),
        c.join("pipewire"),
        c.join("environment.d"),
        c.join("gtk-3.0"),
        c.join("gtk-4.0"),
        c.join("autostart"),
    ];
    prefixes.iter().any(|p| path.starts_with(p))
}

/// Comprueba que una ruta se puede borrar: absoluta, sin `..`, no protegida y
/// dentro del home (o directamente dentro de /etc).
pub fn validate_removal(path: &Path) -> Result<(), String> {
    if !path.is_absolute() {
        return Err(tr("la ruta no es absoluta", "the path is not absolute").into());
    }
    if path.components().any(|c| matches!(c, Component::ParentDir)) {
        return Err(tr("la ruta contiene '..'", "the path contains '..'").into());
    }
    if is_protected(path) {
        return Err(tr("ruta protegida", "protected path").into());
    }
    let h = home();
    if path.starts_with(&h) && path != h {
        return Ok(());
    }
    if path.parent() == Some(Path::new("/etc")) {
        return Ok(());
    }
    Err(tr("fuera de las zonas permitidas", "outside the allowed areas").into())
}

/// Igual que `validate_removal`, pero permite vaciar la papelera del usuario
/// (el contenido de Trash, nunca las carpetas Trash/files ni Trash/info en sí).
pub fn validate_clean(path: &Path) -> Result<(), String> {
    let trash = data_dir().join("Trash");
    let no_parent = !path.components().any(|c| matches!(c, Component::ParentDir));
    if no_parent
        && path.starts_with(&trash)
        && path != trash
        && path != trash.join("files")
        && path != trash.join("info")
    {
        return Ok(());
    }
    validate_removal(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_dangerous_paths() {
        assert!(validate_removal(Path::new("/")).is_err());
        assert!(validate_removal(Path::new("/usr/bin")).is_err());
        assert!(validate_removal(&home()).is_err());
        assert!(validate_removal(&home().join(".ssh")).is_err());
        assert!(validate_removal(&home().join(".ssh/id_ed25519")).is_err());
        assert!(validate_removal(&home().join(".config/../.ssh")).is_err());
        assert!(validate_removal(Path::new("relativa/ruta")).is_err());
    }

    #[test]
    fn allows_app_dirs() {
        assert!(validate_removal(&home().join(".config/algun-programa")).is_ok());
        assert!(validate_removal(Path::new("/etc/algun-programa")).is_ok());
    }
}
