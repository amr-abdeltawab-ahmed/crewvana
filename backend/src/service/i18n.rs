use std::{collections::HashMap, sync::LazyLock};

use crate::model::Locale;

type Texts = HashMap<String, String>;

fn load(json: &str) -> Texts {
    serde_json::from_str(json).expect("locale file")
}

static EN: LazyLock<Texts> = LazyLock::new(|| load(include_str!("../../locales/en.json")));
static AR: LazyLock<Texts> = LazyLock::new(|| load(include_str!("../../locales/ar.json")));

/// English is the fallback; an unknown key is returned as it is.
pub fn t(locale: Locale, key: &str) -> &str {
    let own = match locale {
        Locale::En => None,
        Locale::Ar => AR.get(key),
    };
    own.or_else(|| EN.get(key)).map_or(key, String::as_str)
}

/// The first language of `Accept-Language` decides.
pub fn from_header(value: Option<&str>) -> Locale {
    match value {
        Some(value) if value.trim_start().starts_with("ar") => Locale::Ar,
        _ => Locale::En,
    }
}
