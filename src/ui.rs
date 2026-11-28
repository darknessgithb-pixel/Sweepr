use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gio, glib};

use sweepr::detect;
use sweepr::i18n::{fmt, tr};
use sweepr::leftovers;
use sweepr::model::{InstalledApp, Leftover, Risk};
use sweepr::remove::{self, Mode};
use sweepr::running;
use sweepr::system::{self, Assessment};
use sweepr::util::human_size;

#[derive(Default)]
struct Data {
    apps: Vec<InstalledApp>,
    names: Vec<String>,
    requested: Option<String>,
    selected_idx: Option<usize>,
    current: Option<InstalledApp>,
    leftovers: Vec<Leftover>,
    checks: Vec<gtk::CheckButton>,
    program_check: Option<gtk::CheckButton>,
    locked: bool,
    also_removed: Vec<String>,
}

#[derive(Clone)]
struct Ui {
    window: adw::ApplicationWindow,
    toasts: adw::ToastOverlay,
    split: adw::NavigationSplitView,
    list: gtk::ListBox,
    stack: gtk::Stack,
    banner: adw::Banner,
    title: gtk::Label,
    subtitle: gtk::Label,
    rows: gtk::ListBox,
    bar: gtk::ActionBar,
    summary: gtk::Label,
    select_all: gtk::Button,
    permanent: gtk::CheckButton,
    remove_btn: gtk::Button,
    data: Rc<RefCell<Data>>,
}

pub fn build(app: &adw::Application) {
    let toasts = adw::ToastOverlay::new();
    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title("Sweepr")
        .default_width(1000)
        .default_height(680)
        .build();

    let apps_widget = apps_page(&window, &toasts);
    let clean_widget = crate::clean_ui::page(&window, &toasts);

    let view_stack = adw::ViewStack::new();
    view_stack.add_titled_with_icon(&apps_widget, Some("apps"), tr("Programas", "Programs"), "applications-system-symbolic");
    view_stack.add_titled_with_icon(&clean_widget, Some("clean"), tr("Limpieza", "Cleaning"), "edit-clear-all-symbolic");

    let update_widget = crate::update_ui::page(&window, &toasts, &view_stack);
    view_stack.add_titled_with_icon(
        &update_widget,
        Some("updates"),
        tr("Actualizaciones", "Updates"),
        "software-update-available-symbolic",
    );

    let switcher = adw::ViewSwitcherBar::new();
    switcher.set_stack(Some(&view_stack));
    switcher.set_reveal(true);

    let root = adw::ToolbarView::new();
    root.set_content(Some(&view_stack));
    root.add_bottom_bar(&switcher);

    toasts.set_child(Some(&root));
    window.set_content(Some(&toasts));
    window.present();
}

