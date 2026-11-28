//! Actualizaciones de Sweepr: comprueba la última versión publicada en GitHub y,
//! si hay una nueva, descarga el binario de la release y reemplaza el instalado.
//! Solo actualiza Sweepr, nunca otros programas.
//!
//! Usa `curl` (o `wget`) y `tar`, que vienen en prácticamente todas las distros.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::i18n::{fmt, tr};
use crate::util::has_command;

pub const APP_NAME: &str = "Sweepr";
pub const AUTHOR: &str = "darknessgithb-pixel";
pub const AUTHOR_URL: &str = "https://github.com/darknessgithb-pixel";
pub const REPO_URL: &str = "https://github.com/darknessgithb-pixel/Sweepr";
const API_LATEST: &str = "https://api.github.com/repos/darknessgithb-pixel/Sweepr/releases/latest";
const DOWNLOAD_PREFIX: &str = "https://github.com/darknessgithb-pixel/Sweepr/releases/download/";

#[derive(Clone, Debug, Default)]
pub struct Release {
    pub version: String,
    pub notes: String,
    pub page_url: String,
    pub asset_url: Option<String>,
    pub sha_url: Option<String>,
}

pub fn current_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

/// Se puede desactivar la comprobación automática con SWEEPR_NO_UPDATE_CHECK=1.
pub fn auto_check_enabled() -> bool {
    std::env::var_os("SWEEPR_NO_UPDATE_CHECK").is_none()
}

pub fn parse_version(v: &str) -> Vec<u64> {
    v.trim()
        .trim_start_matches(|c: char| c == 'v' || c == 'V')
        .split(|c: char| c == '.' || c == '-' || c == '+')
        .map_while(|p| p.parse::<u64>().ok())
        .collect()
}

pub fn is_newer(latest: &str, current: &str) -> bool {
    let a = parse_version(latest);
    let b = parse_version(current);
    if a.is_empty() {
        return false;
    }
    for i in 0..a.len().max(b.len()) {
        let x = a.get(i).copied().unwrap_or(0);
        let y = b.get(i).copied().unwrap_or(0);
        if x != y {
            return x > y;
        }
    }
    false
}

