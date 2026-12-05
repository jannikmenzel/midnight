pub use mid_core::i18n::{is_de, set_language};
pub(crate) use mid_core::tr;

pub fn pick(en: &'static str, de: &'static str) -> &'static str {
    if is_de() {
        de
    } else {
        en
    }
}

pub fn fmt_date(iso_date: &str) -> String {
    match crate::util::parse_date(iso_date) {
        Some(d) if is_de() => d.format("%d.%m.%Y").to_string(),
        Some(d) => d.format("%d/%m/%Y").to_string(),
        None => iso_date.to_string(),
    }
}
