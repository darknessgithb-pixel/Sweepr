//! Limpiador estilo BleachBit: un catálogo de "limpiadores" (cachés, historiales,
//! temporales, logs) que se analizan, se muestran con su tamaño y se ejecutan.
//! Solo aparecen los que tienen la app instalada y algo que limpiar.
//!
//! Las rutas admiten los marcadores {home}, {config}, {cache}, {data} y `*` como
//! comodín dentro de un componente (p. ej. "{cache}/mozilla/firefox/*/cache2").

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::i18n::{fmt, tr};
use crate::model::Risk;
use crate::remove::permanent;
use crate::running::Snapshot;
use crate::safety::validate_clean;
use crate::util::{cache_dir, config_dir, data_dir, dir_size, has_command, home};

#[derive(Clone)]
pub struct Target {
    pub pattern: String,
    /// true = borrar el CONTENIDO de la carpeta; false = borrar la ruta en sí.
    pub contents: bool,
}

#[derive(Clone)]
pub struct CmdAction {
    pub program: &'static str,
    pub args: Vec<&'static str>,
    pub root: bool,
}

#[derive(Clone)]
pub struct Cleaner {
    pub id: &'static str,
    pub group: &'static str,
    pub name: &'static str,
    pub desc: &'static str,
    pub risk: Risk,
    pub default_on: bool,
    pub targets: Vec<Target>,
    /// Rutas que solo se usan para calcular el tamaño (comandos de administrador).
    pub size_paths: Vec<String>,
    pub command: Option<CmdAction>,
    /// Comando que debe existir para que el limpiador aparezca.
    pub needs_cmd: Option<&'static str>,
    /// Procesos que deben estar cerrados (en minúsculas).
    pub busy: Vec<&'static str>,
    /// Binarios que indican que la app está instalada (vacío = siempre aplica).
    pub bins: Vec<&'static str>,
    /// Ids de Flatpak que indican que la app está instalada.
    pub flatpak_ids: Vec<&'static str>,
    /// Vaciar el portapapeles (lo hace la interfaz).
    pub clipboard: bool,
}

pub struct CleanResult {
    pub freed: u64,
    pub errors: Vec<String>,
    pub skipped: Option<String>,
}

pub struct Analysis {
    pub size: u64,
    /// true si la app está instalada y hay algo que limpiar.
    pub visible: bool,
}

impl Cleaner {
    fn new(
        id: &'static str,
        group: &'static str,
        name: &'static str,
        desc: &'static str,
        risk: Risk,
        default_on: bool,
    ) -> Self {
        Cleaner {
            id,
            group,
            name,
            desc,
            risk,
            default_on,
            targets: Vec::new(),
            size_paths: Vec::new(),
            command: None,
            needs_cmd: None,
            busy: Vec::new(),
            bins: Vec::new(),
            flatpak_ids: Vec::new(),
            clipboard: false,
        }
    }
    fn contents(mut self, p: &str) -> Self {
        self.targets.push(Target { pattern: p.into(), contents: true });
        self
    }
    fn file(mut self, p: &str) -> Self {
        self.targets.push(Target { pattern: p.into(), contents: false });
        self
    }
    fn busy(mut self, names: &[&'static str]) -> Self {
        self.busy = names.to_vec();
        self
    }
    fn installed(mut self, bins: &[&'static str], flatpak: &[&'static str]) -> Self {
        self.bins = bins.to_vec();
        self.flatpak_ids = flatpak.to_vec();
        self
    }
    fn sizing(mut self, p: &str) -> Self {
        self.size_paths.push(p.into());
        self
    }
    fn cmd(mut self, program: &'static str, args: &[&'static str], root: bool) -> Self {
        self.command = Some(CmdAction { program, args: args.to_vec(), root });
        self.needs_cmd = Some(program);
        self
    }
    fn clip(mut self) -> Self {
        self.clipboard = true;
        self
    }
}

