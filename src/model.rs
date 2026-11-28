use std::path::PathBuf;

use crate::i18n::tr;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Source {
    Dpkg,
    Pacman,
    Rpm,
    Flatpak,
    Snap,
    AppImage,
    Manual,
}

impl Source {
    pub fn label(&self) -> &'static str {
        match self {
            Source::Dpkg => "APT / dpkg",
            Source::Pacman => "Pacman",
            Source::Rpm => "RPM",
            Source::Flatpak => "Flatpak",
            Source::Snap => "Snap",
            Source::AppImage => "AppImage",
            Source::Manual => tr("Instalación manual", "Manual install"),
        }
    }
}

#[derive(Clone, Debug)]
pub struct InstalledApp {
    pub id: String,
    pub name: String,
    pub source: Source,
    /// Nombre del paquete (apt/pacman/rpm), id (flatpak) o nombre del snap.
    pub package: Option<String>,
    /// Binario principal que lanza el .desktop.
    pub exec_bin: Option<String>,
    pub icon: Option<String>,
    pub wm_class: Option<String>,
    pub desktop_file: Option<PathBuf>,
    /// Ruta del archivo .AppImage, si lo es.
    pub binary_path: Option<PathBuf>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Category {
    Config,
    Cache,
    Data,
    State,
    System,
}

impl Category {
    pub fn label(&self) -> &'static str {
        match self {
            Category::Config => tr("Configuración", "Settings"),
            Category::Cache => tr("Caché", "Cache"),
            Category::Data => tr("Datos", "Data"),
            Category::State => tr("Estado", "State"),
            Category::System => tr("Sistema", "System"),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Risk {
    Safe,
    Caution,
    Danger,
}

#[derive(Clone, Debug)]
pub struct Leftover {
    pub path: PathBuf,
    pub category: Category,
    pub risk: Risk,
    pub size: u64,
    pub needs_root: bool,
}

impl Leftover {
    pub fn display_name(&self) -> String {
        self.path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| self.path.display().to_string())
    }
}
