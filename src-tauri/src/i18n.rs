//! Język komunikatów backendu (ustawiany przez interfejs: "pl" lub "en").

use std::sync::atomic::{AtomicBool, Ordering};

static ENGLISH: AtomicBool = AtomicBool::new(false);

pub fn set_language(lang: &str) {
    ENGLISH.store(lang == "en", Ordering::Relaxed);
}

pub fn is_en() -> bool {
    ENGLISH.load(Ordering::Relaxed)
}

/// `tr!("tekst po polsku {x}", "English text {x}")` – zwraca String w bieżącym języku.
#[macro_export]
macro_rules! tr {
    ($pl:literal, $en:literal) => {
        if $crate::i18n::is_en() { format!($en) } else { format!($pl) }
    };
}
