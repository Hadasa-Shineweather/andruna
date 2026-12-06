//! An image in place of a camera on the camera channel (ADR 0175): sysd's
//! side lists the camera "Andruna image" after the PC's cameras, asks
//! which source an open gets after the permission check, keeps the answer
//! until the app closes the camera (and opens it again at another size),
//! and sends the image's frames; Cancel fails the open. Both ends run in
//! this process, over the channels sysd gives an app process, with a
//! synthetic PC camera and a test image source in place of the dialogs.

use std::collections::VecDeque;
use std::fs::File;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use andruna_media::camera::{Device, Mode, Panel, Sink};
use andruna_media::camera_host::{CameraFrame, CameraInfo, CameraMode};
use andruna_media::camera_image::{Image, letterbox_nv12};
use andruna_media::camera_remote::{Choice, ImageSource, Opener};

const PC: &str = "Synthetic camera";

/// A PC camera that is never really opened here: the test only gives
/// images in its place.
struct PcCamera {
    opened: AtomicU32,
}

impl Opener for PcCamera {
    fn devices(&self) -> Vec<Device> {
        vec![Device {
            name: PC.into(),
            link: "synthetic".into(),
            panel: Panel::External,
            modes: vec![Mode {
                width: 320,
                height: 240,
                max_fps: 30,
                min_fps: 30,
            }],
        }]
    }

    fn open(
        &self,
        _device: &Device,
        _want: Mode,
        _sink: Sink,
        _ended: Box<dyn FnOnce() + Send>,
    ) -> Result<(Box<dyn Send>, Mode), i32> {
        self.opened.fetch_add(1, Ordering::SeqCst);
        Err(-16)
    }
}

/// Answers as the user would, in order; counts the questions.
struct Answers {
    asked: AtomicU32,
    picked: AtomicU32,
    next: Mutex<VecDeque<Choice>>,
    image: Arc<Image>,
}

impl ImageSource for Answers {
    fn offers_image(&self) -> bool {
        true
    }
    fn ask(&self, camera: &str) -> Choice {
        assert_eq!(camera, PC);
        self.asked.fetch_add(1, Ordering::SeqCst);
        self.next.lock().unwrap().pop_front().expect("an answer")
    }
    fn pick(&self) -> Choice {
        self.picked.fetch_add(1, Ordering::SeqCst);
        Choice::Image(self.image.clone())
    }
}

/// A test image: a horizontal ramp of red, a vertical one of green.
fn ramp(w: u32, h: u32) -> Image {
    let mut bgra = Vec::new();
    for y in 0..h {
        for x in 0..w {
            bgra.extend_from_slice(&[60, (y * 255 / h) as u8, (x * 255 / w) as u8, 255]);
        }
    }
    Image {
        width: w,
        height: h,
        bgra,
    }
}

fn list() -> Vec<CameraInfo> {
    let mut v = vec![
        CameraInfo {
            size: 0,
            id: 0,
            facing: 0,
            device: 0,
            modes: 0,
            reserved: 0,
            name: [0; 128],
        };
        16
    ];
    // SAFETY: room for 16 structs.
    let n = unsafe { andruna_media::camera_host::camera_list(v.as_mut_ptr(), 16) };
    assert!(n >= 0);
    v.truncate(n as usize);
    v
}

fn name(c: &CameraInfo) -> String {
    let end = c.name.iter().position(|b| *b == 0).unwrap_or(128);
    String::from_utf8_lossy(&c.name[..end]).into_owned()
}

fn open(id: u32, w: u32, h: u32) -> Result<u64, i32> {
    let want = CameraMode {
        width: w,
        height: h,
        max_fps: 30,
        min_fps: 0,
    };
    let mut got = CameraMode::default();
    let mut handle = 0u64;
    // SAFETY: valid structs and handle.
    let r = unsafe { andruna_media::camera_host::camera_open(id, &want, &mut got, &mut handle) };
    if r < 0 { Err(r) } else { Ok(handle) }
}

/// Starts the camera and returns its next frame's bytes.
fn frame(handle: u64) -> (u32, u32, Vec<u8>) {
    let mut buf = vec![0u8; 8 << 20];
    let mut info = CameraFrame::default();
    // SAFETY: a handle of this test, a buffer of its length and a writable
    // struct.
    let r = unsafe {
        assert_eq!(andruna_media::camera_host::camera_start(handle), 0);
        andruna_media::camera_host::camera_frame(
            handle,
            buf.as_mut_ptr().cast(),
            buf.len() as u64,
            10_000_000_000,
            &mut info,
        )
    };
    assert!(r > 0, "frame: {r}");
    buf.truncate(r as usize);
    (info.width, info.height, buf)
}

fn close(handle: u64) {
    // SAFETY: a handle of this test.
    assert_eq!(
        unsafe { andruna_media::camera_host::camera_close(handle) },
        0
    );
}

