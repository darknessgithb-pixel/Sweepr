//! Pestaña "Limpieza": catálogo de limpiadores estilo BleachBit.
//! Solo se muestran las apps instaladas que tienen algo que limpiar.

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gio, glib};

use sweepr::cleaner::{self, CleanResult, Cleaner};
use sweepr::i18n::{fmt, tr};
use sweepr::model::Risk;
use sweepr::running;
use sweepr::util::human_size;

use crate::ui::risk_badge;

#[derive(Default)]
struct CState {
    cleaners: Vec<Cleaner>,
    checks: Vec<gtk::CheckButton>,
    labels: Vec<gtk::Label>,
    rows: Vec<adw::ActionRow>,
    group_of: Vec<usize>,
    groups: Vec<adw::PreferencesGroup>,
    sizes: Vec<u64>,
    busy: Vec<bool>,
    visible: Vec<bool>,
}

#[derive(Clone)]
struct CUi {
    window: adw::ApplicationWindow,
    toasts: adw::ToastOverlay,
    summary: gtk::Label,
    clean_btn: gtk::Button,
    nothing: gtk::Label,
    state: Rc<RefCell<CState>>,
}

pub fn page(window: &adw::ApplicationWindow, toasts: &adw::ToastOverlay) -> gtk::Widget {
    let cleaners: Vec<Cleaner> = cleaner::catalog();

    let summary = gtk::Label::new(Some(tr("Analizando…", "Analyzing…")));
    summary.add_css_class("dim-label");
    let clean_btn = gtk::Button::with_label(tr("Limpiar", "Clean"));
    clean_btn.add_css_class("destructive-action");
    clean_btn.set_sensitive(false);

    let nothing = gtk::Label::builder()
        .label(tr(
            "No hay nada que limpiar en las apps instaladas.",
            "There is nothing to clean in your installed apps.",
        ))
        .wrap(true)
        .xalign(0.0)
        .visible(false)
        .build();

    let cui = CUi {
        window: window.clone(),
        toasts: toasts.clone(),
        summary: summary.clone(),
        clean_btn: clean_btn.clone(),
        nothing: nothing.clone(),
        state: Rc::new(RefCell::new(CState::default())),
    };

    let content = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(18)
        .margin_top(24)
        .margin_bottom(24)
        .margin_start(12)
        .margin_end(12)
        .build();
    let intro = gtk::Label::builder()
        .label(tr(
            "Limpia cachés, historiales y archivos temporales. Solo aparecen las apps instaladas que tienen algo que limpiar, y las que estén abiertas se saltan automáticamente.",
            "Clean caches, histories and temporary files. Only installed apps that have something to clean are listed, and apps that are open are skipped automatically.",
        ))
        .wrap(true)
        .xalign(0.0)
        .build();
    intro.add_css_class("dim-label");
    content.append(&intro);
    content.append(&nothing);

    let mut group_names: Vec<&'static str> = Vec::new();
    let mut groups: Vec<adw::PreferencesGroup> = Vec::new();
    let mut group_of = Vec::new();
    let mut checks = Vec::new();
    let mut labels = Vec::new();
    let mut rows = Vec::new();

    for c in &cleaners {
        let gi = match group_names.iter().position(|g| *g == c.group) {
            Some(i) => i,
            None => {
                let g = adw::PreferencesGroup::builder().title(c.group).visible(false).build();
                content.append(&g);
                group_names.push(c.group);
                groups.push(g);
                groups.len() - 1
            }
        };
        let check = gtk::CheckButton::builder()
            .active(c.default_on)
            .valign(gtk::Align::Center)
            .build();
        let row = adw::ActionRow::builder()
            .title(glib::markup_escape_text(c.name))
            .subtitle(glib::markup_escape_text(c.desc))
            .activatable_widget(&check)
            .visible(false)
            .build();
        row.add_prefix(&check);
        let size = gtk::Label::new(Some("—"));
        size.add_css_class("dim-label");
        row.add_suffix(&size);
        let badge_risk: Risk = c.risk;
        row.add_suffix(&risk_badge(badge_risk));
        groups[gi].add(&row);

        let cui2 = cui.clone();
        check.connect_toggled(move |_| update_summary(&cui2));
        group_of.push(gi);
        checks.push(check);
        labels.push(size);
        rows.push(row);
    }

    {
        let mut s = cui.state.borrow_mut();
        s.sizes = vec![0; cleaners.len()];
        s.busy = vec![false; cleaners.len()];
        s.visible = vec![false; cleaners.len()];
        s.cleaners = cleaners;
        s.checks = checks;
        s.labels = labels;
        s.rows = rows;
        s.group_of = group_of;
        s.groups = groups;
    }

    let clamp = adw::Clamp::builder().maximum_size(760).child(&content).build();
    let scroll = gtk::ScrolledWindow::builder().vexpand(true).child(&clamp).build();

    let analyze_btn = gtk::Button::from_icon_name("view-refresh-symbolic");
    analyze_btn.set_tooltip_text(Some(tr("Analizar de nuevo", "Analyze again")));
    let header = adw::HeaderBar::new();
    header.pack_start(&analyze_btn);

    let bar = gtk::ActionBar::new();
    bar.pack_start(&summary);
    bar.pack_end(&clean_btn);

    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&header);
    toolbar.set_content(Some(&scroll));
    toolbar.add_bottom_bar(&bar);

    {
        let cui2 = cui.clone();
        analyze_btn.connect_clicked(move |_| analyze(&cui2));
    }
    {
        let cui2 = cui.clone();
        clean_btn.connect_clicked(move |_| confirm_clean(&cui2));
    }

    analyze(&cui);
    toolbar.upcast()
}

