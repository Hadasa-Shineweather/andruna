//! MIME types and file name extensions, for the picker's filter and the
//! documents' `COLUMN_MIME_TYPE` (as Android's `MimeTypeMap` for the
//! common types).

/// Extension (lower case, no dot) and MIME type.
const TABLE: &[(&str, &str)] = &[
    ("txt", "text/plain"),
    ("text", "text/plain"),
    ("log", "text/plain"),
    ("md", "text/markdown"),
    ("csv", "text/csv"),
    ("tsv", "text/tab-separated-values"),
    ("htm", "text/html"),
    ("html", "text/html"),
    ("xml", "text/xml"),
    ("css", "text/css"),
    ("ics", "text/calendar"),
    ("vcf", "text/x-vcard"),
    ("rtf", "application/rtf"),
    ("json", "application/json"),
    ("js", "application/javascript"),
    ("pdf", "application/pdf"),
    ("zip", "application/zip"),
    ("gz", "application/gzip"),
    ("7z", "application/x-7z-compressed"),
    ("apk", "application/vnd.android.package-archive"),
    ("epub", "application/epub+zip"),
    ("doc", "application/msword"),
    (
        "docx",
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
    ),
    ("xls", "application/vnd.ms-excel"),
    (
        "xlsx",
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
    ),
    ("ppt", "application/vnd.ms-powerpoint"),
    (
        "pptx",
        "application/vnd.openxmlformats-officedocument.presentationml.presentation",
    ),
    ("odt", "application/vnd.oasis.opendocument.text"),
    ("ods", "application/vnd.oasis.opendocument.spreadsheet"),
    ("png", "image/png"),
    ("jpg", "image/jpeg"),
    ("jpeg", "image/jpeg"),
    ("gif", "image/gif"),
    ("webp", "image/webp"),
    ("bmp", "image/bmp"),
    ("heic", "image/heic"),
    ("heif", "image/heif"),
    ("avif", "image/avif"),
    ("svg", "image/svg+xml"),
    ("ico", "image/x-icon"),
    ("tif", "image/tiff"),
    ("tiff", "image/tiff"),
    ("mp3", "audio/mpeg"),
    ("m4a", "audio/mp4"),
    ("aac", "audio/aac"),
    ("ogg", "audio/ogg"),
    ("oga", "audio/ogg"),
    ("opus", "audio/opus"),
    ("flac", "audio/flac"),
    ("wav", "audio/x-wav"),
    ("mid", "audio/midi"),
    ("mp4", "video/mp4"),
    ("m4v", "video/mp4"),
    ("webm", "video/webm"),
    ("mkv", "video/x-matroska"),
    ("mov", "video/quicktime"),
    ("avi", "video/x-msvideo"),
    ("3gp", "video/3gpp"),
    ("ttf", "font/ttf"),
    ("otf", "font/otf"),
];

/// The type of a file without a known extension.
pub const OCTET_STREAM: &str = "application/octet-stream";

/// The MIME type of a file name, by its extension.
pub fn for_name(name: &str) -> &'static str {
    let Some((_, ext)) = name.rsplit_once('.') else {
        return OCTET_STREAM;
    };
    let ext = ext.to_ascii_lowercase();
    TABLE
        .iter()
        .find(|(e, _)| *e == ext)
        .map_or(OCTET_STREAM, |(_, m)| m)
}

/// The preferred extension of a MIME type (the first in the table).
pub fn extension_for(mime: &str) -> Option<&'static str> {
    let mime = mime.to_ascii_lowercase();
    TABLE.iter().find(|(_, m)| *m == mime).map(|(e, _)| *e)
}

/// Whether `mime` matches the filter `pattern` (`*/*`, `image/*`,
/// `text/plain`), as `ClipDescription.compareMimeTypes`.
pub fn matches(pattern: &str, mime: &str) -> bool {
    let pattern = pattern.to_ascii_lowercase();
    let mime = mime.to_ascii_lowercase();
    if pattern == "*/*" || pattern == "*" || pattern.is_empty() {
        return true;
    }
    match pattern.strip_suffix("/*") {
        Some(top) => mime.split('/').next() == Some(top),
        None => pattern == mime,
    }
}

/// The Windows filter patterns (`*.png`) for MIME filters. Empty: all
/// files (a filter of `*/*`, none at all, or a type without known
/// extensions, which the picker cannot narrow honestly).
pub fn patterns(filters: &[String]) -> Vec<String> {
    if filters.is_empty() || filters.iter().any(|f| matches(f, "")) {
        return Vec::new();
    }
    let mut out: Vec<String> = Vec::new();
    for f in filters {
        let mut found = false;
        for (e, m) in TABLE {
            if matches(f, m) {
                found = true;
                let p = format!("*.{e}");
                if !out.contains(&p) {
                    out.push(p);
                }
            }
        }
        if !found {
            return Vec::new();
        }
    }
    out
}

/// Whether a picked file `name` satisfies the app's filters.
pub fn accepted(filters: &[String], name: &str) -> bool {
    if patterns(filters).is_empty() {
        return true;
    }
    let m = for_name(name);
    filters.iter().any(|f| matches(f, m))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(s: &[&str]) -> Vec<String> {
        s.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn names_and_types() {
        assert_eq!(for_name("a.PNG"), "image/png");
        assert_eq!(
            for_name("\u{5ea}\u{5de}\u{5d5}\u{5e0}\u{5d4}.jpeg"),
            "image/jpeg"
        );
        assert_eq!(for_name("README"), OCTET_STREAM);
        assert_eq!(for_name("x.unknownext"), OCTET_STREAM);
        assert_eq!(extension_for("image/jpeg"), Some("jpg"));
        assert_eq!(extension_for("application/x-nothing"), None);
    }

    #[test]
    fn filters() {
        assert!(matches("image/*", "image/png"));
        assert!(!matches("image/*", "video/mp4"));
        assert!(matches("*/*", "x/y"));
        assert!(matches("TEXT/plain", "text/plain"));
        assert_eq!(patterns(&v(&["*/*"])), Vec::<String>::new());
        assert_eq!(patterns(&[]), Vec::<String>::new());
        assert_eq!(patterns(&v(&["application/pdf"])), v(&["*.pdf"]));
        let img = patterns(&v(&["image/*", "application/pdf"]));
        assert!(img.contains(&"*.png".to_string()) && img.contains(&"*.pdf".to_string()));
        assert!(!img.contains(&"*.txt".to_string()));
        // A type without extensions cannot be narrowed: all files.
        assert_eq!(
            patterns(&v(&["application/x-custom", "image/png"])),
            Vec::<String>::new()
        );
        assert!(accepted(&v(&["image/*"]), "a.webp"));
        assert!(!accepted(&v(&["image/*"]), "a.txt"));
        assert!(accepted(&v(&["application/x-custom"]), "a.txt"));
    }
}
