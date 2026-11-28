//! Núcleo de Sweepr: detección de programas, búsqueda de restos, limpieza y borrado seguro.
//! Está separado de la interfaz para poder reutilizarlo (CLI, tests, otros frontends).

pub mod cleaner;
pub mod detect;
pub mod i18n;
pub mod leftovers;
pub mod model;
pub mod remove;
pub mod running;
pub mod safety;
pub mod system;
pub mod update;
pub mod util;