fn apps_page(window: &adw::ApplicationWindow, toasts: &adw::ToastOverlay) -> gtk::Widget {
    let data = Rc::new(RefCell::new(Data::default()));

    // ---------- Barra lateral ----------
    let search = gtk::SearchEntry::builder()
        .placeholder_text(tr("Buscar programa…", "Search programs…"))
        .hexpand(true)
        .build();
    let search_box = gtk::Box::builder()
        .margin_start(8)
        .margin_end(8)
        .margin_top(4)
        .margin_bottom(8)
        .build();
    search_box.append(&search);

    let list = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::Single)
        .build();
    list.add_css_class("navigation-sidebar");
    let list_scroll = gtk::ScrolledWindow::builder()
        .vexpand(true)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .child(&list)
        .build();

    let side_box = gtk::Box::builder().orientation(gtk::Orientation::Vertical).build();
    side_box.append(&search_box);
    side_box.append(&list_scroll);

    let refresh = gtk::Button::from_icon_name("view-refresh-symbolic");
    refresh.set_tooltip_text(Some(tr("Volver a escanear", "Scan again")));
    let side_header = adw::HeaderBar::new();
    side_header.pack_start(&refresh);
    let side_toolbar = adw::ToolbarView::new();
    side_toolbar.add_top_bar(&side_header);
    side_toolbar.set_content(Some(&side_box));
    let side_page = adw::NavigationPage::new(&side_toolbar, tr("Programas", "Programs"));

    // ---------- Contenido ----------
    let empty = adw::StatusPage::builder()
        .icon_name("user-trash-symbolic")
        .title(tr("Elige un programa", "Choose a program"))
        .description(tr("Verás sus restos: configuración, caché y datos guardados.", "You will see its leftovers: settings, cache and saved data."))
        .build();

    let spinner = gtk::Spinner::builder()
        .spinning(true)
        .width_request(32)
        .height_request(32)
        .halign(gtk::Align::Center)
        .valign(gtk::Align::Center)
        .build();

    let title = gtk::Label::builder()
        .halign(gtk::Align::Start)
        .xalign(0.0)
        .wrap(true)
        .build();
    title.add_css_class("title-1");
    let subtitle = gtk::Label::builder().halign(gtk::Align::Start).xalign(0.0).build();
    subtitle.add_css_class("dim-label");
    let rows = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .build();
    rows.add_css_class("boxed-list");

    let details_box = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(12)
        .margin_top(24)
        .margin_bottom(24)
        .margin_start(12)
        .margin_end(12)
        .build();
    details_box.append(&title);
    details_box.append(&subtitle);
    details_box.append(&rows);
    let clamp = adw::Clamp::builder().maximum_size(760).child(&details_box).build();
    let details_scroll = gtk::ScrolledWindow::builder().vexpand(true).child(&clamp).build();

    let stack = gtk::Stack::new();
    stack.add_named(&empty, Some("empty"));
    stack.add_named(&spinner, Some("loading"));
    stack.add_named(&details_scroll, Some("details"));
    stack.set_visible_child_name("loading");

    let banner = adw::Banner::new("");
    banner.set_button_label(Some(tr("Comprobar de nuevo", "Check again")));
    banner.set_revealed(false);

    let bar = gtk::ActionBar::new();
    let select_all = gtk::Button::with_label(tr("Marcar / desmarcar todo", "Select / unselect all"));
    let summary = gtk::Label::new(None);
    summary.add_css_class("dim-label");
    let permanent = gtk::CheckButton::with_label(tr("Borrar sin papelera", "Delete without using the trash"));
    let remove_btn = gtk::Button::with_label(tr("Desinstalar", "Uninstall"));
    remove_btn.add_css_class("destructive-action");
    bar.pack_start(&select_all);
    bar.pack_start(&summary);
    bar.pack_end(&remove_btn);
    bar.pack_end(&permanent);
    bar.set_revealed(false);

    let content_header = adw::HeaderBar::new();
    let content_toolbar = adw::ToolbarView::new();
    content_toolbar.add_top_bar(&content_header);
    content_toolbar.add_top_bar(&banner);
    content_toolbar.set_content(Some(&stack));
    content_toolbar.add_bottom_bar(&bar);
    let content_page = adw::NavigationPage::new(&content_toolbar, tr("Detalles", "Details"));

    let split = adw::NavigationSplitView::new();
    split.set_sidebar(Some(&side_page));
    split.set_content(Some(&content_page));
    split.set_min_sidebar_width(260.0);
    split.set_max_sidebar_width(340.0);

    let ui = Ui {
        window: window.clone(),
        toasts: toasts.clone(),
        split: split.clone(),
        list: list.clone(),
        stack,
        banner: banner.clone(),
        title,
        subtitle,
        rows,
        bar,
        summary,
        select_all: select_all.clone(),
        permanent,
        remove_btn: remove_btn.clone(),
        data: data.clone(),
    };

    // ---------- Señales ----------
    {
        let data = data.clone();
        let search = search.clone();
        list.set_filter_func(move |row| {
            let q = search.text().to_lowercase();
            if q.is_empty() {
                return true;
            }
            match data.try_borrow() {
                Ok(d) => d
                    .names
                    .get(row.index() as usize)
                    .map_or(true, |n| n.contains(&q)),
                Err(_) => true,
            }
        });
    }
    {
        let list = list.clone();
        search.connect_search_changed(move |_| list.invalidate_filter());
    }
    {
        let ui = ui.clone();
        list.connect_row_selected(move |_, row| {
            if let Some(row) = row {
                select_app(&ui, row.index() as usize);
            }
        });
    }
    {
        let ui = ui.clone();
        refresh.connect_clicked(move |_| load_apps(&ui));
    }
    {
        let ui = ui.clone();
        banner.connect_button_clicked(move |_| {
            let idx = ui.data.borrow().selected_idx;
            if let Some(i) = idx {
                select_app(&ui, i);
            }
        });
    }
    {
        let ui = ui.clone();
        select_all.connect_clicked(move |_| {
            let (checks, program) = {
                let d = ui.data.borrow();
                (d.checks.clone(), d.program_check.clone())
            };
            let any_off = checks.iter().any(|c| !c.is_active())
                || program.as_ref().map_or(false, |p| !p.is_active());
            for c in &checks {
                c.set_active(any_off);
            }
            if let Some(p) = program {
                p.set_active(any_off);
            }
        });
    }
    {
        let ui = ui.clone();
        remove_btn.connect_clicked(move |_| confirm_removal(&ui));
    }

    load_apps(&ui);
    split.upcast()
}

