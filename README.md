# Sweepr

**English** · [Español](#español)

A complete uninstaller and cleaner for Linux. Pick a program (package, Flatpak, Snap, AppImage…)
and choose what to remove: the program itself, its settings, cache, data and state.
It also has a BleachBit-style cleaner tab.

Written in Rust with GTK4 + libadwaita: it starts fast and has no web runtime.
The interface is available in English and Spanish and follows your system language
(force it with `SWEEPR_LANG=en` or `SWEEPR_LANG=es`).

## Preview

<video src="https://raw.githubusercontent.com/darknessgithb-pixel/Sweepr/main/assets/preview.mp4" controls muted width="100%"></video>

## Features

- Lists installed programs: APT/dpkg, Pacman, RPM, Flatpak, Snap and AppImages.
- Finds leftovers in `~/.config`, `~/.cache`, `~/.local/share`, `~/.local/state`, `~/.var/app`,
  `~/snap`, home dotfiles and `/etc`, matching by **exact** name only (never by substring).
- Each leftover is tagged Safe / Review (saved data) / Danger (system).
- Sends files to the trash by default; "Delete without using the trash" removes them permanently.
- If the program cannot be uninstalled, its data is not touched.
- Protected paths that are never deleted (`.ssh`, `.gnupg`, keyrings, `.bashrc`…): see `src/safety.rs`.

### Safety checks

- Detects **running** programs (reading `/proc`) and blocks uninstalling them until you close them.
  Daemons count too: if a running process executes a file of the package, it is considered running.
- Marks **system** programs and blocks them: essential packages, the kernel, glibc, systemd…
  On Debian/Ubuntu it uses the `Essential` / `Priority: required` flags; on Arch it checks
  dependencies with `pacman -Rns -p` and will not let you remove anything that breaks other packages.
- Warns about **which other packages would be removed** together with the one you chose (apt and pacman).
- Everything is checked again right before deleting.

### Cleaning tab (BleachBit-style)

Only installed apps that actually have something to clean are shown, each with its size and a risk tag:
thumbnails, font cache, recent files, clipboard, trash, terminal history, browser caches
(Firefox, Chrome, Chromium, Brave, Edge), VS Code, Discord, Spotify, Steam, pip, npm, Yarn, Go, Cargo,
and administrator commands (pacman/apt/dnf cache, journal, unused Flatpak runtimes).
If the related app is open, that cleaner is skipped automatically.

### Updates

The **Updates** tab only updates Sweepr itself. It checks the latest GitHub release, and if there is a
newer version it downloads the binary, verifies its checksum, checks that it starts correctly and
replaces the installed one. Then you just press "Restart Sweepr".

- It needs `curl` (or `wget`) and `tar`.
- If Sweepr is installed in a protected folder (for example from a distro package), it tells you to
  update it with the same method you used to install it.
- On startup it makes one request to `api.github.com` to look for updates.
  Disable it with `SWEEPR_NO_UPDATE_CHECK=1`.

## Build

You need Rust (https://rustup.rs) and the GTK4 and libadwaita development libraries (≥ 1.5):

- Debian/Ubuntu: `sudo apt install build-essential libgtk-4-dev libadwaita-1-dev`
- Arch/CachyOS: `sudo pacman -S base-devel gtk4 libadwaita rustup`
- Fedora: `sudo dnf install gcc gtk4-devel libadwaita-devel`

```
cargo test --lib
cargo run --release
```

## Layout

- `src/detect.rs` – installed program detection
- `src/leftovers.rs` – leftover search
- `src/remove.rs` – uninstall and delete
- `src/safety.rs` – protected paths and validation
- `src/running.rs` – running processes
- `src/system.rs` – system program protection and dependencies
- `src/cleaner.rs` – cleaner catalog and engine
- `src/i18n.rs` – English / Spanish
- `src/update.rs`, `src/update_ui.rs` – self-update from GitHub releases
- `src/ui.rs`, `src/clean_ui.rs` – GTK4/libadwaita interface

## Releasing a new version

1. Bump `version` in `Cargo.toml`.
2. Commit, then `git tag v0.5.0 && git push && git push --tags`.
3. The GitHub Action in `.github/workflows/release.yml` builds the binaries and publishes the release.
   Installed copies will offer the update in the Updates tab.

## Roadmap

- Table of known paths (e.g. Firefox → `~/.mozilla`)
- More cleaners (browser history and cookies, more apps)
- CLI mode on top of the same core

---

## Credits

Made by [darknessgithb-pixel](https://github.com/darknessgithb-pixel) · https://github.com/darknessgithb-pixel/Sweepr

License: GPL-3.0-or-later

---

# Español

Desinstalador completo y limpiador para Linux. Eliges un programa (paquete, Flatpak, Snap, AppImage…)
y decides qué eliminar: el programa, su configuración, caché, datos y estado.
Incluye una pestaña de limpieza estilo BleachBit.

Escrito en Rust con GTK4 + libadwaita: se abre rápido y no depende de ningún runtime web.
La interfaz está en inglés y español y sigue el idioma del sistema
(se puede forzar con `SWEEPR_LANG=en` o `SWEEPR_LANG=es`).

## Qué hace

- Lista los programas instalados: APT/dpkg, Pacman, RPM, Flatpak, Snap y AppImages.
- Busca sus restos en `~/.config`, `~/.cache`, `~/.local/share`, `~/.local/state`, `~/.var/app`,
  `~/snap`, dotfiles del home y `/etc`, coincidiendo solo por nombre **exacto** (nunca por subcadena).
- Cada resto lleva una etiqueta: Seguro / Revisar (datos guardados) / Peligro (sistema).
- Por defecto manda a la papelera; "Borrar sin papelera" lo elimina de forma permanente.
- Si falla la desinstalación del programa, no toca sus datos.
- Rutas protegidas que nunca se borran (`.ssh`, `.gnupg`, llaveros, `.bashrc`…): ver `src/safety.rs`.

### Protección contra errores

- Detecta los programas **en ejecución** (leyendo `/proc`) y bloquea su desinstalación hasta que los cierres.
  También detecta demonios: si un proceso en marcha ejecuta un archivo del paquete, cuenta como en ejecución.
- Marca los programas **del sistema** y los bloquea: paquetes esenciales, el kernel, glibc, systemd…
  En Debian/Ubuntu usa la marca `Essential`/`Priority: required`; en Arch comprueba las dependencias con
  `pacman -Rns -p` y no deja desinstalar nada que rompa otros paquetes.
- Avisa de **qué otros paquetes se quitarían a la vez** (apt y pacman).
- Vuelve a comprobar todo justo antes de borrar.

### Pestaña Limpieza (estilo BleachBit)

Solo aparecen las apps instaladas que tienen algo que limpiar, con su tamaño y etiqueta de riesgo:
miniaturas, caché de fuentes, archivos recientes, portapapeles, papelera, historial de la terminal,
cachés de navegadores (Firefox, Chrome, Chromium, Brave, Edge), VS Code, Discord, Spotify, Steam,
pip, npm, Yarn, Go, Cargo y comandos de administrador (caché de pacman/apt/dnf, journal,
runtimes de Flatpak sin usar). Si la app asociada está abierta, ese limpiador se salta automáticamente.

### Actualizaciones

La pestaña **Actualizaciones** solo actualiza Sweepr. Consulta la última release de GitHub y, si hay una
versión nueva, descarga el binario, verifica su suma de comprobación, comprueba que arranca y
reemplaza el instalado. Después solo tienes que pulsar «Reiniciar Sweepr».

- Necesita `curl` (o `wget`) y `tar`.
- Si Sweepr está en una carpeta protegida (por ejemplo, instalado desde un paquete), te indica que lo
  actualices con el mismo método con el que lo instalaste.
- Al arrancar hace una consulta a `api.github.com` para buscar actualizaciones.
  Se desactiva con `SWEEPR_NO_UPDATE_CHECK=1`.

## Compilar

Necesitas Rust (https://rustup.rs) y las librerías de desarrollo de GTK4 y libadwaita (≥ 1.5):

- Debian/Ubuntu: `sudo apt install build-essential libgtk-4-dev libadwaita-1-dev`
- Arch/CachyOS: `sudo pacman -S base-devel gtk4 libadwaita rustup`
- Fedora: `sudo dnf install gcc gtk4-devel libadwaita-devel`

```
cargo test --lib
cargo run --release
```

## Créditos

Hecho por [darknessgithb-pixel](https://github.com/darknessgithb-pixel) · https://github.com/darknessgithb-pixel/Sweepr

Licencia: GPL-3.0-or-later