pub fn catalog() -> Vec<Cleaner> {
    use Risk::*;
    let sys = tr("Sistema", "System");
    let privacy = tr("Privacidad", "Privacy");
    let browsers = tr("Navegadores", "Browsers");
    let apps = tr("Aplicaciones", "Applications");
    let dev = tr("Desarrollo", "Development");
    let admin = tr("Administrador", "Administrator");
    let cache_only = tr(
        "Solo la caché; no toca contraseñas ni sesiones.",
        "Cache only; passwords and sessions are not touched.",
    );

    vec![
        // ---------- Sistema ----------
        Cleaner::new("thumbnails", sys, tr("Miniaturas", "Thumbnails"),
            tr("Vistas previas de imágenes; se regeneran solas.", "Image previews; they are regenerated automatically."), Safe, true)
            .contents("{cache}/thumbnails")
            .contents("{home}/.thumbnails"),
        Cleaner::new("fontcache", sys, tr("Caché de fuentes", "Font cache"),
            tr("Se vuelve a crear la próxima vez que haga falta.", "Rebuilt automatically when needed."), Safe, true)
            .contents("{cache}/fontconfig"),
        Cleaner::new("recent", sys, tr("Archivos recientes", "Recent files"),
            tr("Lista de documentos abiertos recientemente.", "List of recently opened documents."), Safe, true)
            .file("{data}/recently-used.xbel"),
        Cleaner::new("sessionlogs", sys, tr("Registros de sesión", "Session logs"),
            tr("Logs antiguos de la sesión gráfica.", "Old logs from the graphical session."), Safe, true)
            .file("{home}/.xsession-errors")
            .file("{home}/.xsession-errors.old"),
        Cleaner::new("clipboard", sys, tr("Portapapeles", "Clipboard"),
            tr("Vacía lo que tengas copiado ahora mismo.", "Clears whatever you have copied right now."), Safe, true)
            .clip(),
        Cleaner::new("shaders", sys, tr("Caché de shaders de GPU", "GPU shader cache"),
            tr("Los juegos pueden tardar más en abrirse la primera vez.", "Games may take longer to load the first time."), Safe, false)
            .contents("{cache}/mesa_shader_cache")
            .contents("{cache}/radv_builtin_shaders"),
        Cleaner::new("trash", sys, tr("Papelera", "Trash"),
            tr("Vacía la papelera. No se puede deshacer.", "Empties the trash. This cannot be undone."), Caution, false)
            .contents("{data}/Trash/files")
            .contents("{data}/Trash/info")
            .file("{data}/Trash/directorysizes"),
        // ---------- Privacidad ----------
        Cleaner::new("shellhistory", privacy, tr("Historial de la terminal", "Terminal history"),
            tr("Comandos escritos en bash, zsh y fish. Cierra la terminal antes.", "Commands typed in bash, zsh and fish. Close the terminal first."), Caution, false)
            .file("{home}/.bash_history")
            .file("{home}/.zsh_history")
            .file("{data}/fish/fish_history"),
        Cleaner::new("cliphist", privacy, tr("Historial del portapapeles (cliphist)", "Clipboard history (cliphist)"),
            tr("Borra el historial guardado por cliphist.", "Deletes the history saved by cliphist."), Caution, false)
            .cmd("cliphist", &["wipe"], false)
            .sizing("{cache}/cliphist"),
        // ---------- Navegadores ----------
        Cleaner::new("firefox", browsers, tr("Firefox: caché", "Firefox: cache"), cache_only, Safe, true)
            .contents("{cache}/mozilla/firefox/*/cache2")
            .contents("{home}/.var/app/org.mozilla.firefox/cache/mozilla/firefox/*/cache2")
            .busy(&["firefox"])
            .installed(&["firefox", "firefox-esr", "firefox-developer-edition"], &["org.mozilla.firefox"]),
        Cleaner::new("chrome", browsers, tr("Google Chrome: caché", "Google Chrome: cache"), cache_only, Safe, true)
            .contents("{cache}/google-chrome/*/Cache")
            .contents("{cache}/google-chrome/*/Code Cache")
            .contents("{cache}/google-chrome/*/GPUCache")
            .busy(&["chrome", "google-chrome", "google-chrome-stable"])
            .installed(&["google-chrome-stable", "google-chrome"], &["com.google.Chrome"]),
        Cleaner::new("chromium", browsers, tr("Chromium: caché", "Chromium: cache"), cache_only, Safe, true)
            .contents("{cache}/chromium/*/Cache")
            .contents("{cache}/chromium/*/Code Cache")
            .contents("{cache}/chromium/*/GPUCache")
            .busy(&["chromium", "chromium-browser"])
            .installed(&["chromium", "chromium-browser"], &["org.chromium.Chromium"]),
        Cleaner::new("brave", browsers, tr("Brave: caché", "Brave: cache"), cache_only, Safe, true)
            .contents("{cache}/BraveSoftware/Brave-Browser/*/Cache")
            .contents("{cache}/BraveSoftware/Brave-Browser/*/Code Cache")
            .contents("{cache}/BraveSoftware/Brave-Browser/*/GPUCache")
            .busy(&["brave", "brave-browser"])
            .installed(&["brave", "brave-browser", "brave-bin"], &["com.brave.Browser"]),
        Cleaner::new("edge", browsers, tr("Microsoft Edge: caché", "Microsoft Edge: cache"), cache_only, Safe, true)
            .contents("{cache}/microsoft-edge/*/Cache")
            .contents("{cache}/microsoft-edge/*/Code Cache")
            .contents("{cache}/microsoft-edge/*/GPUCache")
            .busy(&["msedge", "microsoft-edge"])
            .installed(&["microsoft-edge-stable", "microsoft-edge"], &["com.microsoft.Edge"]),
        // ---------- Aplicaciones ----------
        Cleaner::new("vscode", apps, tr("VS Code / VSCodium: caché", "VS Code / VSCodium: cache"),
            tr("Cachés y logs; no toca tus ajustes ni extensiones.", "Caches and logs; your settings and extensions are not touched."), Safe, true)
            .contents("{config}/Code/Cache")
            .contents("{config}/Code/CachedData")
            .contents("{config}/Code/Code Cache")
            .contents("{config}/Code/GPUCache")
            .contents("{config}/Code/CachedExtensionVSIXs")
            .contents("{config}/Code/logs")
            .contents("{config}/VSCodium/Cache")
            .contents("{config}/VSCodium/CachedData")
            .contents("{config}/VSCodium/Code Cache")
            .contents("{config}/VSCodium/GPUCache")
            .contents("{config}/VSCodium/logs")
            .busy(&["code", "codium", "vscodium"])
            .installed(&["code", "codium", "vscodium", "code-oss"], &["com.visualstudio.code", "com.vscodium.codium"]),
        Cleaner::new("discord", apps, tr("Discord: caché", "Discord: cache"),
            tr("Imágenes y datos temporales descargados.", "Downloaded images and temporary data."), Safe, true)
            .contents("{config}/discord/Cache")
            .contents("{config}/discord/Code Cache")
            .contents("{config}/discord/GPUCache")
            .busy(&["discord"])
            .installed(&["discord", "Discord"], &["com.discordapp.Discord"]),
        Cleaner::new("spotify", apps, tr("Spotify: caché", "Spotify: cache"),
            tr("Canciones y portadas guardadas en caché.", "Cached songs and cover art."), Safe, true)
            .contents("{cache}/spotify")
            .busy(&["spotify"])
            .installed(&["spotify"], &["com.spotify.Client"]),
        Cleaner::new("steamshaders", apps, tr("Steam: caché de shaders", "Steam: shader cache"),
            tr("Se regenera al jugar; la primera carga puede tardar más.", "Regenerated while playing; the first load may take longer."), Caution, false)
            .contents("{data}/Steam/steamapps/shadercache")
            .busy(&["steam"])
            .installed(&["steam"], &["com.valvesoftware.Steam"]),
        // ---------- Desarrollo ----------
        Cleaner::new("pip", dev, tr("Caché de pip", "pip cache"),
            tr("Paquetes de Python descargados.", "Downloaded Python packages."), Safe, true)
            .contents("{cache}/pip")
            .installed(&["pip", "pip3", "python", "python3"], &[]),
        Cleaner::new("npm", dev, tr("Caché de npm", "npm cache"),
            tr("Paquetes de Node descargados.", "Downloaded Node packages."), Safe, true)
            .contents("{home}/.npm/_cacache")
            .installed(&["npm"], &[]),
        Cleaner::new("yarn", dev, tr("Caché de Yarn", "Yarn cache"),
            tr("Paquetes descargados por Yarn.", "Packages downloaded by Yarn."), Safe, true)
            .contents("{cache}/yarn")
            .installed(&["yarn"], &[]),
        Cleaner::new("gobuild", dev, tr("Caché de compilación de Go", "Go build cache"),
            tr("Se recompila al volver a construir.", "Rebuilt on the next build."), Safe, true)
            .contents("{cache}/go-build")
            .installed(&["go"], &[]),
        Cleaner::new("cargo", dev, tr("Caché de Cargo", "Cargo cache"),
            tr("Crates descargados; se vuelven a bajar al compilar.", "Downloaded crates; fetched again when building."), Caution, false)
            .contents("{home}/.cargo/registry/cache")
            .contents("{home}/.cargo/registry/src")
            .busy(&["cargo", "rustc"])
            .installed(&["cargo"], &[]),
        // ---------- Administrador (piden contraseña) ----------
        Cleaner::new("pacmancache", admin, tr("Caché de pacman", "pacman cache"),
            tr("Borra paquetes en caché de programas ya desinstalados.", "Removes cached packages of programs that are already uninstalled."), Caution, false)
            .cmd("pacman", &["-Sc", "--noconfirm"], true)
            .sizing("/var/cache/pacman/pkg"),
        Cleaner::new("aptcache", admin, tr("Caché de apt", "apt cache"),
            tr("Borra los .deb descargados.", "Removes downloaded .deb files."), Caution, false)
            .cmd("apt-get", &["clean"], true)
            .sizing("/var/cache/apt/archives"),
        Cleaner::new("dnfcache", admin, tr("Caché de dnf", "dnf cache"),
            tr("Limpia los datos descargados por dnf.", "Cleans data downloaded by dnf."), Caution, false)
            .cmd("dnf", &["clean", "all"], true)
            .sizing("/var/cache/libdnf5")
            .sizing("/var/cache/dnf"),
        Cleaner::new("journal", admin, tr("Registros del sistema (journal)", "System logs (journal)"),
            tr("Conserva solo los últimos 7 días.", "Keeps only the last 7 days."), Caution, false)
            .cmd("journalctl", &["--vacuum-time=7d"], true)
            .sizing("/var/log/journal"),
        Cleaner::new("flatpakunused", admin, tr("Runtimes de Flatpak sin usar", "Unused Flatpak runtimes"),
            tr("Quita runtimes que ya no necesita ninguna app.", "Removes runtimes that no app needs anymore."), Caution, false)
            .cmd("flatpak", &["uninstall", "--unused", "-y"], false),
    ]
}

