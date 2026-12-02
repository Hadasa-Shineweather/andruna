//! The view hierarchy of an app's windows as the window service dumps it
//! (`DumpViews`: ViewDebug's DUMP of each window, after a line
//! `#window <left> <top> <main|child> <title>` with the window frame's
//! corner on the display), parsed into the views' places relative to the
//! activity's (main) window, for the app sweep's scripts.
//!
//! A DUMP line is the view's depth in spaces, `class@hash`, then the
//! exported properties as `name=<length>,<value> ` (the value is `length`
//! UTF-16 units long and may hold spaces).

/// One view and where it is in the task window (pixels).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct View {
    pub class: String,
    /// `id/name`, or empty.
    pub id: String,
    pub text: String,
    pub content_description: String,
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub height: f32,
    /// It and every parent are VISIBLE.
    pub visible: bool,
    pub clickable: bool,
    /// It has the focus (in its window).
    pub focused: bool,
    /// The window it is in (index in dump order) and whether that window
    /// is the activity's (main) one.
    pub window: usize,
    pub main_window: bool,
}

impl View {
    pub fn center(&self) -> (f32, f32) {
        (self.left + self.width / 2.0, self.top + self.height / 2.0)
    }
}

/// The properties of one DUMP line after the class.
fn props(rest: &str) -> Vec<(String, String)> {
    let mut out = vec![];
    let chars: Vec<char> = rest.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        while i < chars.len() && chars[i] == ' ' {
            i += 1;
        }
        let ks = i;
        while i < chars.len() && chars[i] != '=' {
            i += 1;
        }
        if i >= chars.len() {
            break;
        }
        let key: String = chars[ks..i].iter().collect();
        i += 1;
        let ls = i;
        while i < chars.len() && chars[i] != ',' {
            i += 1;
        }
        let Ok(len) = chars[ls..i].iter().collect::<String>().parse::<usize>() else {
            break;
        };
        i += 1;
        // UTF-16 length: characters outside the BMP count twice.
        let vs = i;
        let mut units = 0;
        while i < chars.len() && units < len {
            units += chars[i].len_utf16();
            i += 1;
        }
        out.push((key, chars[vs..i].iter().collect()));
    }
    out
}

fn num(v: Option<&String>) -> f32 {
    v.and_then(|s| s.parse::<f32>().ok()).unwrap_or(0.0)
}

/// The class of the marker [`parse`] adds for a window whose dump is not
/// complete.
pub const INCOMPLETE: &str = "#incomplete";

/// Whether every window of the dump is complete.
pub fn complete(views: &[View]) -> bool {
    !views.iter().any(|v| v.class == INCOMPLETE)
}

/// Parses a `DumpViews` answer.
pub fn parse(text: &str) -> Vec<View> {
    let mut out = vec![];
    // Per depth: (absolute left, top, scroll x, y, visible) of the parent.
    let mut stack: Vec<(f32, f32, f32, f32, bool)> = vec![];
    let (mut wl, mut wt, mut main) = (0.0f32, 0.0f32, true);
    let mut window = 0usize;
    let mut seen_window = false;
    // Each window's frame corner and whether it is the main one.
    let mut origins: Vec<(f32, f32, bool)> = vec![];
    for line in text.lines() {
        if let Some(h) = line.strip_prefix("#window ") {
            let mut w = h.split(' ');
            wl = w.next().and_then(|v| v.parse().ok()).unwrap_or(0.0);
            wt = w.next().and_then(|v| v.parse().ok()).unwrap_or(0.0);
            main = w.next() != Some("child");
            origins.push((wl, wt, main));
            if seen_window {
                window += 1;
            }
            seen_window = true;
            stack.clear();
            continue;
        }
        if line == "#incomplete" {
            // The window did not finish its dump (its thread was busy):
            // a marker view without a size, which no step finds.
            out.push(View {
                class: INCOMPLETE.to_string(),
                window,
                main_window: main,
                ..View::default()
            });
            continue;
        }
        if line.starts_with('#') || line.trim().is_empty() {
            continue;
        }
        let depth = line.len() - line.trim_start_matches(' ').len();
        let body = &line[depth..];
        let (class, rest) = body.split_once(' ').unwrap_or((body, ""));
        let class = class.split('@').next().unwrap_or(class).to_string();
        let p: std::collections::HashMap<String, String> = props(rest).into_iter().collect();
        stack.truncate(depth);
        let (pl, pt, psx, psy, pvis) = stack.last().copied().unwrap_or((wl, wt, 0.0, 0.0, true));
        let left = pl + num(p.get("layout:mLeft")) - psx + num(p.get("drawing:getTranslationX()"));
        let top = pt + num(p.get("layout:mTop")) - psy + num(p.get("drawing:getTranslationY()"));
        let visible = pvis && p.get("getVisibility()").is_none_or(|v| v == "VISIBLE");
        let id = p
            .get("mID")
            .cloned()
            .filter(|v| v != "NO_ID")
            .unwrap_or_default();
        out.push(View {
            class,
            id,
            text: p.get("text:mText").cloned().unwrap_or_default(),
            content_description: p
                .get("accessibility:getContentDescription()")
                .cloned()
                .filter(|v| v != "null")
                .unwrap_or_default(),
            left,
            top,
            width: num(p.get("layout:getWidth()")),
            height: num(p.get("layout:getHeight()")),
            visible,
            clickable: p.get("isClickable()").is_some_and(|v| v == "true"),
            focused: p.get("focus:isFocused()").is_some_and(|v| v == "true"),
            window,
            main_window: main,
        });
        stack.push((
            left,
            top,
            num(p.get("scrolling:mScrollX")),
            num(p.get("scrolling:mScrollY")),
            visible,
        ));
    }
    // Relative to the activity's window: subtract its frame's corner.
    if let Some(m) = origins.iter().find(|o| o.2) {
        let (mx, my) = (m.0, m.1);
        for v in &mut out {
            v.left -= mx;
            v.top -= my;
        }
    }
    out
}

