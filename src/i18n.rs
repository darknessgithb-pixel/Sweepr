//! Idioma de la interfaz: español si el sistema está en español, inglés en el resto.
//! Se puede forzar con la variable de entorno SWEEPR_LANG=es|en.

use std::sync::OnceLock;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lang {
    Es,
    En,
}

static LANG: OnceLock<Lang> = OnceLock::new();

fn detect() -> Lang {
    for var in ["SWEEPR_LANG", "LC_ALL", "LC_MESSAGES", "LANGUAGE", "LANG"] {
        if let Ok(v) = std::env::var(var) {
            let v = v.to_lowercase();
            if v.is_empty() || v == "c" || v == "posix" {
                continue;
            }
            return if v.starts_with("es") { Lang::Es } else { Lang::En };
        }
    }
    Lang::En
}

pub fn lang() -> Lang {
    *LANG.get_or_init(detect)
}

/// Devuelve el texto en el idioma activo.
pub fn tr(es: &'static str, en: &'static str) -> &'static str {
    match lang() {
        Lang::Es => es,
        Lang::En => en,
    }
}

/// Sustituye cada `{}` de la plantilla, en orden, por los argumentos.
pub fn fmt(template: &str, args: &[&str]) -> String {
    let mut out = String::new();
    let mut it = args.iter();
    let mut rest = template;
    while let Some(pos) = rest.find("{}") {
        out.push_str(&rest[..pos]);
        if let Some(a) = it.next() {
            out.push_str(a);
        }
        rest = &rest[pos + 2..];
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fmt_replaces_in_order() {
        assert_eq!(fmt("{} y {}", &["a", "b"]), "a y b");
        assert_eq!(fmt("sin args", &[]), "sin args");
    }
}
