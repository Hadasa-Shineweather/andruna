//! Compressed audio to PCM (SoundPool's and MediaPlayer's sounds, ADR
//! 0114): WAV, MP3, AAC (ADTS and MP4) and FLAC with Media Foundation's
//! decoders; Ogg Vorbis and Ogg Opus in the process ([`crate::oggdec`], ADR
//! 0126), since Media Foundation has no Ogg handler for processes without
//! a package identity. The whole file is decoded to interleaved 16-bit PCM
//! at its own rate and channel count. A recognized format without a
//! decoder fails with `EOPNOTSUPP`, data of no known format with
//! `EINVAL`.
//!
//! Decoding runs on a multithreaded-apartment thread of its own per call
//! (guest threads never call COM).

use windows::Win32::Media::MediaFoundation::{
    IMFAttributes, IMFSample, MF_BYTESTREAM_CONTENT_TYPE, MF_MT_AUDIO_BITS_PER_SAMPLE,
    MF_MT_AUDIO_NUM_CHANNELS, MF_MT_AUDIO_SAMPLES_PER_SECOND, MF_MT_MAJOR_TYPE, MF_MT_SUBTYPE,
    MF_SOURCE_READER_FIRST_AUDIO_STREAM, MF_SOURCE_READERF_ENDOFSTREAM, MF_VERSION,
    MFAudioFormat_PCM, MFCreateMFByteStreamOnStream, MFCreateMediaType,
    MFCreateSourceReaderFromByteStream, MFMediaType_Audio, MFSTARTUP_LITE, MFShutdown, MFStartup,
};
use windows::Win32::UI::Shell::SHCreateMemStream;
use windows::core::{HSTRING, Interface};

use crate::errno;

/// Decoded sound.
#[derive(Debug, Default)]
pub struct Pcm {
    pub rate: u32,
    pub channels: u32,
    /// Interleaved samples.
    pub samples: Vec<i16>,
}

/// The MIME type of a file from its first bytes, for the source resolver.
pub fn sniff(b: &[u8]) -> Option<&'static str> {
    let at = |i: usize, s: &[u8]| b.len() >= i + s.len() && &b[i..i + s.len()] == s;
    if at(0, b"RIFF") && at(8, b"WAVE") {
        Some("audio/wav")
    } else if at(0, b"OggS") {
        Some("audio/ogg")
    } else if at(0, b"fLaC") {
        Some("audio/flac")
    } else if at(0, b"ID3") {
        Some("audio/mpeg")
    } else if at(4, b"ftyp") {
        Some("audio/mp4")
    } else if b.len() >= 2 && b[0] == 0xff && (b[1] & 0xf6) == 0xf0 {
        Some("audio/aac") // ADTS
    } else if b.len() >= 2 && b[0] == 0xff && (b[1] & 0xe0) == 0xe0 {
        Some("audio/mpeg") // an MPEG audio frame
    } else if at(0, b"#!AMR") {
        Some("audio/amr")
    } else {
        None
    }
}

/// Decodes `data` (a whole file), stopping after `max_frames` frames (0:
/// no limit). Errors: `EINVAL` for data no decoder takes, `EIO` otherwise.
pub fn decode(data: Vec<u8>, max_frames: u64) -> Result<Pcm, i32> {
    if data.starts_with(b"OggS") {
        return crate::oggdec::decode(&data, max_frames);
    }
    std::thread::Builder::new()
        .name("andruna-audio-decode".into())
        .spawn(move || {
            let _com = crate::wasapi::ComThread::init();
            // SAFETY: MFStartup/MFShutdown are balanced on this thread.
            if unsafe { MFStartup(MF_VERSION, MFSTARTUP_LITE) }.is_err() {
                return Err(errno::EIO);
            }
            let r = run(&data, max_frames);
            // SAFETY: balances the MFStartup above.
            let _ = unsafe { MFShutdown() };
            r
        })
        .map_err(|_| errno::ENOMEM)?
        .join()
        .unwrap_or(Err(errno::EIO))
}