fn update_summary(cui: &CUi) {
    let s = cui.state.borrow();
    let mut n = 0usize;
    let mut size = 0u64;
    for (i, c) in s.checks.iter().enumerate() {
        let vis = s.visible.get(i).copied().unwrap_or(false);
        let busy = s.busy.get(i).copied().unwrap_or(false);
        if c.is_active() && vis && !busy {
            n += 1;
            size += s.sizes.get(i).copied().unwrap_or(0);
        }
    }
    cui.summary.set_text(&fmt(
        tr("{} seleccionados · {}", "{} selected · {}"),
        &[&n.to_string(), &human_size(size)],
    ));
    cui.clean_btn.set_sensitive(n > 0);
}

fn analyze(cui: &CUi) {
    let cleaners = cui.state.borrow().cleaners.clone();
    cui.summary.set_text(tr("Analizando…", "Analyzing…"));
    let cui = cui.clone();
    glib::spawn_future_local(async move {
        let res: Vec<(u64, bool, bool)> = gio::spawn_blocking(move || {
            let snap = running::snapshot();
            cleaners
                .iter()
                .map(|c| {
                    let a = cleaner::analyze(c);
                    (a.size, cleaner::is_busy(c, &snap), a.visible)
                })
                .collect::<Vec<(u64, bool, bool)>>()
        })
        .await
        .unwrap_or_default();
        {
            let mut s = cui.state.borrow_mut();
            if res.len() == s.cleaners.len() {
                s.sizes = res.iter().map(|r| r.0).collect();
                s.busy = res.iter().map(|r| r.1).collect();
                s.visible = res.iter().map(|r| r.2).collect();
                for (i, (size, busy, vis)) in res.iter().enumerate() {
                    let text = if *busy {
                        tr("En ejecución", "Running").to_string()
                    } else if *size == 0 {
                        "—".to_string()
                    } else {
                        human_size(*size)
                    };
                    s.labels[i].set_text(&text);
                    s.rows[i].set_sensitive(!*busy);
                    s.rows[i].set_visible(*vis);
                }
                // Un grupo solo se muestra si alguno de sus limpiadores es visible.
                for (gi, g) in s.groups.iter().enumerate() {
                    let any = s
                        .group_of
                        .iter()
                        .enumerate()
                        .any(|(i, &go)| go == gi && s.visible[i]);
                    g.set_visible(any);
                }
                cui.nothing.set_visible(!s.visible.iter().any(|v| *v));
            }
        }
        update_summary(&cui);
    });
}