fn resolve(pattern: &str) -> String {
    pattern
        .replace("{home}", &home().to_string_lossy())
        .replace("{config}", &config_dir().to_string_lossy())
        .replace("{cache}", &cache_dir().to_string_lossy())
        .replace("{data}", &data_dir().to_string_lossy())
}

fn wildcard(pat: &str, text: &str) -> bool {
    fn m(p: &[char], t: &[char]) -> bool {
        match p.first() {
            None => t.is_empty(),
            Some(&'*') => m(&p[1..], t) || (!t.is_empty() && m(p, &t[1..])),
            Some(c) => !t.is_empty() && t[0] == *c && m(&p[1..], &t[1..]),
        }
    }
    let p: Vec<char> = pat.chars().collect();
    let t: Vec<char> = text.chars().collect();
    m(&p, &t)
}

/// Expande una ruta con comodines a las rutas que existen realmente.
pub fn expand(pattern: &str) -> Vec<PathBuf> {
    let full = resolve(pattern);
    let comps: Vec<&str> = full.split('/').filter(|c| !c.is_empty()).collect();
    if comps.is_empty() {
        return vec![];
    }
    let mut current: Vec<PathBuf> = vec![PathBuf::from("/")];
    for comp in comps {
        let mut next: Vec<PathBuf> = Vec::new();
        if comp.contains('*') {
            for base in &current {
                if let Ok(rd) = fs::read_dir(base) {
                    for e in rd.flatten() {
                        let n = e.file_name().to_string_lossy().into_owned();
                        if wildcard(comp, &n) {
                            next.push(e.path());
                        }
                    }
                }
            }
        } else {
            for base in &current {
                let p = base.join(comp);
                if fs::symlink_metadata(&p).is_ok() {
                    next.push(p);
                }
            }
        }
        current = next;
        if current.is_empty() {
            break;
        }
    }
    current
}

