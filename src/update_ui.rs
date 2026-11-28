//! Pestaña "Actualizaciones": solo actualiza Sweepr (consulta las releases de GitHub).
//! También muestra el autor y el enlace al repositorio.

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gio, glib};

use sweepr::i18n::{fmt, tr};
use sweepr::update::{self, Release};

#[derive(Clone)]
struct UUi {
    window: adw::ApplicationWindow,
    stack: adw::ViewStack,
    root: gtk::Widget,
    status: gtk::Label,
    latest_row: adw::ActionRow,
    notes_group: adw::PreferencesGroup,
    notes: gtk::Label,
    check_btn: gtk::Button,
    install_btn: gtk::Button,
    restart_btn: gtk::Button,
    spinner: gtk::Spinner,
    release: Rc<RefCell<Option<Release>>>,
}

pub fn page(
    window: &adw::ApplicationWindow,
    _toasts: &adw::ToastOverlay,
    stack: &adw::ViewStack,
) -> gtk::Widget {
    // ---------- Versiones ----------
    let versions = adw::PreferencesGroup::builder().title(update::APP_NAME).build();
    let current_row = adw::ActionRow::builder()
        .title(tr("Versión instalada", "Installed version"))
        .subtitle(update::current_version())
        .build();
    let latest_row = adw::ActionRow::builder()
        .title(tr("Última versión", "Latest version"))
        .subtitle("—")
        .build();
    versions.add(&current_row);
    versions.add(&latest_row);

    let status = gtk::Label::builder().xalign(0.0).wrap(true).build();
    status.add_css_class("dim-label");

    // ---------- Novedades ----------
    let notes_group = adw::PreferencesGroup::builder()
        .title(tr("Novedades", "What's new"))
        .visible(false)
        .build();
    let notes = gtk::Label::builder()
        .xalign(0.0)
        .wrap(true)
        .selectable(true)
        .build();
    notes_group.add(&notes);

    // ---------- Botones ----------
    let check_btn = gtk::Button::with_label(tr("Buscar actualizaciones", "Check for updates"));
    let install_btn = gtk::Button::with_label(tr("Actualizar ahora", "Update now"));
    install_btn.add_css_class("suggested-action");
    install_btn.set_visible(false);
    let restart_btn = gtk::Button::with_label(tr("Reiniciar Sweepr", "Restart Sweepr"));
    restart_btn.add_css_class("suggested-action");
    restart_btn.set_visible(false);
    let spinner = gtk::Spinner::builder().visible(false).build();

    let buttons = gtk::Box::builder()
        .orientation(gtk::Orientation::Horizontal)
        .spacing(12)
        .build();
    buttons.append(&check_btn);
    buttons.append(&install_btn);
    buttons.append(&restart_btn);
    buttons.append(&spinner);

    // ---------- Créditos ----------
    let credits = gtk::Box::builder()
        .orientation(gtk::Orientation::Horizontal)
        .spacing(6)
        .halign(gtk::Align::Start)
        .build();
    let made_by = gtk::Label::new(Some(tr("Hecho por", "Made by")));
    made_by.add_css_class("dim-label");
    credits.append(&made_by);
    credits.append(&gtk::LinkButton::with_label(update::AUTHOR_URL, update::AUTHOR));
    let sep = gtk::Label::new(Some("·"));
    sep.add_css_class("dim-label");
    credits.append(&sep);
    credits.append(&gtk::LinkButton::with_label(
        update::REPO_URL,
        tr("Repositorio en GitHub", "GitHub repository"),
    ));

    let content = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(18)
        .margin_top(24)
        .margin_bottom(24)
        .margin_start(12)
        .margin_end(12)
        .build();
    content.append(&versions);
    content.append(&status);
    content.append(&buttons);
    content.append(&notes_group);
    content.append(&credits);

    let clamp = adw::Clamp::builder().maximum_size(760).child(&content).build();
    let scroll = gtk::ScrolledWindow::builder().vexpand(true).child(&clamp).build();

    let about_btn = gtk::Button::from_icon_name("help-about-symbolic");
    about_btn.set_tooltip_text(Some(tr("Acerca de Sweepr", "About Sweepr")));
    let header = adw::HeaderBar::new();
    header.pack_end(&about_btn);

    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&header);
    toolbar.set_content(Some(&scroll));

    let u = UUi {
        window: window.clone(),
        stack: stack.clone(),
        root: toolbar.clone().upcast(),
        status,
        latest_row,
        notes_group,
        notes,
        check_btn: check_btn.clone(),
        install_btn: install_btn.clone(),
        restart_btn: restart_btn.clone(),
        spinner,
        release: Rc::new(RefCell::new(None)),
    };

    {
        let u2 = u.clone();
        check_btn.connect_clicked(move |_| run_check(&u2, false));
    }
    {
        let u2 = u.clone();
        install_btn.connect_clicked(move |_| run_install(&u2));
    }
    {
        let u2 = u.clone();
        restart_btn.connect_clicked(move |_| restart(&u2));
    }
    {
        let w = window.clone();
        about_btn.connect_clicked(move |_| show_about(&w));
    }

    if update::auto_check_enabled() {
        run_check(&u, true);
    }
    toolbar.upcast()
}