fn clear(list: &gtk::ListBox) {
    while let Some(child) = list.first_child() {
        list.remove(&child);
    }
}

fn make_icon(icon: &Option<String>) -> gtk::Image {
    let fallback = "application-x-executable";
    let img = match icon {
        Some(i) if i.starts_with('/') && std::path::Path::new(i).exists() => {
            gtk::Image::from_file(i)
        }
        Some(i) => {
            let has = gtk::gdk::Display::default()
                .map(|d| gtk::IconTheme::for_display(&d).has_icon(i))
                .unwrap_or(false);
            gtk::Image::from_icon_name(if has { i.as_str() } else { fallback })
        }
        None => gtk::Image::from_icon_name(fallback),
    };
    img.set_pixel_size(32);
    img
}

fn load_apps(ui: &Ui) {
    ui.stack.set_visible_child_name("loading");
    ui.bar.set_revealed(false);
    ui.banner.set_revealed(false);
    let ui = ui.clone();
    glib::spawn_future_local(async move {
        let (apps, flags) = gio::spawn_blocking(|| {
            let apps = detect::installed_apps();
            let snap = running::snapshot();
            let flags: Vec<(bool, bool)> = apps
                .iter()
                .map(|a| (running::is_running(a, &snap), system::quick_blocked(a).is_some()))
                .collect();
            (apps, flags)
        })
        .await
        .unwrap_or_default();

        clear(&ui.list);
        {
            let mut d = ui.data.borrow_mut();
            d.names = apps.iter().map(|a| a.name.to_lowercase()).collect();
            d.apps = apps.clone();
            d.current = None;
            d.requested = None;
            d.selected_idx = None;
        }
        for (a, (is_running, is_protected)) in apps.iter().zip(flags) {
            let row = adw::ActionRow::builder()
                .title(glib::markup_escape_text(&a.name))
                .subtitle(a.source.label())
                .build();
            row.add_prefix(&make_icon(&a.icon));
            if is_protected {
                let lock = gtk::Image::from_icon_name("changes-prevent-symbolic");
                lock.set_tooltip_text(Some(tr("Programa protegido del sistema", "Protected system program")));
                row.add_suffix(&lock);
            }
            if is_running {
                let l = gtk::Label::new(Some(tr("En ejecución", "Running")));
                l.add_css_class("success");
                l.add_css_class("caption-heading");
                row.add_suffix(&l);
            }
            ui.list.append(&row);
        }
        ui.stack.set_visible_child_name("empty");
    });
}