/// Rutas concretas que borraría este limpiador.
pub fn concrete_targets(c: &Cleaner) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for t in &c.targets {
        for p in expand(&t.pattern) {
            if t.contents {
                // Solo carpetas reales: nunca entramos a través de un enlace simbólico.
                let is_real_dir = fs::symlink_metadata(&p).map(|m| m.is_dir()).unwrap_or(false);
                if !is_real_dir {
                    continue;
                }
                if let Ok(rd) = fs::read_dir(&p) {
                    for e in rd.flatten() {
                        out.push(e.path());
                    }
                }
            } else {
                out.push(p);
            }
        }
    }
    out
}

fn sizing_total(c: &Cleaner) -> u64 {
    c.size_paths
        .iter()
        .flat_map(|p| expand(p))
        .map(|p| dir_size(&p))
        .sum()
}

/// ¿Está instalada la app a la que pertenece este limpiador?
pub fn is_installed(c: &Cleaner) -> bool {
    if let Some(cmd) = c.needs_cmd {
        if !has_command(cmd) {
            return false;
        }
    }
    if c.bins.is_empty() && c.flatpak_ids.is_empty() {
        return true;
    }
    if c.bins.iter().any(|b| has_command(b)) {
        return true;
    }
    c.flatpak_ids.iter().any(|id| {
        Path::new("/var/lib/flatpak/app").join(id).exists()
            || home().join(".local/share/flatpak/app").join(id).exists()
    })
}

