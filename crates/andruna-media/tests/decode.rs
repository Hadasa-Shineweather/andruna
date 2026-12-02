//! Compressed sounds through Media Foundation (ADR 0114): the files in
//! `tests/data` (0.5 s of 1000 Hz, mono 48 kHz, made by `tests/data/make.py`)
//! decode to the tone where Windows has the decoder; where it does not, the
//! decoder says so (`EOPNOTSUPP`) instead of failing in general.

use andruna_media::analysis;
use andruna_media::decode::{self, Pcm};
use andruna_media::errno;

fn data(name: &str) -> Vec<u8> {
    std::fs::read(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/data")
            .join(name),
    )
    .unwrap()
}

fn check(name: &str, p: &Pcm) {
    let mono: Vec<f32> = p
        .samples
        .chunks(p.channels as usize)
        .map(|c| f32::from(c[0]) / 32768.0)
        .collect();
    let ms = mono.len() as u64 * 1000 / u64::from(p.rate);
    let f = analysis::frequency(&mono, p.rate).unwrap_or(0.0);
    println!(
        "{name}: {} Hz, {} ch, {ms} ms, {f:.1} Hz",
        p.rate, p.channels
    );
    assert!((f - 1000.0).abs() < 5.0, "{name}: {f} Hz");
    // Encoders add priming and padding; the tone is about 500 ms.
    assert!((450..=600).contains(&ms), "{name}: {ms} ms");
}

#[test]
fn the_formats_windows_decodes() {
    for name in ["tone.mp3", "tone.m4a", "tone.aac", "tone.flac"] {
        let p = decode::decode(data(name), 0).unwrap_or_else(|e| panic!("{name}: error {e}"));
        check(name, &p);
    }
}

#[test]
fn ogg_vorbis_and_opus_decode_or_report_no_decoder() {
    for name in ["tone.ogg", "tone.opus"] {
        match decode::decode(data(name), 0) {
            Ok(p) => check(name, &p),
            Err(e) => {
                println!("{name}: no decoder on this machine ({e})");
                assert_eq!(e, errno::EOPNOTSUPP, "{name}");
            }
        }
    }
}

#[test]
fn data_no_decoder_takes() {
    assert_eq!(
        decode::decode(b"definitely not a sound file".to_vec(), 0).err(),
        Some(errno::EINVAL)
    );
}
