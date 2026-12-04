//! `cargo xtask drive`: the background driver's command line (ADR 0164).
//! It talks to a sysd started with `--drive` (or `ANDRUNA_DRIVE=1`) over
//! the driver's pipe; see `andruna_sysd::drive` for the commands.

use crate::util::{Error, Result};

pub const USAGE: &str = "\
  drive [--instance <name>] <command> [arguments]
        The background driver (ADR 0164): see and use an app's task window
        while it stays in the background, covered, minimized or on another
        virtual desktop, without moving the cursor or changing the
        foreground window. Needs a sysd started with --drive or
        ANDRUNA_DRIVE=1 (instance default `default`). Commands:
          list
          screenshot <package> <out.png>
          tap <package> <x> <y> [--hold-ms=N]
          long-press <package> <x> <y>
          swipe|drag <package> <x1> <y1> <x2> <y2> [--ms=N]
          pinch <package> <cx> <cy> <from> <to> [--ms=N]
          click <package> <x> <y> [--right]
          scroll <package> <x> <y> <dy> [<dx>]
          key <package> <KEY>[+<KEY>...]   (BACK, ENTER, CTRL+A, KEYCODE_TAB, 61)
          text <package> <text>            (committed to the focused editor)
          focus <package> [off]
          wait-idle <package> [--timeout-ms=N]
          dump-ui <package>
        Coordinates are the window's client pixels, as in the screenshot;
        --dp takes the app's density-independent pixels, --app the app
        window's pixels.
";

#[cfg(windows)]
pub fn command(args: &[String]) -> Result<()> {
    use std::time::Duration;

    use andruna_ipc::Endpoint;
    use andruna_ipc::drive::{Client, decode_image};

    let mut instance = andruna_ipc::DEFAULT_INSTANCE.to_string();
    let mut rest = args;
    if let [flag, name, tail @ ..] = args
        && flag == "--instance"
    {
        instance = name.clone();
        rest = tail;
    }
    let Some(cmd) = rest.first() else {
        print!("{USAGE}");
        return Ok(());
    };
    let endpoint = Endpoint::for_current_user(&instance).map_err(|e| Error::msg(e.to_string()))?;
    let mut client = Client::connect(&endpoint, Duration::from_secs(2)).map_err(|e| {
        Error::msg(format!(
            "no background driver for instance `{instance}` ({e}); start sysd with --drive \
             or ANDRUNA_DRIVE=1"
        ))
    })?;
    let mut request: Vec<String> = rest.to_vec();
    let out = if cmd == "screenshot" {
        if request.len() != 3 {
            return Err(Error::msg("usage: drive screenshot <package> <out.png>"));
        }
        request.pop().map(std::path::PathBuf::from)
    } else {
        None
    };
    let reply = client
        .call(&request)
        .map_err(|e| Error::msg(e.to_string()))?;
    if !reply.ok {
        return Err(Error::msg(reply.text));
    }
    if let Some(path) = out {
        let (w, h, bgra) = decode_image(&reply.data).map_err(|e| Error::msg(e.to_string()))?;
        write_png(&path, w, h, bgra)?;
        println!("{} ({w}x{h})", path.display());
    } else if !reply.text.is_empty() {
        print!("{}", reply.text);
        if !reply.text.ends_with('\n') {
            println!();
        }
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn command(_args: &[String]) -> Result<()> {
    Err(Error::msg("drive runs on Windows only"))
}

#[cfg(windows)]
fn write_png(path: &std::path::Path, w: u32, h: u32, bgra: &[u8]) -> Result<()> {
    let f =
        std::fs::File::create(path).map_err(|e| Error::msg(format!("{}: {e}", path.display())))?;
    let mut e = png::Encoder::new(std::io::BufWriter::new(f), w, h);
    e.set_color(png::ColorType::Rgb);
    e.set_depth(png::BitDepth::Eight);
    let rgb: Vec<u8> = bgra
        .chunks_exact(4)
        .flat_map(|p| [p[2], p[1], p[0]])
        .collect();
    e.write_header()
        .and_then(|mut wr| wr.write_image_data(&rgb))
        .map_err(|e| Error::msg(format!("{}: {e}", path.display())))
}