#[test]
fn an_image_takes_a_cameras_place_until_it_is_closed() {
    let (control, control_client) = andruna_binder::sys::create_channel().unwrap();
    let (data, data_client) = andruna_binder::sys::create_channel().unwrap();
    let image = Arc::new(ramp(400, 300));
    let answers = Arc::new(Answers {
        asked: AtomicU32::new(0),
        picked: AtomicU32::new(0),
        next: Mutex::new(VecDeque::from([
            Choice::Cancel,
            Choice::Image(image.clone()),
        ])),
        image: image.clone(),
    });
    let pc = Arc::new(PcCamera {
        opened: AtomicU32::new(0),
    });
    let checked = Arc::new(AtomicU32::new(0));
    let (a2, p2, c2) = (answers.clone(), pc.clone(), checked.clone());
    let _served = std::thread::spawn(move || {
        andruna_media::camera_remote::serve_with(
            File::from(control),
            File::from(data),
            move || {
                c2.fetch_add(1, Ordering::SeqCst);
                true
            },
            &*p2,
            &*a2,
        )
    });
    andruna_media::camera_remote::set_channels(File::from(control_client), File::from(data_client));

    // The PC camera as back and front, then the image camera, back-facing.
    let cams = list();
    let names: Vec<(u32, u32, String)> = cams.iter().map(|c| (c.id, c.facing, name(c))).collect();
    assert_eq!(
        names,
        vec![
            (0, 0, PC.to_string()),
            (1, 1, PC.to_string()),
            (2, 0, "Andruna image".to_string()),
        ]
    );
    let mut modes = vec![CameraMode::default(); 16];
    // SAFETY: room for 16 modes.
    let n = unsafe { andruna_media::camera_host::camera_modes(2, modes.as_mut_ptr(), 16) };
    let sizes: Vec<(u32, u32)> = modes[..n as usize]
        .iter()
        .map(|m| (m.width, m.height))
        .collect();
    assert_eq!(
        sizes,
        vec![
            (2592, 1944),
            (1920, 1080),
            (1280, 960),
            (1280, 720),
            (640, 480)
        ]
    );

    // The image camera: the picker (no question), then the image's frames.
    let h = open(2, 640, 480).expect("the image camera opens");
    assert_eq!(answers.picked.load(Ordering::SeqCst), 1);
    assert_eq!(answers.asked.load(Ordering::SeqCst), 0);
    let (w, hh, bytes) = frame(h);
    assert_eq!((w, hh), (640, 480));
    assert!(
        bytes == letterbox_nv12(&image, 640, 480),
        "the image's frame"
    );
    // Closed and opened again at another size (a new preview size): the
    // answer holds, the user is not asked again.
    close(h);
    let h = open(2, 1280, 720).expect("opens again");
    assert_eq!(answers.picked.load(Ordering::SeqCst), 1);
    let (w, hh, bytes) = frame(h);
    assert_eq!((w, hh), (1280, 720));
    assert!(bytes == letterbox_nv12(&image, 1280, 720));
    close(h);

    // The PC camera: asked after the permission check; Cancel fails the
    // open with an error, without opening the device or asking again.
    let before = checked.load(Ordering::SeqCst);
    assert_eq!(open(0, 320, 240).err(), Some(-125));
    assert_eq!(checked.load(Ordering::SeqCst), before + 1);
    assert_eq!(answers.asked.load(Ordering::SeqCst), 1);
    // Asked again at the next open: "Choose an image".
    let h = open(0, 320, 240).expect("opens with the image");
    assert_eq!(answers.asked.load(Ordering::SeqCst), 2);
    let (w, hh, bytes) = frame(h);
    assert_eq!((w, hh), (320, 240));
    assert!(bytes == letterbox_nv12(&image, 320, 240));
    // The picture an app takes is the image too (the JPEG of the frame).
    let mut jpeg = vec![0u8; 1 << 20];
    // SAFETY: valid buffers of their lengths.
    let n = unsafe {
        andruna_media::camera_host::camera_jpeg(
            bytes.as_ptr().cast(),
            320,
            240,
            95,
            jpeg.as_mut_ptr().cast(),
            jpeg.len() as u64,
        )
    };
    assert!(n > 0, "jpeg: {n}");
    let decoded = andruna_media::camera_image::decode(&jpeg[..n as usize]).expect("a JPEG");
    assert_eq!((decoded.width, decoded.height), (320, 240));
    let near = |a: [u8; 4], b: [u8; 4]| (0..3).all(|i| (a[i] as i32 - b[i] as i32).abs() <= 24);
    // The image fills the frame (same shape): its corners and centre.
    for (x, y, ix, iy) in [(8, 8, 10, 10), (312, 232, 390, 290), (160, 120, 200, 150)] {
        assert!(
            near(decoded.pixel(x, y), image.pixel(ix, iy)),
            "({x}, {y}): {:?} vs {:?}",
            decoded.pixel(x, y),
            image.pixel(ix, iy)
        );
    }
    // Closed and opened again at once: the answer holds.
    close(h);
    let h = open(0, 320, 240).expect("opens again");
    assert_eq!(answers.asked.load(Ordering::SeqCst), 2);
    close(h);
    assert_eq!(
        pc.opened.load(Ordering::SeqCst),
        0,
        "the PC camera was not opened"
    );
}
