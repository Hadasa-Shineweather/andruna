//! The Windows clipboard's `HTML Format` (CF_HTML): a header of byte
//! offsets in front of UTF-8 markup, with the copied fragment between
//! `<!--StartFragment-->` and `<!--EndFragment-->`. Android's
//! `ClipData.Item.getHtmlText` is the fragment.

const START: &str = "<!--StartFragment-->";
const END: &str = "<!--EndFragment-->";

/// CF_HTML bytes for an HTML fragment (no terminating NUL).
pub fn encode(fragment: &str) -> Vec<u8> {
    let prefix = "<html><body>\r\n";
    let suffix = "\r\n</body></html>";
    // Every offset is written with 10 digits, so the header's length is
    // known before the offsets are.
    let header_len = format!(
        "Version:0.9\r\nStartHTML:{0:010}\r\nEndHTML:{0:010}\r\nStartFragment:{0:010}\r\nEndFragment:{0:010}\r\n",
        0
    )
    .len();
    let start_html = header_len;
    let start_fragment = start_html + prefix.len() + START.len();
    let end_fragment = start_fragment + fragment.len();
    let end_html = end_fragment + END.len() + suffix.len();
    let mut s = format!(
        "Version:0.9\r\nStartHTML:{start_html:010}\r\nEndHTML:{end_html:010}\r\nStartFragment:{start_fragment:010}\r\nEndFragment:{end_fragment:010}\r\n"
    );
    s.push_str(prefix);
    s.push_str(START);
    s.push_str(fragment);
    s.push_str(END);
    s.push_str(suffix);
    s.into_bytes()
}

fn offset(header: &str, key: &str) -> Option<usize> {
    header
        .lines()
        .find_map(|l| {
            let (k, v) = l.split_once(':')?;
            (k.trim() == key).then(|| v.trim().parse::<i64>().ok())?
        })
        .and_then(|v| usize::try_from(v).ok())
}

/// The fragment of CF_HTML bytes (up to a NUL), or the whole document
/// when the offsets are missing or wrong, as browsers and Office write
/// it. `None` when there is no markup.
pub fn decode(bytes: &[u8]) -> Option<String> {
    let bytes = match bytes.iter().position(|b| *b == 0) {
        Some(n) => &bytes[..n],
        None => bytes,
    };
    // The header is ASCII up to the first `<`.
    let head_end = bytes.iter().position(|b| *b == b'<').unwrap_or(bytes.len());
    let header = String::from_utf8_lossy(&bytes[..head_end]);
    let slice = |a: Option<usize>, b: Option<usize>| match (a, b) {
        (Some(a), Some(b)) if a <= b && b <= bytes.len() => Some(&bytes[a..b]),
        _ => None,
    };
    let fragment = slice(
        offset(&header, "StartFragment"),
        offset(&header, "EndFragment"),
    )
    .or_else(|| {
        // Offsets missing: the markers.
        let s = String::from_utf8_lossy(bytes);
        let a = s.find(START)? + START.len();
        let b = s[a..].find(END)? + a;
        Some(&bytes[a..b])
    })
    .or_else(|| slice(offset(&header, "StartHTML"), offset(&header, "EndHTML")))
    .unwrap_or(&bytes[head_end..]);
    let s = String::from_utf8_lossy(fragment).into_owned();
    (!s.trim().is_empty()).then_some(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_with_hebrew() {
        let f =
            "<p dir=\"rtl\">\u{5e9}\u{5dc}\u{5d5}\u{5dd} <b>\u{5e2}\u{5d5}\u{5dc}\u{5dd}</b></p>";
        let b = encode(f);
        let s = String::from_utf8(b.clone()).unwrap();
        // The offsets point at the fragment, in bytes.
        let a = offset(&s, "StartFragment").unwrap();
        let e = offset(&s, "EndFragment").unwrap();
        assert_eq!(&b[a..e], f.as_bytes());
        assert_eq!(offset(&s, "EndHTML").unwrap(), b.len());
        assert_eq!(decode(&b).as_deref(), Some(f));
    }

    #[test]
    fn what_other_programs_write() {
        // A browser's header with SourceURL and a NUL at the end.
        let body = "<html><body><!--StartFragment--><a href=\"x\">link</a><!--EndFragment--></body></html>";
        let hdr = "Version:1.0\r\nStartHTML:-1\r\nEndHTML:-1\r\nSourceURL:https://example.org/\r\n";
        let mut b = format!("{hdr}{body}").into_bytes();
        b.push(0);
        b.push(b'x');
        assert_eq!(decode(&b).as_deref(), Some("<a href=\"x\">link</a>"));
        // Offsets past the end fall back to the markers, then the markup.
        let b = b"StartFragment:5\r\nEndFragment:99999\r\n<i>x</i>".to_vec();
        assert_eq!(decode(&b).as_deref(), Some("<i>x</i>"));
        assert_eq!(decode(b"Version:0.9\r\n"), None);
    }
}