fn select_app(ui: &Ui, idx: usize) {
    let app = match ui.data.borrow().apps.get(idx).cloned() {
        Some(a) => a,
        None => return,
    };
    {
        let mut d = ui.data.borrow_mut();
        d.requested = Some(app.id.clone());
        d.selected_idx = Some(idx);
    }
    ui.split.set_show_content(true);
    ui.stack.set_visible_child_name("loading");
    ui.bar.set_revealed(false);
    ui.banner.set_revealed(false);

    let ui = ui.clone();
    glib::spawn_future_local(async move {
        let a2 = app.clone();
        let (items, assess, running_now) = gio::spawn_blocking(move || {
            let snap = running::snapshot();
            (
                leftovers::find_leftovers(&a2),
                system::assess(&a2),
                system::is_running_deep(&a2, &snap),
            )
        })
        .await
        .unwrap_or_default();
        // Si mientras tanto elegiste otro programa, descartamos este resultado.
        if ui.data.borrow().requested.as_deref() != Some(app.id.as_str()) {
            return;
        }
        show_details(&ui, app, items, assess, running_now);
        ui.stack.set_visible_child_name("details");
        ui.bar.set_revealed(true);
    });
}

pub(crate) fn risk_badge(risk: Risk) -> gtk::Label {
    let (text, class) = match risk {
        Risk::Safe => ("Seguro", "success"),
        Risk::Caution => ("Revisar", "warning"),
        Risk::Danger => ("Peligro", "error"),
    };
    let l = gtk::Label::new(Some(text));
    l.add_css_class(class);
    l.add_css_class("caption-heading");
    l
}

fn show_details(
    ui: &Ui,
    app: InstalledApp,
    items: Vec<Leftover>,
    assess: Assessment,
    running_now: bool,
) {
    let locked = running_now || assess.blocked.is_some();

    ui.title.set_text(&app.name);
    let sub = match &app.package {
        Some(p) => format!("{} · {}", app.source.label(), p),
        None => app.source.label().to_string(),
    };
    ui.subtitle.set_text(&sub);
    clear(&ui.rows);

    if running_now {
        ui.banner.set_title(&fmt(
            tr(
                "«{}» está en ejecución. Ciérralo para poder desinstalarlo.",
                "“{}” is running. Close it to be able to uninstall it.",
            ),
            &[&app.name],
        ));
        ui.banner.set_revealed(true);
    } else if assess.blocked.is_some() {
        ui.banner.set_title(tr(
            "Programa protegido: no se puede desinstalar desde aquí.",
            "Protected program: it cannot be uninstalled from here.",
        ));
        ui.banner.set_revealed(true);
    } else {
        ui.banner.set_revealed(false);
    }

    // Fila del programa
    let program_check = gtk::CheckButton::builder()
        .active(!locked && assess.also_removed.is_empty())
        .valign(gtk::Align::Center)
        .build();
    let mut hint = match &assess.blocked {
        Some(b) => b.clone(),
        None => remove::program_hint(&app),
    };
    if !assess.also_removed.is_empty() {
        let shown: Vec<String> = assess.also_removed.iter().take(10).cloned().collect();
        hint.push_str(&fmt(tr("\nTambién se quitarían: {}", "\nThese would also be removed: {}"), &[&shown.join(", ")]));
        if assess.also_removed.len() > shown.len() {
            hint.push_str(&fmt(tr(" y {} más", " and {} more"), &[&(assess.also_removed.len() - shown.len()).to_string()]));
        }
    }
    let program_row = adw::ActionRow::builder()
        .title(tr("El programa", "The program"))
        .subtitle(glib::markup_escape_text(&hint))
        .subtitle_lines(0)
        .activatable_widget(&program_check)
        .build();
    program_row.add_prefix(&program_check);
    ui.rows.append(&program_row);
    {
        let ui2 = ui.clone();
        program_check.connect_toggled(move |_| update_summary(&ui2));
    }

    // Filas de restos
    let mut checks = Vec::new();
    for l in &items {
        let check = gtk::CheckButton::builder()
            .active(l.risk == Risk::Safe && !locked)
            .valign(gtk::Align::Center)
            .build();
        let name = format!("{} · {}", l.category.label(), l.display_name());
        let row = adw::ActionRow::builder()
            .title(glib::markup_escape_text(&name))
            .subtitle(glib::markup_escape_text(&l.path.display().to_string()))
            .activatable_widget(&check)
            .build();
        row.add_prefix(&check);
        let size = gtk::Label::new(Some(&human_size(l.size)));
        size.add_css_class("dim-label");
        row.add_suffix(&size);
        row.add_suffix(&risk_badge(l.risk));
        ui.rows.append(&row);
        let ui2 = ui.clone();
        check.connect_toggled(move |_| update_summary(&ui2));
        checks.push(check);
    }

    if items.is_empty() {
        let row = adw::ActionRow::builder()
            .title(tr("No se han encontrado restos", "No leftovers found"))
            .subtitle(tr("Nada más que borrar en configuración, caché o datos.", "Nothing else to delete in settings, cache or data."))
            .build();
        ui.rows.append(&row);
    }

    ui.rows.set_sensitive(!locked);
    ui.select_all.set_sensitive(!locked);

    {
        let mut d = ui.data.borrow_mut();
        d.current = Some(app);
        d.leftovers = items;
        d.checks = checks;
        d.program_check = Some(program_check);
        d.locked = locked;
        d.also_removed = assess.also_removed;
    }
    update_summary(ui);
}