fn selected(cui: &CUi) -> Vec<(Cleaner, u64)> {
    let s = cui.state.borrow();
    let mut out = Vec::new();
    for (i, c) in s.cleaners.iter().enumerate() {
        let vis = s.visible.get(i).copied().unwrap_or(false);
        let busy = s.busy.get(i).copied().unwrap_or(false);
        if s.checks[i].is_active() && vis && !busy {
            out.push((c.clone(), s.sizes.get(i).copied().unwrap_or(0)));
        }
    }
    out
}

fn confirm_clean(cui: &CUi) {
    let sel = selected(cui);
    if sel.is_empty() {
        return;
    }
    let total: u64 = sel.iter().map(|(_, s)| *s).sum();
    let mut body = fmt(
        tr(
            "Se limpiarán {} categorías (unos {}). Los archivos se borran de forma permanente.",
            "{} categories will be cleaned (about {}). Files are deleted permanently.",
        ),
        &[&sel.len().to_string(), &human_size(total)],
    );
    if sel.iter().any(|(c, _)| c.risk != Risk::Safe) {
        body.push_str(tr(
            "\n\nIncluye opciones de revisión (historiales, papelera o comandos de administrador).",
            "\n\nThis includes options that need review (histories, trash or administrator commands).",
        ));
    }
    let dialog = adw::AlertDialog::new(Some(tr("¿Limpiar ahora?", "Clean now?")), Some(&body));
    dialog.add_responses(&[
        ("cancel", tr("Cancelar", "Cancel")),
        ("ok", tr("Limpiar", "Clean")),
    ]);
    dialog.set_response_appearance("ok", adw::ResponseAppearance::Destructive);
    dialog.set_default_response(Some("cancel"));
    dialog.set_close_response("cancel");
    let cui2 = cui.clone();
    dialog.connect_response(None, move |_, resp| {
        if resp == "ok" {
            do_clean(&cui2);
        }
    });
    dialog.present(Some(&cui.window));
}

fn do_clean(cui: &CUi) {
    let sel: Vec<Cleaner> = selected(cui).into_iter().map(|(c, _)| c).collect();
    if sel.is_empty() {
        return;
    }
    let clear_clipboard = sel.iter().any(|c| c.clipboard);
    cui.summary.set_text(tr("Limpiando…", "Cleaning…"));
    cui.clean_btn.set_sensitive(false);

    let cui = cui.clone();
    glib::spawn_future_local(async move {
        let results: Vec<CleanResult> = gio::spawn_blocking(move || {
            let snap = running::snapshot();
            sel.iter().map(|c| cleaner::run_clean(c, &snap)).collect()
        })
        .await
        .unwrap_or_default();

        if clear_clipboard {
            if let Some(display) = gtk::gdk::Display::default() {
                display.clipboard().set_text("");
            }
        }

        let freed: u64 = results.iter().map(|r| r.freed).sum();
        let mut problems: Vec<String> = Vec::new();
        for r in &results {
            if let Some(s) = &r.skipped {
                problems.push(s.clone());
            }
            problems.extend(r.errors.iter().cloned());
        }
        cui.toasts.add_toast(adw::Toast::new(&fmt(
            tr("Liberados {}", "Freed {}"),
            &[&human_size(freed)],
        )));
        if !problems.is_empty() {
            let shown: Vec<String> = problems.iter().take(8).cloned().collect();
            let dialog = adw::AlertDialog::new(
                Some(tr("Algunas cosas no se pudieron limpiar", "Some things could not be cleaned")),
                Some(&shown.join("\n")),
            );
            dialog.add_response("ok", tr("Entendido", "Got it"));
            dialog.present(Some(&cui.window));
        }
        analyze(&cui);
    });
}
