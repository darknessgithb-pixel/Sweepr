mod clean_ui;
mod ui;
mod update_ui;

use adw::prelude::*;

fn main() -> gtk::glib::ExitCode {
    // `sweepr --version` se usa también para comprobar las actualizaciones descargadas.
    if std::env::args().any(|a| a == "--version" || a == "-V") {
        println!("sweepr {}", sweepr::update::current_version());
        return gtk::glib::ExitCode::SUCCESS;
    }
    let app = adw::Application::builder()
        .application_id("io.github.darknessgithb_pixel.Sweepr")
        .build();
    app.connect_activate(ui::build);
    app.run()
}
