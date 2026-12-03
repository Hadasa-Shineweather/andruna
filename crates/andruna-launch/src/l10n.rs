//! User-visible strings, one resource file per language in `res/`.
//!
//! The files are `key = value` lines; `\n` in a value is a line break and
//! lines starting with `#` are comments. The language is the first of the
//! user's Windows languages (the preferred languages list) that Andruna has
//! strings for, as in sysd; English is the fallback for other languages and
//! for keys a translation lacks.

const EN: &str = include_str!("../res/strings.en.txt");
const HE: &str = include_str!("../res/strings.he.txt");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    En,
    He,
}

impl Lang {
    pub fn current() -> Self {
        Self::pick(&crate::sys::preferred_ui_languages())
    }

    /// The first language of `languages` (Windows tags, in the user's
    /// order) that Andruna speaks; English when none is.
    pub fn pick(languages: &[String]) -> Self {
        for l in languages {
            let lang = l.split(['-', '_']).next().unwrap_or("");
            if lang.eq_ignore_ascii_case("he") || lang.eq_ignore_ascii_case("iw") {
                return Self::He;
            }
            if lang.eq_ignore_ascii_case("en") {
                return Self::En;
            }
        }
        Self::En
    }

    pub fn is_rtl(self) -> bool {
        self == Self::He
    }

    fn table(self) -> &'static str {
        match self {
            Self::En => EN,
            Self::He => HE,
        }
    }
}

fn lookup(table: &str, key: &str) -> Option<String> {
    table.lines().find_map(|l| {
        let l = l.trim_start_matches('\u{feff}');
        if l.starts_with('#') {
            return None;
        }
        let (k, v) = l.split_once('=')?;
        (k.trim() == key).then(|| v.trim().replace("\\n", "\n"))
    })
}

/// The string `key` in `lang` with `{name}` placeholders replaced.
pub fn text(lang: Lang, key: &str, args: &[(&str, &str)]) -> String {
    let mut s = lookup(lang.table(), key)
        .or_else(|| lookup(EN, key))
        .unwrap_or_else(|| key.to_string());
    for (name, value) in args {
        s = s.replace(&format!("{{{name}}}"), value);
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(table: &str) -> Vec<String> {
        let mut k: Vec<String> = table
            .lines()
            .filter(|l| !l.starts_with('#') && l.contains('='))
            .map(|l| l.split_once('=').unwrap().0.trim().to_string())
            .collect();
        k.sort();
        k
    }

    #[test]
    fn the_first_supported_language_wins() {
        let l = |v: &[&str]| Lang::pick(&v.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert_eq!(l(&["he", "en-US"]), Lang::He);
        assert_eq!(l(&["en-US", "he"]), Lang::En);
        assert_eq!(l(&["fr-FR", "he-IL"]), Lang::He);
        assert_eq!(l(&["fr-FR"]), Lang::En);
        assert_eq!(l(&[]), Lang::En);
    }

    #[test]
    fn every_language_has_every_key() {
        assert!(!keys(EN).is_empty());
        assert_eq!(keys(EN), keys(HE));
    }

    #[test]
    fn placeholders_are_filled() {
        let t = text(Lang::En, "not_installed", &[("package", "com.example.app")]);
        assert!(t.contains("com.example.app"), "{t}");
        let t = text(Lang::He, "not_installed", &[("package", "com.example.app")]);
        assert!(t.contains("com.example.app"), "{t}");
        assert_eq!(text(Lang::En, "no_such_key", &[]), "no_such_key");
    }
}