fn update_summary(ui: &Ui) {
    let d = ui.data.borrow();
    let mut n = 0usize;
    let mut size = 0u64;
    for (i, c) in d.checks.iter().enumerate() {
        if c.is_active() {
            n += 1;
            size += d.leftovers[i].size;
        }
    }
    let program = d.program_check.as_ref().map_or(false, |c| c.is_active());
    ui.summary
        .set_text(&fmt(tr("{} restos · {}", "{} leftovers · {}"), &[&n.to_string(), &human_size(size)]));
    ui.remove_btn.set_sensitive(!d.locked && (n > 0 || program));
}

struct Selection {
    app: InstalledApp,
    program: bool,
    paths: Vec<(PathBuf, bool)>,
    count: usize,
    size: u64,
    risky: bool,
    also_removed: Vec<String>,
}

fn collect_selection(ui: &Ui) -> Option<Selection> {
    let d = ui.data.borrow();
    let app = d.current.clone()?;
    let program = d.program_check.as_ref().map_or(false, |c| c.is_active());
    let mut paths = Vec::new();
    let mut size = 0;
    let mut risky = false;
    for (i, c) in d.checks.iter().enumerate() {
        if c.is_active() {
            let l = &d.leftovers[i];
            paths.push((l.path.clone(), l.needs_root));
            size += l.size;
            if l.risk != Risk::Safe {
                risky = true;
            }
        }
    }
    let count = paths.len();
    Some(Selection {
        app,
        program,
        paths,
        count,
        size,
        risky,
        also_removed: d.also_removed.clone(),
    })
}