fn run(data: &[u8], max_frames: u64) -> Result<Pcm, i32> {
    let mime = sniff(data);
    // A format recognized by its first bytes that no decoder of this
    // Windows takes (Ogg without the Web Media Extensions, for example):
    // EOPNOTSUPP; data that is not a known format: EINVAL.
    let fail = |e: windows::core::Error| {
        crate::log(false, format_args!("decode ({mime:?}): {e}"));
        if mime.is_some() {
            errno::EOPNOTSUPP
        } else {
            errno::EINVAL
        }
    };
    // SAFETY: COM and Media Foundation calls on this MTA thread with valid
    // arguments; the sample buffers are read between Lock and Unlock only.
    unsafe {
        let stream = SHCreateMemStream(Some(data)).ok_or(errno::ENOMEM)?;
        let bs = MFCreateMFByteStreamOnStream(&stream).map_err(fail)?;
        if let Some(m) = mime
            && let Ok(a) = bs.cast::<IMFAttributes>()
        {
            let _ = a.SetString(&MF_BYTESTREAM_CONTENT_TYPE, &HSTRING::from(m));
        }
        let reader = MFCreateSourceReaderFromByteStream(&bs, None).map_err(fail)?;
        let first = MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32;
        let want = MFCreateMediaType().map_err(fail)?;
        want.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)
            .map_err(fail)?;
        want.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_PCM)
            .map_err(fail)?;
        want.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)
            .map_err(fail)?;
        reader
            .SetCurrentMediaType(first, None, &want)
            .map_err(fail)?;
        let got = reader.GetCurrentMediaType(first).map_err(fail)?;
        let rate = got
            .GetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND)
            .map_err(fail)?;
        let channels = got.GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS).map_err(fail)?;
        if rate == 0 || channels == 0 || channels > 8 {
            return Err(errno::EINVAL);
        }
        let mut samples: Vec<i16> = Vec::new();
        let limit = if max_frames == 0 {
            usize::MAX
        } else {
            (max_frames as usize).saturating_mul(channels as usize)
        };
        loop {
            let mut flags = 0u32;
            let mut sample: Option<IMFSample> = None;
            reader
                .ReadSample(first, 0, None, Some(&mut flags), None, Some(&mut sample))
                .map_err(|e| {
                    crate::log(true, format_args!("decode: {e}"));
                    errno::EIO
                })?;
            if let Some(s) = sample {
                let buf = s.ConvertToContiguousBuffer().map_err(|_| errno::EIO)?;
                let mut p = std::ptr::null_mut();
                let mut len = 0u32;
                buf.Lock(&mut p, None, Some(&mut len))
                    .map_err(|_| errno::EIO)?;
                let n = len as usize / 2;
                let src = std::slice::from_raw_parts(p as *const u8, n * 2);
                samples.extend(
                    src.chunks_exact(2)
                        .map(|c| i16::from_le_bytes([c[0], c[1]])),
                );
                let _ = buf.Unlock();
            }
            if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 || samples.len() >= limit {
                break;
            }
        }
        samples.truncate(limit.min(samples.len()) / channels as usize * channels as usize);
        Ok(Pcm {
            rate,
            channels,
            samples,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wav(rate: u32, channels: u16, samples: &[i16]) -> Vec<u8> {
        let data = samples.len() as u32 * 2;
        let mut v = Vec::new();
        v.extend_from_slice(b"RIFF");
        v.extend_from_slice(&(36 + data).to_le_bytes());
        v.extend_from_slice(b"WAVEfmt ");
        v.extend_from_slice(&16u32.to_le_bytes());
        v.extend_from_slice(&1u16.to_le_bytes());
        v.extend_from_slice(&channels.to_le_bytes());
        v.extend_from_slice(&rate.to_le_bytes());
        v.extend_from_slice(&(rate * u32::from(channels) * 2).to_le_bytes());
        v.extend_from_slice(&(channels * 2).to_le_bytes());
        v.extend_from_slice(&16u16.to_le_bytes());
        v.extend_from_slice(b"data");
        v.extend_from_slice(&data.to_le_bytes());
        for s in samples {
            v.extend_from_slice(&s.to_le_bytes());
        }
        v
    }

    #[test]
    fn decodes_a_wav_file() {
        let s = crate::analysis::sine_i16(500.0, 22_050, 0.5, 11_025, 1);
        let f = wav(22_050, 1, &s);
        assert_eq!(sniff(&f), Some("audio/wav"));
        let p = decode(f, 0).expect("Media Foundation decodes WAV");
        assert_eq!((p.rate, p.channels), (22_050, 1));
        assert_eq!(p.samples.len(), s.len());
        assert_eq!(p.samples[100], s[100]);
        assert_eq!(
            decode(b"not a sound at all".to_vec(), 0).err(),
            Some(errno::EINVAL)
        );
    }
}