fn http_get(url: &str) -> Result<String, String> {
    let out = if has_command("curl") {
        Command::new("curl")
            .args([
                "-fsSL",
                "--max-time",
                "20",
                "-H",
                "Accept: application/vnd.github+json",
                "-H",
                "User-Agent: sweepr-updater",
                url,
            ])
            .output()
    } else if has_command("wget") {
        Command::new("wget")
            .args([
                "-qO-",
                "--timeout=20",
                "--header=Accept: application/vnd.github+json",
                "--user-agent=sweepr-updater",
                url,
            ])
            .output()
    } else {
        return Err(tr("hace falta curl o wget", "curl or wget is required").into());
    };
    let out = out.map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(fmt(
            tr("no se pudo conectar con GitHub ({})", "could not reach GitHub ({})"),
            &[&out.status.to_string()],
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

fn http_download(url: &str, dest: &Path) -> Result<(), String> {
    let dest_s = dest.to_string_lossy().into_owned();
    let status = if has_command("curl") {
        Command::new("curl")
            .args(["-fsSL", "--max-time", "300", "-H", "User-Agent: sweepr-updater", "-o", &dest_s, url])
            .status()
    } else if has_command("wget") {
        Command::new("wget")
            .args(["-q", "--timeout=300", "--user-agent=sweepr-updater", "-O", &dest_s, url])
            .status()
    } else {
        return Err(tr("hace falta curl o wget", "curl or wget is required").into());
    };
    match status {
        Ok(s) if s.success() => Ok(()),
        Ok(s) => Err(fmt(tr("la descarga falló ({})", "the download failed ({})"), &[&s.to_string()])),
        Err(e) => Err(e.to_string()),
    }
}

/// Consulta la última release publicada (sin comparar con la versión instalada).
pub fn latest() -> Result<Release, String> {
    let text = http_get(API_LATEST)?;
    let v: serde_json::Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let tag = v["tag_name"].as_str().ok_or_else(|| {
        tr("respuesta inesperada de GitHub", "unexpected response from GitHub").to_string()
    })?;
    let notes = v["body"].as_str().unwrap_or("").to_string();
    let page_url = v["html_url"].as_str().unwrap_or(REPO_URL).to_string();

    let want = format!("sweepr-{}-linux.tar.gz", std::env::consts::ARCH);
    let want_sha = format!("{}.sha256", want);
    let mut asset_url = None;
    let mut sha_url = None;
    if let Some(assets) = v["assets"].as_array() {
        for a in assets {
            let name = a["name"].as_str().unwrap_or("");
            let url = a["browser_download_url"].as_str().unwrap_or("");
            // Solo aceptamos descargas que salgan del repositorio oficial.
            if !url.to_lowercase().starts_with(&DOWNLOAD_PREFIX.to_lowercase()) {
                continue;
            }
            if name == want.as_str() {
                asset_url = Some(url.to_string());
            } else if name == want_sha.as_str() {
                sha_url = Some(url.to_string());
            }
        }
    }
    Ok(Release {
        version: tag.trim_start_matches('v').to_string(),
        notes,
        page_url,
        asset_url,
        sha_url,
    })
}

/// Devuelve la ruta del ejecutable si Sweepr puede reemplazarse a sí mismo.
pub fn can_self_update() -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let exe = PathBuf::from(exe.to_string_lossy().trim_end_matches(" (deleted)"));
    if exe.components().any(|c| c.as_os_str() == "target") {
        return Err(tr(
            "Estás ejecutando una versión de desarrollo (carpeta target). Actualiza con git pull y cargo build.",
            "You are running a development build (target folder). Update with git pull and cargo build.",
        )
        .into());
    }
    let dir = exe
        .parent()
        .ok_or_else(|| tr("ruta de instalación no válida", "invalid install path").to_string())?;
    let probe = dir.join(".sweepr-write-test");
    match fs::OpenOptions::new().write(true).create(true).truncate(true).open(&probe) {
        Ok(_) => {
            let _ = fs::remove_file(&probe);
            Ok(exe)
        }
        Err(_) => Err(tr(
            "Sweepr está instalado en una carpeta protegida (por ejemplo, desde un paquete). Actualízalo con el mismo método con el que lo instalaste.",
            "Sweepr is installed in a protected folder (for example from a package). Update it the same way you installed it.",
        )
        .into()),
    }
}

fn sha256_of(path: &Path) -> Result<String, String> {
    let out = Command::new("sha256sum")
        .arg(path)
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(tr("no se pudo calcular la suma de verificación", "could not compute the checksum").into());
    }
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    Ok(text.split_whitespace().next().unwrap_or("").to_lowercase())
}

fn do_install(rel: &Release, url: &str, tmp: &Path, exe: &Path) -> Result<(), String> {
    let archive = tmp.join("sweepr.tar.gz");
    http_download(url, &archive)?;

    if let Some(sha_url) = &rel.sha_url {
        let sha_file = tmp.join("sweepr.sha256");
        http_download(sha_url, &sha_file)?;
        let expected = fs::read_to_string(&sha_file).map_err(|e| e.to_string())?;
        let expected = expected.split_whitespace().next().unwrap_or("").to_lowercase();
        if expected.is_empty() || expected != sha256_of(&archive)? {
            return Err(tr(
                "la suma de verificación no coincide: se cancela la actualización",
                "the checksum does not match: the update was cancelled",
            )
            .into());
        }
    }

    let status = Command::new("tar")
        .arg("-xzf")
        .arg(&archive)
        .arg("-C")
        .arg(tmp)
        .status()
        .map_err(|e| e.to_string())?;
    if !status.success() {
        return Err(tr("no se pudo descomprimir la descarga", "could not unpack the download").into());
    }
    let new_bin = tmp.join("sweepr");
    if !new_bin.is_file() {
        return Err(tr("la descarga no contiene el programa", "the download does not contain the program").into());
    }
    fs::set_permissions(&new_bin, fs::Permissions::from_mode(0o755)).map_err(|e| e.to_string())?;

    // Comprobación previa: el binario nuevo debe arrancar (librerías compatibles).
    let check = Command::new(&new_bin).arg("--version").output();
    let ok = match check {
        Ok(o) => o.status.success() && String::from_utf8_lossy(&o.stdout).starts_with("sweepr "),
        Err(_) => false,
    };
    if !ok {
        return Err(tr(
            "la versión descargada no funciona en este sistema (¿faltan librerías?). Se mantiene la actual.",
            "the downloaded version does not run on this system (missing libraries?). The current one is kept.",
        )
        .into());
    }

    // Copia de seguridad (mejor esfuerzo) y reemplazo atómico en la misma carpeta.
    let _ = fs::copy(exe, exe.with_extension("old"));
    let staged = exe.with_extension("new");
    fs::copy(&new_bin, &staged).map_err(|e| e.to_string())?;
    fs::set_permissions(&staged, fs::Permissions::from_mode(0o755)).map_err(|e| e.to_string())?;
    fs::rename(&staged, exe).map_err(|e| {
        let _ = fs::remove_file(&staged);
        e.to_string()
    })?;
    Ok(())
}

/// Descarga e instala la release indicada. Devuelve la ruta del ejecutable actualizado.
pub fn install(rel: &Release) -> Result<PathBuf, String> {
    let exe = can_self_update()?;
    let url = rel.asset_url.clone().ok_or_else(|| {
        fmt(
            tr(
                "esta versión no incluye un binario para {}",
                "this release has no binary for {}",
            ),
            &[std::env::consts::ARCH],
        )
    })?;
    let tmp = std::env::temp_dir().join(format!("sweepr-update-{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).map_err(|e| e.to_string())?;
    let result = do_install(rel, &url, &tmp, &exe);
    let _ = fs::remove_dir_all(&tmp);
    result.map(|_| exe)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_versions() {
        assert_eq!(parse_version("v0.4.1"), vec![0, 4, 1]);
        assert_eq!(parse_version("1.2.3-beta"), vec![1, 2, 3]);
        assert!(parse_version("latest").is_empty());
    }

    #[test]
    fn compares_versions() {
        assert!(is_newer("0.5.0", "0.4.9"));
        assert!(is_newer("v1.0", "0.9.9"));
        assert!(!is_newer("0.4.0", "0.4.0"));
        assert!(!is_newer("0.3.9", "0.4.0"));
        assert!(!is_newer("", "0.4.0"));
        assert!(is_newer("0.4.0.1", "0.4.0"));
    }
}