fn confirm_removal(ui: &Ui) {
    let sel = match collect_selection(ui) {
        Some(s) => s,
        None => return,
    };
    let permanent = ui.permanent.is_active();
    let mut body = String::new();
    if sel.program {
        body.push_str(tr("Se desinstalará el programa. ", "The program will be uninstalled. "));
        if !sel.also_removed.is_empty() {
            let shown: Vec<String> = sel.also_removed.iter().take(10).cloned().collect();
            body.push_str(&fmt(
                tr(
                    "OJO: el gestor de paquetes también quitará: {}. ",
                    "WARNING: the package manager will also remove: {}. ",
                ),
                &[&shown.join(", ")],
            ));
        }
    }
    if sel.count > 0 {
        body.push_str(&fmt(tr("Se eliminarán {} restos ({}). ", "{} leftovers ({}) will be deleted. "), &[&sel.count.to_string(), &human_size(sel.size)]));
        body.push_str(if permanent {
            tr("Esto NO se puede deshacer.", "This CANNOT be undone.")
        } else {
            tr("Irán a la papelera.", "They will go to the trash.")
        });
    }
    if sel.risky {
        body.push_str(tr(
            "\n\nIncluye datos guardados o archivos del sistema: revisa que sabes lo que haces.",
            "\n\nThis includes saved data or system files: make sure you know what you are doing.",
        ));
    }
    let dialog = adw::AlertDialog::new(Some(&fmt(tr("¿Eliminar {}?", "Delete {}?"), &[&sel.app.name])), Some(&body));
    dialog.add_responses(&[("cancel", tr("Cancelar", "Cancel")), ("ok", tr("Eliminar", "Delete"))]);
    dialog.set_response_appearance("ok", adw::ResponseAppearance::Destructive);
    dialog.set_default_response(Some("cancel"));
    dialog.set_close_response("cancel");
    let ui2 = ui.clone();
    dialog.connect_response(None, move |_, resp| {
        if resp == "ok" {
            run_removal(&ui2);
        }
    });
    dialog.present(Some(&ui.window));
}

fn run_removal(ui: &Ui) {
    let sel = match collect_selection(ui) {
        Some(s) => s,
        None => return,
    };
    let mode = if ui.permanent.is_active() { Mode::Permanent } else { Mode::Trash };
    ui.stack.set_visible_child_name("loading");
    ui.bar.set_revealed(false);
    ui.banner.set_revealed(false);

    let ui = ui.clone();
    glib::spawn_future_local(async move {
        let app = sel.app.clone();
        let (program, paths) = (sel.program, sel.paths.clone());
        let result = gio::spawn_blocking(move || {
            let mut errors: Vec<String> = Vec::new();
            // Última barrera de seguridad, justo antes de borrar nada.
            let snap = running::snapshot();
            if system::is_running_deep(&app, &snap) {
                errors.push(tr("El programa está en ejecución. Ciérralo y vuelve a intentarlo.", "The program is running. Close it and try again.").to_string());
                return (0usize, errors);
            }
            if let Some(reason) = system::assess(&app).blocked {
                errors.push(reason);
                return (0usize, errors);
            }
            // Si el programa no se puede desinstalar (o cancelas la contraseña),
            // no tocamos sus datos.
            if program {
                if let Err(e) = remove::uninstall_program(&app) {
                    errors.push(fmt(tr("Programa: {}", "Program: {}"), &[&e]));
                    return (0usize, errors);
                }
            }
            let out = remove::remove_paths(&paths, mode);
            errors.extend(out.errors);
            (out.removed, errors)
        })
        .await;

        let (removed, errors) = result.unwrap_or((0, vec![tr("error interno", "internal error").to_string()]));
        if errors.is_empty() {
            ui.toasts.add_toast(adw::Toast::new(&fmt(
                tr("Listo: {}{} eliminados", "Done: {}{} removed"),
                &[
                    if sel.program { tr("programa y ", "program and ") } else { "" },
                    &removed.to_string(),
                ],
            )));
        } else {
            let shown: Vec<String> = errors.iter().take(8).cloned().collect();
            let dialog = adw::AlertDialog::new(
                Some(tr("Algo no se pudo eliminar", "Something could not be removed")),
                Some(&shown.join("\n")),
            );
            dialog.add_response("ok", tr("Entendido", "Got it"));
            dialog.present(Some(&ui.window));
        }
        load_apps(&ui);
    });
}
