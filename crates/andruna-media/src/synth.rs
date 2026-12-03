//! Test clips made with Windows' own encoders (Media Foundation's sink
//! writer): MP4 files with an H.264 video track of flat gray frames whose
//! level names the frame, and an AAC track of a sine tone. The media tests
//! and the test app's assets are made by this code, so their content is
//! Andruna's own.

use windows::Win32::Media::MediaFoundation::*;
use windows::core::HSTRING;

use crate::mtype::new_type;

/// What to put in a clip.
#[derive(Clone, Copy, Debug)]
pub struct Clip {
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub frames: u32,
    /// Tone frequency; 0: no audio track.
    pub tone_hz: u32,
    pub video: bool,
}

/// The RGB gray level of frame `i` (each frame differs by 6 levels).
pub fn gray(i: u32) -> u8 {
    (30 + (i % 30) * 6) as u8
}

/// The luma (BT.601 limited range) a decoder gives for frame `i`.
pub fn luma(i: u32) -> f32 {
    16.0 + f32::from(gray(i)) * 219.0 / 255.0
}

/// Writes the clip to `path` (an `.mp4` name). Media Foundation must be
/// started on the calling thread (see [`crate::worker::MfThread`]).
pub fn write_mp4(path: &std::path::Path, c: &Clip) -> windows::core::Result<()> {
    // SAFETY: Media Foundation calls with valid arguments on an MTA thread
    // where it is started; buffers are written between Lock and Unlock.
    unsafe {
        let mut attrs = None;
        MFCreateAttributes(&mut attrs, 2)?;
        let attrs = attrs.ok_or_else(windows::core::Error::empty)?;
        attrs.SetUINT32(&MF_SINK_WRITER_DISABLE_THROTTLING, 1)?;
        attrs.SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, 0)?;
        let w = MFCreateSinkWriterFromURL(&HSTRING::from(path.as_os_str()), None, &attrs)?;
        let size = (u64::from(c.width) << 32) | u64::from(c.height);
        let rate = (u64::from(c.fps) << 32) | 1;
        let mut vi = None;
        if c.video {
            let out = new_type(&MFMediaType_Video, &MFVideoFormat_H264)?;
            out.SetUINT32(&MF_MT_AVG_BITRATE, 400_000)?;
            out.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
            out.SetUINT64(&MF_MT_FRAME_SIZE, size)?;
            out.SetUINT64(&MF_MT_FRAME_RATE, rate)?;
            out.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, (1u64 << 32) | 1)?;
            let i = w.AddStream(&out)?;
            let inp = new_type(&MFMediaType_Video, &MFVideoFormat_RGB32)?;
            inp.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
            inp.SetUINT64(&MF_MT_FRAME_SIZE, size)?;
            inp.SetUINT64(&MF_MT_FRAME_RATE, rate)?;
            inp.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, (1u64 << 32) | 1)?;
            w.SetInputMediaType(i, &inp, None)?;
            vi = Some(i);
        }
        let mut ai = None;
        if c.tone_hz > 0 {
            let out = new_type(&MFMediaType_Audio, &MFAudioFormat_AAC)?;
            out.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
            out.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, 48_000)?;
            out.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, 1)?;
            out.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, 16_000)?;
            let i = w.AddStream(&out)?;
            let inp = new_type(&MFMediaType_Audio, &MFAudioFormat_PCM)?;
            inp.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
            inp.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, 48_000)?;
            inp.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, 1)?;
            inp.SetUINT32(&MF_MT_AUDIO_BLOCK_ALIGNMENT, 2)?;
            inp.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, 96_000)?;
            w.SetInputMediaType(i, &inp, None)?;
            ai = Some(i);
        }
        w.BeginWriting()?;
        let period = 10_000_000i64 / i64::from(c.fps);
        let per_frame = 48_000 / c.fps as usize;
        let mut phase = 0usize;
        for f in 0..c.frames {
            let t = i64::from(f) * period;
            if let Some(i) = vi {
                let n = (c.width * c.height * 4) as usize;
                let b = MFCreateMemoryBuffer(n as u32)?;
                let mut p = std::ptr::null_mut();
                b.Lock(&mut p, None, None)?;
                let g = gray(f);
                let px = std::slice::from_raw_parts_mut(p, n);
                for q in px.chunks_exact_mut(4) {
                    q.copy_from_slice(&[g, g, g, 255]);
                }
                b.Unlock()?;
                b.SetCurrentLength(n as u32)?;
                let s = MFCreateSample()?;
                s.AddBuffer(&b)?;
                s.SetSampleTime(t)?;
                s.SetSampleDuration(period)?;
                w.WriteSample(i, &s)?;
            }
            if let Some(i) = ai {
                let tone = crate::analysis::sine_i16(
                    f64::from(c.tone_hz),
                    48_000,
                    0.5,
                    per_frame + phase,
                    1,
                );
                let pcm = &tone[phase..];
                phase += per_frame;
                let n = pcm.len() * 2;
                let b = MFCreateMemoryBuffer(n as u32)?;
                let mut p = std::ptr::null_mut();
                b.Lock(&mut p, None, None)?;
                let d = std::slice::from_raw_parts_mut(p, n);
                for (k, v) in pcm.iter().enumerate() {
                    d[k * 2..k * 2 + 2].copy_from_slice(&v.to_le_bytes());
                }
                b.Unlock()?;
                b.SetCurrentLength(n as u32)?;
                let s = MFCreateSample()?;
                s.AddBuffer(&b)?;
                s.SetSampleTime(t)?;
                s.SetSampleDuration(period)?;
                w.WriteSample(i, &s)?;
            }
        }
        w.Finalize()?;
        Ok(())
    }
}