fn show_about(window: &adw::ApplicationWindow) {
    let about = adw::AboutDialog::builder()
        .application_name(update::APP_NAME)
        .application_icon("edit-clear-all-symbolic")
        .developer_name(update::AUTHOR)
        .version(update::current_version())
        .website(update::REPO_URL)
        .issue_url(format!("{}/issues", update::REPO_URL))
        .license_type(gtk::License::Gpl30)
        .copyright("© 2026 darknessgithb-pixel")
        .comments(tr(
            "Desinstalador completo y limpiador para Linux.",
            "Complete uninstaller and cleaner for Linux.",
        ))
        .build();
    about.set_developers(&[&format!("{} {}", update::AUTHOR, update::AUTHOR_URL)]);
    about.present(Some(window));
}

fn busy(u: &UUi, on: bool) {
    u.spinner.set_visible(on);
    u.spinner.set_spinning(on);
}

fn run_check(u: &UUi, silent: bool) {
    busy(u, true);
    u.check_btn.set_sensitive(false);
    if !silent {
        u.status.set_text(tr("Buscando…", "Checking…"));
    }
    let u = u.clone();
    glib::spawn_future_local(async move {
        let res = gio::spawn_blocking(update::latest)
            .await
            .unwrap_or_else(|_| Err(tr("error interno", "internal error").to_string()));
        busy(&u, false);
        u.check_btn.set_sensitive(true);
        match res {
            Ok(rel) => {
                u.latest_row.set_subtitle(&rel.version);
                if update::is_newer(&rel.version, update::current_version()) {
                    show_available(&u, rel);
                } else if !silent {
                    u.status.set_text(tr("Estás al día.", "You are up to date."));
                } else {
                    u.status.set_text("");
                }
            }
            Err(e) => {
                if !silent {
                    u.status.set_text(&fmt(
                        tr("No se pudo comprobar: {}", "Could not check: {}"),
                        &[&e],
                    ));
                }
            }
        }
    });
}

fn show_available(u: &UUi, rel: Release) {
    let mut text = fmt(
        tr("Hay una versión nueva: {}", "A new version is available: {}"),
        &[&rel.version],
    );
    let notes: String = rel.notes.chars().take(1500).collect();
    u.notes.set_text(&notes);
    u.notes_group.set_visible(!notes.trim().is_empty());

    match update::can_self_update() {
        Ok(_) if rel.asset_url.is_some() => {
            u.install_btn.set_visible(true);
            u.install_btn.set_sensitive(true);
        }
        Ok(_) => {
            text.push('\n');
            text.push_str(&fmt(
                tr(
                    "Esta versión no trae un binario para {}. Descárgala desde el repositorio.",
                    "This release has no binary for {}. Download it from the repository.",
                ),
                &[std::env::consts::ARCH],
            ));
            u.install_btn.set_visible(false);
        }
        Err(reason) => {
            text.push('\n');
            text.push_str(&reason);
            u.install_btn.set_visible(false);
        }
    }
    u.status.set_text(&text);
    *u.release.borrow_mut() = Some(rel);
    u.stack.page(&u.root).set_needs_attention(true);
}

fn run_install(u: &UUi) {
    let rel = match u.release.borrow().clone() {
        Some(r) => r,
        None => return,
    };
    let version = rel.version.clone();
    busy(u, true);
    u.install_btn.set_sensitive(false);
    u.check_btn.set_sensitive(false);
    u.status.set_text(tr("Descargando e instalando…", "Downloading and installing…"));

    let u = u.clone();
    glib::spawn_future_local(async move {
        let res = gio::spawn_blocking(move || update::install(&rel))
            .await
            .unwrap_or_else(|_| Err(tr("error interno", "internal error").to_string()));
        busy(&u, false);
        u.check_btn.set_sensitive(true);
        match res {
            Ok(_) => {
                u.status.set_text(&fmt(
                    tr(
                        "Actualizado a la versión {}. Reinicia Sweepr para usarla.",
                        "Updated to version {}. Restart Sweepr to use it.",
                    ),
                    &[&version],
                ));
                u.install_btn.set_visible(false);
                u.restart_btn.set_visible(true);
                u.stack.page(&u.root).set_needs_attention(false);
            }
            Err(e) => {
                u.status.set_text(&fmt(
                    tr("No se pudo actualizar: {}", "Update failed: {}"),
                    &[&e],
                ));
                u.install_btn.set_sensitive(true);
            }
        }
    });
}

fn restart(u: &UUi) {
    if let Ok(exe) = std::env::current_exe() {
        let exe_s = exe.to_string_lossy().trim_end_matches(" (deleted)").to_string();
        // Esperamos un segundo para que esta instancia se cierre antes de abrir la nueva.
        let _ = std::process::Command::new("sh")
            .arg("-c")
            .arg("sleep 1; exec \"$0\"")
            .arg(&exe_s)
            .spawn();
    }
    if let Some(app) = u.window.application() {
        app.quit();
    }
}
