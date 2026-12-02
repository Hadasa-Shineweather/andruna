//! The capture channel (ADR 0134, andruna-media's `remote`): sysd's side
//! opens the default microphone only when the check allows it, the app's
//! side reads the captured frames through the audio host functions, and
//! loopback is never offered. Both ends run in this process here, over
//! the same channel sysd gives an app process; `audio_app.rs` checks the
//! whole path from guest code.

use std::fs::File;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::Duration;

use andruna_media::host::{AudioConfig, AudioStatus, open};

fn config(direction: u32) -> AudioConfig {
    AudioConfig {
        size: size_of::<AudioConfig>() as u32,
        direction,
        sample_rate: 48_000,
        channels: 1,
        encoding: 1,
        capacity_frames: 4800,
        flags: 0,
    }
}

#[test]
fn capture_goes_through_the_check_and_loopback_never() {
    if andruna_media::devices::default_device(true).is_none() {
        if std::env::var_os("ANDRUNA_REQUIRE_AUDIO").is_some() {
            panic!("no audio input on this machine");
        }
        eprintln!("skipped: no audio input on this machine");
        return;
    }
    // Without the channel: refused.
    assert_eq!(open(&config(1)).err(), Some(-13));

    let (control, control_client) = andruna_binder::sys::create_channel().unwrap();
    let (data, data_client) = andruna_binder::sys::create_channel().unwrap();
    let allow = Arc::new(AtomicBool::new(false));
    let asked = Arc::new(AtomicU32::new(0));
    let (a2, n2) = (allow.clone(), asked.clone());
    let served = std::thread::spawn(move || {
        andruna_media::remote::serve(File::from(control), File::from(data), move || {
            n2.fetch_add(1, Ordering::SeqCst);
            a2.load(Ordering::SeqCst)
        })
    });
    andruna_media::remote::set_channels(File::from(control_client), File::from(data_client));

    // The check says no: EACCES, and nothing was opened.
    assert_eq!(open(&config(1)).err(), Some(-13));
    assert_eq!(asked.load(Ordering::SeqCst), 1);
    // Loopback: refused before sysd is asked.
    assert_eq!(open(&config(2)).err(), Some(-13));
    assert_eq!(asked.load(Ordering::SeqCst), 1);

    // The check says yes: frames arrive.
    allow.store(true, Ordering::SeqCst);
    let (h, info) = open(&config(1)).expect("capture through sysd");
    assert_eq!(asked.load(Ordering::SeqCst), 2);
    assert_eq!(info.sample_rate, 48_000);
    assert_eq!(info.channels, 1);
    // SAFETY: the host functions with valid pointers, as guest code calls
    // them.
    unsafe {
        assert_eq!(andruna_media::host::audio_start(h), 0);
        let mut buf = vec![0i16; 4800];
        let mut got = 0usize;
        let t = std::time::Instant::now();
        while got < 24_000 && t.elapsed() < Duration::from_secs(5) {
            let n = andruna_media::host::audio_read(
                h,
                buf.as_mut_ptr().cast(),
                buf.len() as u32,
                200_000_000,
            );
            assert!(n >= 0, "read failed: {n}");
            got += n as usize;
        }
        println!("captured {got} frames in {:?}", t.elapsed());
        assert!(got >= 24_000, "{got} frames in 5 s");
        let mut st = AudioStatus::default();
        assert_eq!(andruna_media::host::audio_status(h, &mut st), 0);
        assert_eq!(st.state, 1);
        assert!(st.read >= 24_000);
        assert_eq!(andruna_media::host::audio_stop(h), 0);
        assert_eq!(andruna_media::host::audio_close(h), 0);
    }

    // What the hop costs: the time from start to the first 10 ms of
    // frames, captured in this process and through the channel.
    let local = (0..5)
        .map(|_| {
            let s = andruna_media::Stream::open(andruna_media::Config {
                direction: andruna_media::Direction::Input,
                rate: 48_000,
                channels: 1,
                encoding: andruna_media::Encoding::Pcm16,
                capacity_frames: 4800,
                low_latency: false,
                disconnect_on_change: false,
            })
            .unwrap();
            let mut b = vec![0u8; 960];
            let t = std::time::Instant::now();
            s.start();
            assert_eq!(s.read(&mut b, Some(Duration::from_secs(2))).unwrap(), 480);
            t.elapsed()
        })
        .min()
        .unwrap();
    let brokered = (0..5)
        .map(|_| {
            let (h, _) = open(&config(1)).unwrap();
            let mut b = vec![0i16; 480];
            // SAFETY: as above.
            unsafe {
                let t = std::time::Instant::now();
                andruna_media::host::audio_start(h);
                let n =
                    andruna_media::host::audio_read(h, b.as_mut_ptr().cast(), 480, 2_000_000_000);
                let e = t.elapsed();
                assert_eq!(n, 480);
                andruna_media::host::audio_close(h);
                e
            }
        })
        .min()
        .unwrap();
    println!("first 10 ms of frames after start: in process {local:?}, through sysd {brokered:?}");
    assert!(
        brokered < local + Duration::from_millis(50),
        "{brokered:?} vs {local:?}"
    );
    drop(served);
}