/// What a script step looks for.
#[derive(Clone, Copy, Debug)]
pub enum Find<'a> {
    /// A view whose text (or content description) is exactly this.
    Text(&'a str),
    /// A view whose text contains this.
    TextContains(&'a str),
    /// A view with this resource id (`id/name`).
    Id(&'a str),
    /// The focused view, with this resource id.
    Focused(&'a str),
}

/// The topmost (last in window order, then drawing order) visible view of
/// a non-empty size that matches.
pub fn find<'v>(views: &'v [View], f: Find) -> Option<&'v View> {
    views.iter().rev().find(|v| {
        v.visible
            && v.width > 0.0
            && v.height > 0.0
            && match f {
                Find::Text(t) => v.text == t || v.content_description == t,
                Find::TextContains(t) => v.text.contains(t) || v.content_description.contains(t),
                Find::Id(id) => v.id == id,
                Find::Focused(id) => v.focused && v.id == id,
            }
    })
}

/// The size of the activity's window (its root view).
pub fn main_size(views: &[View]) -> Option<(f32, f32)> {
    views
        .iter()
        .find(|v| v.main_window && v.width > 0.0)
        .map(|v| (v.width, v.height))
}

#[cfg(test)]
mod tests {
    use super::*;

    const DUMP: &str = "#window 0 0 main a/a.Main\n\
com.android.internal.policy.DecorView@1 layout:mLeft=1,0 layout:mTop=1,0 layout:getWidth()=4,1000 layout:getHeight()=3,800 getVisibility()=7,VISIBLE mID=5,NO_ID\n \
android.widget.LinearLayout@2 layout:mLeft=2,10 layout:mTop=2,20 layout:getWidth()=3,900 layout:getHeight()=3,700 scrolling:mScrollY=2,50 getVisibility()=7,VISIBLE mID=7,id/list\n  \
android.widget.Button@3 layout:mLeft=1,5 layout:mTop=3,100 layout:getWidth()=3,200 layout:getHeight()=2,80 getVisibility()=7,VISIBLE text:mText=7,Save as mID=7,id/save isClickable()=4,true\n  \
android.widget.TextView@4 layout:mLeft=1,0 layout:mTop=1,0 layout:getWidth()=2,10 layout:getHeight()=2,10 getVisibility()=4,GONE text:mText=4,Gone\n\
#window 100 200 child dialog\n\
android.widget.FrameLayout@5 layout:mLeft=1,0 layout:mTop=1,0 layout:getWidth()=3,400 layout:getHeight()=3,300 getVisibility()=7,VISIBLE\n \
android.widget.Button@6 layout:mLeft=2,10 layout:mTop=2,10 layout:getWidth()=2,50 layout:getHeight()=2,40 getVisibility()=7,VISIBLE text:mText=2,OK\n";

    #[test]
    fn positions_follow_parents_scrolling_and_windows() {
        let v = parse(DUMP);
        assert_eq!(v.len(), 6);
        let save = find(&v, Find::Text("Save as")).unwrap();
        // 0 + 10 + 5 across, 0 + 20 + 100 - 50 (the list scrolled) down.
        assert_eq!((save.left, save.top), (15.0, 70.0));
        assert_eq!(save.id, "id/save");
        assert!(save.clickable && save.main_window);
        assert!(
            find(&v, Find::Text("Gone")).is_none(),
            "GONE views are not found"
        );
        let ok = find(&v, Find::Text("OK")).unwrap();
        assert_eq!(ok.center(), (135.0, 230.0));
        assert!(!ok.main_window);
        assert_eq!(main_size(&v), Some((1000.0, 800.0)));
        assert!(find(&v, Find::Id("id/list")).is_some());
        assert!(find(&v, Find::TextContains("ave")).is_some());
    }

    #[test]
    fn values_hold_spaces_and_wide_characters() {
        let p = props("a=3,x y b=2,\u{1F600} c=1,z");
        assert_eq!(
            p,
            vec![
                ("a".to_string(), "x y".to_string()),
                ("b".to_string(), "\u{1F600}".to_string()),
                ("c".to_string(), "z".to_string()),
            ]
        );
    }
}
