//! The app sweep's per-app scripts (`--stage use`): one real task in each
//! app, done through the app's own window (touches through the compositor,
//! keys and text through the window's input) and checked by what the app
//! shows (its view hierarchy, `DumpViews`) or by its window's pixels.
//!
//! Views are found by text, content description or resource id, never by
//! fixed coordinates, except in apps that draw everything themselves (a
//! game board on a canvas), where a place in the window is given as a
//! fraction of its size.

use crate::app_views::Find;

/// One step of a script.
#[derive(Clone, Copy, Debug)]
pub enum Act {
    /// Tap the middle of a view; the step fails when it is not shown.
    Tap(Find<'static>),
    /// Tap a view when it is shown (a first-run dialog), else go on.
    TapIf(Find<'static>),
    /// Tap a place given as fractions of the activity window's size.
    TapAt(f32, f32),
    /// A stroke from one place to another (fractions of the window).
    Swipe(f32, f32, f32, f32),
    /// Text as typed on a keyboard (into the focused field).
    Type(&'static str),
    /// Answers the app's document picker with a picture the harness makes
    /// (a black square and bar on white), as the manager does when the
    /// user picks a file.
    PickImage,
    /// Answers the app's permission dialog with "Allow", as the user does
    /// in the manager; the group must be the one given (for all files
    /// access, the permission itself, ADR 0146).
    AllowPermission(&'static str),
    /// A key: Windows virtual-key code and scan code.
    Key(u16, u16),
    /// Ctrl together with a key (virtual-key code, scan code).
    Ctrl(u16, u16),
    /// Wait (milliseconds).
    Wait(u64),
    /// Remember the window's pixels for [`Act::ExpectChanged`].
    Snapshot,
    /// A view matching this is shown (waits up to the given milliseconds).
    Expect(Find<'static>, u64),
    /// The view matching the first is not shown any more.
    ExpectGone(Find<'static>, u64),
    /// The window's pixels differ from the last [`Act::Snapshot`].
    ExpectChanged,
}

use Act::*;
use Find::*;

pub const VK_RETURN: (u16, u16) = (0x0D, 0x1C);
pub const VK_ESCAPE: (u16, u16) = (0x1B, 0x01);
pub const VK_A: (u16, u16) = (0x41, 0x1E);
pub const VK_S: (u16, u16) = (0x53, 0x1F);
pub const VK_TAB: (u16, u16) = (0x09, 0x0F);
pub const VK_BACK: (u16, u16) = (0x08, 0x0E);
/// End is an extended key (scan code `0xE04F`).
pub const VK_END: (u16, u16) = (0x23, 0xE04F);

/// The task and the script of a package, or None when it has none.
pub fn script(package: &str) -> Option<(&'static str, &'static [Act])> {
    Some(match package {
        "org.billthefarmer.editor" => (
            "type text and save the file",
            &[
                // Editor explains all files access at its first start; its
                // button opens the settings, which the user allows in
                // sysd's dialog (ADR 0146 amendment).
                Expect(Text("Access all files"), 5000),
                Tap(Id("id/button1")),
                AllowPermission("android.permission.MANAGE_EXTERNAL_STORAGE"),
                Wait(1500),
                Tap(Id("id/text")),
                // Digits and spaces: the same keys type them on every
                // layout (the desktop's layout applies; Latin letters are
                // not on the Hebrew one, and Editor takes no committed text).
                Type("2026 12 02"),
                Expect(TextContains("2026 12 02"), 3000),
                // Unsaved changes show the Save action; once saved, New file.
                Expect(Id("id/save"), 2000),
                Ctrl(VK_S.0, VK_S.1),
                // With all files access a new file is saved in shared
                // storage under a name the user gives. The proposed
                // `Documents/Untitled.txt` is Editor's placeholder for a
                // new file: Editor itself asks again while it is kept (the
                // same on a phone).
                Expect(Text("Choose a file name"), 3000),
                Tap(Id("id/button1")),
                Wait(1000),
                Expect(Text("Documents/Untitled.txt"), 3000),
                // The user names it in the standard Documents directory:
                // the placeholder's file name is erased with keys that are
                // the same on every layout, and digits typed in its place
                // (/sdcard/Documents/2026).
                Tap(Id("id/pathText")),
                Key(VK_END.0, VK_END.1),
                Key(VK_BACK.0, VK_BACK.1),
                Key(VK_BACK.0, VK_BACK.1),
                Key(VK_BACK.0, VK_BACK.1),
                Key(VK_BACK.0, VK_BACK.1),
                Key(VK_BACK.0, VK_BACK.1),
                Key(VK_BACK.0, VK_BACK.1),
                Key(VK_BACK.0, VK_BACK.1),
                Key(VK_BACK.0, VK_BACK.1),
                Key(VK_BACK.0, VK_BACK.1),
                Key(VK_BACK.0, VK_BACK.1),
                Key(VK_BACK.0, VK_BACK.1),
                Key(VK_BACK.0, VK_BACK.1),
                Type("2026"),
                Expect(Text("Documents/2026"), 2000),
                Tap(Id("id/button1")),
                Wait(2000),
                ExpectGone(Id("id/save"), 5000),
                Expect(Id("id/newFile"), 1000),
            ],
        ),
        "com.omgodse.notally" => (
            "create a note",
            &[
                Tap(Text("Take note")),
                Wait(1500),
                // Digits and spaces: keys on every layout (letters missing
                // from the desktop's layout go as committed text, which can
                // arrive before keys typed earlier).
                Type("2026 12 02"),
                Expect(TextContains("2026 12 02"), 3000),
                Key(VK_ESCAPE.0, VK_ESCAPE.1),
                Wait(1500),
                Expect(TextContains("2026 12 02"), 3000),
            ],
        ),
        "org.woheller69.arity" => (
            "compute 2+3 and read 5",
            &[
                TapIf(Text("OK")),
                Wait(500),
                Tap(Id("id/input")),
                // The field starts with an example expression.
                Ctrl(VK_A.0, VK_A.1),
                Type("2+3"),
                Key(VK_RETURN.0, VK_RETURN.1),
                Expect(Text("5"), 3000),
                // The expression went to the history.
                Expect(Text("2+3"), 1000),
            ],
        ),
        "com.bytehamster.flowitgame" => (
            "start a level",
            &[Snapshot, TapAt(0.5, 0.45), Wait(1500), ExpectChanged],
        ),
        "org.secuso.privacyfriendly2048" => (
            "a swipe moves the tiles",
            &[
                // A fresh install starts with the tutorial.
                TapIf(Id("id/btn_skip")),
                Wait(1500),
                Tap(Text("Start New Game")),
                // The game replaces the menu (whose board previews also move
                // on a swipe).
                ExpectGone(Text("Start New Game"), 5000),
                Wait(1500),
                Snapshot,
                Swipe(0.8, 0.55, 0.2, 0.55),
                Wait(800),
                Swipe(0.5, 0.35, 0.5, 0.75),
                Wait(800),
                ExpectChanged,
            ],
        ),
        "se.constructions.andraw" => (
            "pick an image to trace and see it",
            &[
                // The image comes through the document picker, which the
                // harness answers as the manager does.
                Snapshot,
                Tap(Text("Pick image")),
                PickImage,
                Wait(2500),
                ExpectChanged,
            ],
        ),
        "org.catrobat.paintroid" => (
            "draw a stroke and see it",
            &[
                Snapshot,
                Swipe(0.2, 0.4, 0.8, 0.45),
                Wait(800),
                ExpectChanged,
            ],
        ),
        "de.szalkowski.activitylauncher" => (
            "open the list of a package's activities",
            &[
                TapIf(Text("OK")),
                // The package list (every installed app; the sweep installs
                // one at a time): its own row, then its activities (class
                // names relative to the package).
                Expect(Text("Activity Launcher"), 10000),
                Snapshot,
                Tap(Text("Activity Launcher")),
                Expect(Text("Activities"), 5000),
                Expect(Text(".MainActivity"), 3000),
                Wait(1500),
                ExpectChanged,
            ],
        ),
        "com.github.muellerma.coffee" => (
            "toggle Coffee on",
            &[
                Expect(Text("Turned off"), 2000),
                Tap(Text("Toggle Coffee")),
                ExpectGone(Text("Turned off"), 3000),
            ],
        ),
        "org.billthefarmer.diary" => (
            "write today's entry and see it formatted",
            &[
                // The entry shows formatted in a WebView; the Edit button
                // switches to the text.
                Snapshot,
                Tap(Id("id/edit")),
                Expect(Id("id/text"), 3000),
                Tap(Id("id/text")),
                Ctrl(VK_A.0, VK_A.1),
                Type("# 2026"),
                Expect(Text("# 2026"), 3000),
                // Accept: the WebView shows the entry as a heading in place
                // of the help page.
                Tap(Id("id/accept")),
                ExpectGone(Id("id/text"), 3000),
                Wait(2000),
                ExpectChanged,
            ],
        ),
        "be.digitalia.fosdem" => (
            "load the schedule and open a list item",
            &[
                Tap(Text("Update sessions database")),
                ExpectGone(Text("No data available."), 30000),
                Snapshot,
                TapAt(0.5, 0.2),
                Wait(1500),
                ExpectChanged,
            ],
        ),
        "org.billthefarmer.currency" => (
            "convert 2 euros",
            &[
                Expect(Text("1.000"), 2000),
                // The amount field lies under the action bar (the app targets
                // API 35, edge to edge, and does not apply the insets), so it
                // cannot be tapped. A tap on the date line gives the window
                // the focus, and Tab moves it to the field, as with a keyboard.
                Tap(Id("id/date")),
                // The first Tab only leaves touch mode, as on Android; then
                // the focus goes flag, name, symbol, amount.
                Key(VK_TAB.0, VK_TAB.1),
                Key(VK_TAB.0, VK_TAB.1),
                Key(VK_TAB.0, VK_TAB.1),
                Key(VK_TAB.0, VK_TAB.1),
                Expect(Focused("id/edit"), 1000),
                Snapshot,
                Ctrl(VK_A.0, VK_A.1),
                Type("2"),
                // The converted values follow (the rates are the app's
                // download of the day; the pictures show the list change).
                Expect(Text("2"), 3000),
                Wait(1000),
                ExpectChanged,
            ],
        ),
        "omegacentauri.mobi.simplestopwatch" => (
            "start and stop the stopwatch",
            &[
                Key(VK_ESCAPE.0, VK_ESCAPE.1),
                Wait(800),
                Tap(Text("Start")),
                Wait(1500),
                Expect(Text("Stop"), 2000),
                Tap(Text("Stop")),
                // Stopped: the button continues, the other one resets.
                Expect(Text("Continue"), 2000),
                Expect(Text("Reset"), 1000),
            ],
        ),
        "org.quicksc0p3r.simplecounter" => (
            "create a counter",
            &[
                // A Compose app: no views in the dump, so places come from
                // its pictures and the result is checked in them.
                Snapshot,
                TapAt(0.89, 0.95),
                Wait(1500),
                // The sheet's name field, then Create.
                TapAt(0.5, 0.693),
                Type("2026"),
                Wait(500),
                TapAt(0.86, 0.968),
                Wait(2000),
                ExpectChanged,
            ],
        ),
        "org.secuso.privacyfriendlytodolist" => (
            "add a task",
            &[
                TapIf(Id("id/btn_skip")),
                Wait(2000),
                Expect(Text("No tasks available"), 3000),
                Tap(Id("id/fab_new_task")),
                Tap(Id("id/et_task_name")),
                Type("2026 12 02"),
                Expect(Text("2026 12 02"), 3000),
                Tap(Id("id/bt_process_task_ok")),
                // The task is in the list.
                ExpectGone(Id("id/bt_process_task_ok"), 3000),
                ExpectGone(Text("No tasks available"), 3000),
                Expect(Text("2026 12 02"), 3000),
            ],
        ),
        "com.best.deskclock" => (
            "start the stopwatch",
            &[
                // The first-launch page (its buttons below the fold) and a
                // notice dialog.
                Swipe(0.5, 0.8, 0.5, 0.2),
                Wait(800),
                TapIf(Text("Later")),
                Wait(1500),
                TapIf(Text("OK")),
                Wait(1500),
                Tap(Text("Stopwatch")),
                Expect(Text("Start"), 3000),
                Snapshot,
                Tap(Text("Start")),
                Expect(Text("Pause"), 3000),
                Wait(1500),
                // The time moved.
                ExpectChanged,
            ],
        ),
        "org.secuso.privacyfriendlynotes" => (
            "write a text note",
            &[
                TapIf(Id("id/btn_skip")),
                Wait(2000),
                Tap(Id("id/fab")),
                Tap(Text("New text")),
                Tap(Id("id/etName")),
                Type("2026"),
                Tap(Id("id/etContent")),
                Type("12 02"),
                Expect(Text("12 02"), 3000),
                Tap(Id("id/action_save")),
                // The note is in the list below the editor.
                Expect(Id("id/text_view_title"), 5000),
                Expect(Id("id/text_view_description"), 1000),
                Expect(TextContains("12 02"), 1000),
            ],
        ),
        "net.gsantner.markor" => (
            "create a file, type and save it",
            &[
                // The intro, then the changelog dialog.
                TapIf(Id("id/next")),
                Wait(500),
                TapIf(Id("id/next")),
                Wait(500),
                TapIf(Id("id/next")),
                Wait(500),
                TapIf(Id("id/next")),
                Wait(500),
                TapIf(Id("id/done")),
                Wait(3000),
                // Markor asks for storage access; OK opens all files
                // access settings, which the user allows in sysd's dialog
                // (ADR 0146 amendment).
                Expect(TextContains("Storage permission"), 5000),
                Tap(Text("OK")),
                AllowPermission("android.permission.MANAGE_EXTERNAL_STORAGE"),
                Wait(1500),
                TapIf(Text("OK")),
                Wait(1500),
                Tap(Id("id/fab_add_new_item")),
                Tap(Id("id/new_file_dialog__name")),
                Type("2026"),
                Tap(Text("OK")),
                Wait(2500),
                // The editor of the new file.
                Tap(Id("id/document__fragment__edit__highlighting_editor")),
                Type("12 02"),
                Expect(TextContains("12 02"), 3000),
                Ctrl(VK_S.0, VK_S.1),
                Wait(1000),
                Key(VK_ESCAPE.0, VK_ESCAPE.1),
                Wait(2000),
                // The file in the notebook's list.
                Expect(Text("2026.md"), 5000),
            ],
        ),
        "org.isoron.uhabits" => (
            "create a habit",
            &[
                TapIf(Id("id/skip")),
                Wait(4000),
                Expect(Text("You have no active habits"), 3000),
                Tap(Id("id/actionCreateHabit")),
                Tap(Text("Yes or No")),
                Tap(Id("id/nameInput")),
                Type("2026"),
                Tap(Id("id/buttonSave")),
                // The habit in the list.
                ExpectGone(Id("id/nameInput"), 5000),
                Expect(Text("2026"), 15000),
                ExpectGone(Text("You have no active habits"), 1000),
            ],
        ),
        "com.rama.teyin" => (
            "open a folder",
            &[
                // Teyin opens all files access settings at its first
                // start; the user allows it in sysd's dialog (ADR 0146).
                AllowPermission("android.permission.MANAGE_EXTERNAL_STORAGE"),
                // Shared storage holds the standard folders.
                Expect(Text("Download"), 5000),
                Tap(Text("Download")),
                Expect(Text("Download"), 3000),
                ExpectGone(Text("Storage"), 3000),
            ],
        ),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The apps with scripts: the first sweep's and some of the wide
    /// sweep's (ADR 0125).
    const SCRIPTED: [&str; 20] = [
        "net.gsantner.markor",
        "org.isoron.uhabits",
        "org.billthefarmer.diary",
        "se.constructions.andraw",
        "org.quicksc0p3r.simplecounter",
        "org.secuso.privacyfriendlytodolist",
        "com.best.deskclock",
        "org.secuso.privacyfriendlynotes",
        "org.billthefarmer.editor",
        "com.omgodse.notally",
        "org.woheller69.arity",
        "com.bytehamster.flowitgame",
        "org.secuso.privacyfriendly2048",
        "org.catrobat.paintroid",
        "de.szalkowski.activitylauncher",
        "com.github.muellerma.coffee",
        "be.digitalia.fosdem",
        "org.billthefarmer.currency",
        "omegacentauri.mobi.simplestopwatch",
        "com.rama.teyin",
    ];

    #[test]
    fn the_first_sweep_apps_have_scripts_of_listed_apps() {
        let m = crate::app_sweep::Manifest::load(
            &crate::util::repo_root().join(crate::app_sweep::APPS_FILE),
        )
        .unwrap();
        for p in SCRIPTED {
            assert!(
                m.apps.iter().any(|a| a.package == p),
                "{p} is not in the list"
            );
            assert!(script(p).is_some(), "{p} has no script");
        }
        // No script for an app that is not in the list.
        for a in &m.apps {
            if script(&a.package).is_some() {
                assert!(
                    SCRIPTED.contains(&a.package.as_str()),
                    "{} is not in SCRIPTED",
                    a.package
                );
            }
        }
    }
}