pub fn analyze(c: &Cleaner) -> Analysis {
    let size: u64 = concrete_targets(c).iter().map(|p| dir_size(p)).sum::<u64>() + sizing_total(c);
    let visible = is_installed(c)
        && if c.clipboard {
            true
        } else if !c.targets.is_empty() {
            size > 0
        } else if c.command.is_some() {
            if c.size_paths.is_empty() {
                true
            } else {
                // Si no podemos leer la carpeta (p. ej. el journal), asumimos que hay algo.
                let unreadable = c
                    .size_paths
                    .iter()
                    .flat_map(|p| expand(p))
                    .any(|p| p.is_dir() && fs::read_dir(&p).is_err());
                size > 0 || unreadable
            }
        } else {
            false
        };
    Analysis { size, visible }
}

pub fn is_busy(c: &Cleaner, snap: &Snapshot) -> bool {
    c.busy.iter().any(|b| snap.names.contains(*b))
}

pub fn run_clean(c: &Cleaner, snap: &Snapshot) -> CleanResult {
    let mut res = CleanResult { freed: 0, errors: Vec::new(), skipped: None };
    if is_busy(c, snap) {
        res.skipped = Some(fmt(
            tr(
                "{}: está en ejecución, ciérralo y vuelve a analizar.",
                "{}: is running, close it and analyze again.",
            ),
            &[c.name],
        ));
        return res;
    }
    for path in concrete_targets(c) {
        if let Err(e) = validate_clean(&path) {
            res.errors.push(format!("{}: {}", path.display(), e));
            continue;
        }
        let size = dir_size(&path);
        match permanent(&path) {
            Ok(()) => res.freed += size,
            Err(e) => res.errors.push(format!("{}: {}", path.display(), e)),
        }
    }
    if let Some(cmd) = &c.command {
        let before = sizing_total(c);
        let status = if cmd.root {
            Command::new("pkexec").arg(cmd.program).args(&cmd.args).status()
        } else {
            Command::new(cmd.program).args(&cmd.args).status()
        };
        match status {
            Ok(s) if s.success() => {
                res.freed += before.saturating_sub(sizing_total(c));
            }
            Ok(s) => res.errors.push(fmt(
                tr("{}: terminó con error ({})", "{}: failed ({})"),
                &[c.name, &s.to_string()],
            )),
            Err(e) => res.errors.push(format!("{}: {}", c.name, e)),
        }
    }
    res
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wildcard_matches() {
        assert!(wildcard("*", "Default"));
        assert!(wildcard("Profile *", "Profile 1"));
        assert!(wildcard("*.default", "abc.default"));
        assert!(!wildcard("Profile *", "Default"));
    }

    #[test]
    fn catalog_has_unique_ids() {
        let c = catalog();
        let mut ids: Vec<&str> = c.iter().map(|x| x.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), c.len());
    }
}
