//! User-visible strings, one resource file per language in `res/`.
//!
//! The files are `key = value` lines; `\n` in a value is a line break and
//! lines starting with `#` are comments. The language is the first of the
//! user's Windows languages (the preferred languages list, the same list
//! Android apps get, see [`crate::locales`]) that Andruna has strings for;
//! English is the fallback for other languages and for keys a translation
//! lacks.

const EN: &str = include_str!("../res/strings.en.txt");
const HE: &str = include_str!("../res/strings.he.txt");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    En,
    He,
}

impl Lang {
    /// The language of Andruna's UI now (read each time, so a change of
    /// the Windows languages shows in the next window).
    pub fn current() -> Self {
        Self::pick(&crate::locales::current())
    }

    /// The first language of `locales` (Android tags, in the user's order)
    /// that Andruna speaks; English when none is.
    pub fn pick(locales: &[String]) -> Self {
        for l in locales {
            match crate::locales::language(l).as_str() {
                "he" => return Self::He,
                "en" => return Self::En,
                _ => {}
            }
        }
        Self::En
    }

    /// The language's tag (`he` or `en`).
    pub fn tag(self) -> &'static str {
        match self {
            Self::En => "en",
            Self::He => "he",
        }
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
        assert_eq!(l(&["he-IL", "en-US"]), Lang::He);
        assert_eq!(l(&["en-US", "he-IL"]), Lang::En);
        assert_eq!(l(&["fr-FR", "he-IL", "en-US"]), Lang::He);
        assert_eq!(l(&["fr-FR", "de-DE"]), Lang::En);
        assert_eq!(l(&["iw"]), Lang::He);
        assert_eq!(l(&[]), Lang::En);
    }

    #[test]
    fn every_language_has_every_key() {
        assert!(!keys(EN).is_empty());
        assert_eq!(keys(EN), keys(HE));
    }

    #[test]
    fn placeholders_are_filled() {
        let t = text(Lang::En, "host_title", &[("package", "com.example.app")]);
        assert!(t.contains("com.example.app"), "{t}");
        let t = text(Lang::He, "host_title", &[("package", "com.example.app")]);
        assert!(t.contains("com.example.app"), "{t}");
        assert_eq!(text(Lang::En, "no_such_key", &[]), "no_such_key");
    }
}
