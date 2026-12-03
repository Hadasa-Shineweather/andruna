//! Android's media types and Media Foundation's: MIME types and subtypes,
//! a source's native media type as a MediaFormat (MediaExtractor's track
//! formats), and a MediaFormat as a decoder's input type (MediaCodec's
//! configure), with the codec-specific data each side expects:
//!
//! - AVC and HEVC: Android's `csd-0`/`csd-1` are parameter sets with start
//!   codes (AVC: SPS, PPS), and samples are Annex B; Media Foundation's
//!   `MF_MT_MPEG_SEQUENCE_HEADER` holds the same, or an `avcC` record.
//! - AAC: Android's `csd-0` is the AudioSpecificConfig; Media Foundation
//!   keeps it after the `HEAACWAVEINFO` fields in `MF_MT_USER_DATA`. ADTS
//!   framing is removed from samples, as Android's extractor does.

use windows::Win32::Media::MediaFoundation::*;
use windows::core::GUID;

use crate::mformat::{self as mf, Format};

/// A media type both sides know.
pub struct Kind {
    pub mime: &'static str,
    pub subtype: GUID,
    pub video: bool,
}

/// The types, in the order MediaCodecList reports them.
pub const KINDS: &[Kind] = &[
    Kind {
        mime: "video/avc",
        subtype: MFVideoFormat_H264,
        video: true,
    },
    Kind {
        mime: "video/hevc",
        subtype: MFVideoFormat_HEVC,
        video: true,
    },
    Kind {
        mime: "video/x-vnd.on2.vp9",
        subtype: MFVideoFormat_VP90,
        video: true,
    },
    Kind {
        mime: "video/x-vnd.on2.vp8",
        subtype: MFVideoFormat_VP80,
        video: true,
    },
    Kind {
        mime: "video/av01",
        subtype: MFVideoFormat_AV1,
        video: true,
    },
    Kind {
        mime: "video/mp4v-es",
        subtype: MFVideoFormat_MP4V,
        video: true,
    },
    Kind {
        mime: "video/3gpp",
        subtype: MFVideoFormat_H263,
        video: true,
    },
    Kind {
        mime: "video/mpeg2",
        subtype: MFVideoFormat_MPEG2,
        video: true,
    },
    Kind {
        mime: "audio/mp4a-latm",
        subtype: MFAudioFormat_AAC,
        video: false,
    },
    Kind {
        mime: "audio/mpeg",
        subtype: MFAudioFormat_MP3,
        video: false,
    },
    Kind {
        mime: "audio/flac",
        subtype: MFAudioFormat_FLAC,
        video: false,
    },
    Kind {
        mime: "audio/opus",
        subtype: MFAudioFormat_Opus,
        video: false,
    },
    Kind {
        mime: "audio/vorbis",
        subtype: MFAudioFormat_Vorbis,
        video: false,
    },
    Kind {
        mime: "audio/raw",
        subtype: MFAudioFormat_PCM,
        video: false,
    },
    Kind {
        mime: "audio/3gpp",
        subtype: MFAudioFormat_AMR_NB,
        video: false,
    },
    Kind {
        mime: "audio/amr-wb",
        subtype: MFAudioFormat_AMR_WB,
        video: false,
    },
    Kind {
        mime: "audio/ac3",
        subtype: MFAudioFormat_Dolby_AC3,
        video: false,
    },
    Kind {
        mime: "audio/eac3",
        subtype: MFAudioFormat_Dolby_DDPlus,
        video: false,
    },
];

pub fn by_mime(mime: &str) -> Option<&'static Kind> {
    KINDS.iter().find(|k| k.mime.eq_ignore_ascii_case(mime))
}

pub fn by_subtype(s: &GUID) -> Option<&'static Kind> {
    if *s == MFVideoFormat_HEVC_ES {
        return by_mime("video/hevc");
    }
    if *s == MFAudioFormat_MPEG {
        return by_mime("audio/mpeg");
    }
    KINDS.iter().find(|k| k.subtype == *s)
}

/// A blob attribute.
pub fn blob(a: &IMFAttributes, key: &GUID) -> Option<Vec<u8>> {
    // SAFETY: plain attribute reads into a buffer of the size asked for.
    unsafe {
        let n = a.GetBlobSize(key).ok()?;
        let mut v = vec![0u8; n as usize];
        let mut got = 0u32;
        a.GetBlob(key, &mut v, Some(&mut got)).ok()?;
        v.truncate(got as usize);
        Some(v)
    }
}

fn u32_of(a: &IMFAttributes, key: &GUID) -> Option<u32> {
    // SAFETY: a plain attribute read.
    unsafe { a.GetUINT32(key).ok() }
}

fn u64_of(a: &IMFAttributes, key: &GUID) -> Option<u64> {
    // SAFETY: a plain attribute read.
    unsafe { a.GetUINT64(key).ok() }
}

/// The NAL units of an Annex B byte string, without their start codes.
pub fn nal_units(b: &[u8]) -> Vec<&[u8]> {
    let mut starts = Vec::new();
    let mut i = 0;
    while i + 3 <= b.len() {
        if b[i] == 0 && b[i + 1] == 0 && b[i + 2] == 1 {
            starts.push(i + 3);
            i += 3;
        } else {
            i += 1;
        }
    }
    let mut out = Vec::new();
    for (k, &s) in starts.iter().enumerate() {
        let mut e = starts.get(k + 1).map_or(b.len(), |&n| n - 3);
        while e > s && b[e - 1] == 0 && k + 1 < starts.len() {
            e -= 1; // the leading zero of a four-byte start code
        }
        out.push(&b[s..e]);
    }
    out
}

/// Annex B parameter sets from an `avcC` or `hvcC` record (or the record
/// itself when it is Annex B already).
pub fn parameter_sets(seq: &[u8], hevc: bool) -> Vec<Vec<u8>> {
    if seq.len() > 4 && (seq.starts_with(&[0, 0, 1]) || seq.starts_with(&[0, 0, 0, 1])) {
        return nal_units(seq).into_iter().map(<[u8]>::to_vec).collect();
    }
    let mut out = Vec::new();
    if !hevc && seq.len() >= 7 && seq[0] == 1 {
        // avcC: version, profile, compat, level, length size, SPS count...
        let mut p = 5;
        for kind in 0..2 {
            let Some(&c) = seq.get(p) else { break };
            let count = if kind == 0 { c & 0x1f } else { c };
            p += 1;
            for _ in 0..count {
                let Some(l) = seq.get(p..p + 2) else {
                    return out;
                };
                let l = u16::from_be_bytes([l[0], l[1]]) as usize;
                p += 2;
                let Some(n) = seq.get(p..p + l) else {
                    return out;
                };
                out.push(n.to_vec());
                p += l;
            }
        }
    } else if hevc && seq.len() >= 23 && seq[0] == 1 {
        // hvcC: 22 bytes of profile data, then arrays of NAL units.
        let arrays = seq[22] as usize;
        let mut p = 23;
        for _ in 0..arrays {
            let Some(c) = seq.get(p + 1..p + 3) else {
                return out;
            };
            let count = u16::from_be_bytes([c[0], c[1]]);
            p += 3;
            for _ in 0..count {
                let Some(l) = seq.get(p..p + 2) else {
                    return out;
                };
                let l = u16::from_be_bytes([l[0], l[1]]) as usize;
                p += 2;
                let Some(n) = seq.get(p..p + l) else {
                    return out;
                };
                out.push(n.to_vec());
                p += l;
            }
        }
    }
    out
}

fn with_start_code(n: &[u8]) -> Vec<u8> {
    let mut v = vec![0, 0, 0, 1];
    v.extend_from_slice(n);
    v
}

/// The AudioSpecificConfig of an ADTS header.
pub fn adts_config(h: &[u8]) -> Option<(Vec<u8>, u32, u32)> {
    if h.len() < 7 || h[0] != 0xff || h[1] & 0xf6 != 0xf0 {
        return None;
    }
    let object = (h[2] >> 6) + 1;
    let sfi = (h[2] >> 2) & 0xf;
    let ch = ((h[2] & 1) << 2) | (h[3] >> 6);
    let rate = *AAC_RATES.get(sfi as usize)?;
    Some((
        vec![(object << 3) | (sfi >> 1), ((sfi & 1) << 7) | (ch << 3)],
        rate,
        u32::from(ch),
    ))
}

/// The length of an ADTS header at the start of `b` (`None`: not ADTS).
pub fn adts_header_len(b: &[u8]) -> Option<usize> {
    if b.len() >= 7 && b[0] == 0xff && b[1] & 0xf6 == 0xf0 {
        Some(if b[1] & 1 == 1 { 7 } else { 9 })
    } else {
        None
    }
}

pub const AAC_RATES: [u32; 13] = [
    96000, 88200, 64000, 48000, 44100, 32000, 24000, 22050, 16000, 12000, 11025, 8000, 7350,
];

/// Object type, sample rate and channels of an AudioSpecificConfig.
pub fn asc_info(asc: &[u8]) -> Option<(u32, u32, u32)> {
    if asc.len() < 2 {
        return None;
    }
    let object = u32::from(asc[0] >> 3);
    let sfi = ((asc[0] & 7) << 1) | (asc[1] >> 7);
    let (rate, rest_bit) = if sfi == 15 {
        if asc.len() < 5 {
            return None;
        }
        let r = (u32::from(asc[1] & 0x7f) << 17)
            | (u32::from(asc[2]) << 9)
            | (u32::from(asc[3]) << 1)
            | u32::from(asc[4] >> 7);
        (r, 4usize * 8 + 1)
    } else {
        (*AAC_RATES.get(sfi as usize)?, 9usize)
    };
    let byte = rest_bit / 8;
    let shift = rest_bit % 8;
    let word = (u32::from(*asc.get(byte)?) << 8) | u32::from(*asc.get(byte + 1).unwrap_or(&0));
    let ch = (word >> (12 - shift)) & 0xf;
    Some((object, rate, ch))
}

/// A source's native media type as Android's extractor describes it.
/// `None` for types that are neither audio nor video.
pub fn native_format(mt: &IMFMediaType) -> Option<Format> {
    let a: IMFAttributes = windows::core::Interface::cast(mt).ok()?;
    // SAFETY: plain attribute reads.
    let (major, sub) = unsafe {
        (
            a.GetGUID(&MF_MT_MAJOR_TYPE).ok()?,
            a.GetGUID(&MF_MT_SUBTYPE).ok()?,
        )
    };
    let mut f = Format::new();
    if major == MFMediaType_Video {
        let mime = by_subtype(&sub).map_or("video/x-unknown", |k| k.mime);
        f.set_str(mf::MIME, mime);
        if let Some(s) = u64_of(&a, &MF_MT_FRAME_SIZE) {
            f.set_int(mf::WIDTH, (s >> 32) as i32);
            f.set_int(mf::HEIGHT, (s & 0xffff_ffff) as i32);
        }
        if let Some(r) = u64_of(&a, &MF_MT_FRAME_RATE) {
            let (n, d) = ((r >> 32) as u32, r as u32);
            if n > 0 && d > 0 {
                f.set(mf::FRAME_RATE, mf::Value::Float(n as f32 / d as f32));
            }
        }
        if let Some(r) = u32_of(&a, &MF_MT_VIDEO_ROTATION)
            && r != 0
        {
            f.set_int(mf::ROTATION, r as i32);
        }
        if let Some(seq) = blob(&a, &MF_MT_MPEG_SEQUENCE_HEADER) {
            let hevc = mime == "video/hevc";
            let sets = parameter_sets(&seq, hevc);
            if hevc {
                let all: Vec<u8> = sets.iter().flat_map(|n| with_start_code(n)).collect();
                if !all.is_empty() {
                    f.set_bytes("csd-0", all);
                }
            } else if mime == "video/avc" {
                let sps: Vec<u8> = sets
                    .iter()
                    .filter(|n| n.first().is_some_and(|b| b & 0x1f == 7))
                    .flat_map(|n| with_start_code(n))
                    .collect();
                let pps: Vec<u8> = sets
                    .iter()
                    .filter(|n| n.first().is_some_and(|b| b & 0x1f == 8))
                    .flat_map(|n| with_start_code(n))
                    .collect();
                if !sps.is_empty() {
                    f.set_bytes("csd-0", sps);
                }
                if !pps.is_empty() {
                    f.set_bytes("csd-1", pps);
                }
            } else if !seq.is_empty() {
                f.set_bytes("csd-0", seq);
            }
        }
        if let Some((w, h)) = f.int(mf::WIDTH).zip(f.int(mf::HEIGHT)) {
            f.set_int(
                mf::MAX_INPUT_SIZE,
                (w.max(64) * h.max(64) * 3 / 2).max(64 * 1024),
            );
        }
        Some(f)
    } else if major == MFMediaType_Audio {
        let pcm = sub == MFAudioFormat_PCM || sub == MFAudioFormat_Float;
        let mime = if pcm {
            "audio/raw"
        } else {
            by_subtype(&sub).map_or("audio/x-unknown", |k| k.mime)
        };
        f.set_str(mf::MIME, mime);
        let mut rate = u32_of(&a, &MF_MT_AUDIO_SAMPLES_PER_SECOND).unwrap_or(0);
        let mut ch = u32_of(&a, &MF_MT_AUDIO_NUM_CHANNELS).unwrap_or(0);
        if pcm {
            let bits = u32_of(&a, &MF_MT_AUDIO_BITS_PER_SAMPLE).unwrap_or(16);
            let enc = if sub == MFAudioFormat_Float {
                4 // ENCODING_PCM_FLOAT
            } else {
                match bits {
                    8 => 3,
                    24 => 21,
                    32 => 22,
                    _ => mf::ENCODING_PCM_16,
                }
            };
            f.set_int(mf::PCM_ENCODING, enc);
        }
        if mime == "audio/mp4a-latm" {
            let ud = blob(&a, &MF_MT_USER_DATA).unwrap_or_default();
            let payload = u32_of(&a, &MF_MT_AAC_PAYLOAD_TYPE).unwrap_or(0);
            if payload == 0 && ud.len() > 12 {
                let asc = ud[12..].to_vec();
                if let Some((object, r, c)) = asc_info(&asc) {
                    f.set_int(mf::AAC_PROFILE, object as i32);
                    if rate == 0 {
                        rate = r;
                    }
                    if ch == 0 {
                        ch = c;
                    }
                }
                f.set_bytes("csd-0", asc);
            } else {
                // ADTS: the config comes from the first frame; the extractor
                // fills it in (and strips the headers from the samples).
                f.set_int(mf::IS_ADTS, 1);
            }
        } else if mime == "audio/flac" {
            if let Some(ud) = blob(&a, &MF_MT_USER_DATA)
                && !ud.is_empty()
            {
                let mut csd = Vec::new();
                if !ud.starts_with(b"fLaC") {
                    csd.extend_from_slice(b"fLaC");
                }
                csd.extend_from_slice(&ud);
                f.set_bytes("csd-0", csd);
            }
        } else if !pcm
            && let Some(ud) = blob(&a, &MF_MT_USER_DATA)
            && !ud.is_empty()
        {
            f.set_bytes("csd-0", ud);
        }
        if rate > 0 {
            f.set_int(mf::SAMPLE_RATE, rate as i32);
        }
        if ch > 0 {
            f.set_int(mf::CHANNEL_COUNT, ch as i32);
        }
        if let Some(b) = u32_of(&a, &MF_MT_AVG_BITRATE)
            .or_else(|| u32_of(&a, &MF_MT_AUDIO_AVG_BYTES_PER_SECOND).map(|v| v * 8))
            && b > 0
        {
            f.set_int(mf::BIT_RATE, b as i32);
        }
        f.set_int(mf::MAX_INPUT_SIZE, 64 * 1024);
        Some(f)
    } else {
        None
    }
}

/// A new media type with the major type and subtype set.
pub fn new_type(major: &GUID, sub: &GUID) -> windows::core::Result<IMFMediaType> {
    // SAFETY: plain Media Foundation object creation and attribute writes.
    unsafe {
        let t = MFCreateMediaType()?;
        t.SetGUID(&MF_MT_MAJOR_TYPE, major)?;
        t.SetGUID(&MF_MT_SUBTYPE, sub)?;
        Ok(t)
    }
}

/// The input type of a Media Foundation decoder for an Android format.
/// `EINVAL` when the format lacks what the decoder needs.
pub fn decoder_input_type(kind: &Kind, f: &Format) -> Result<IMFMediaType, i32> {
    let e = |_| crate::errno::EINVAL;
    // SAFETY: attribute writes on a type made here.
    unsafe {
        if kind.video {
            let t = new_type(&MFMediaType_Video, &kind.subtype).map_err(e)?;
            if let (Some(w), Some(h)) = (f.int(mf::WIDTH), f.int(mf::HEIGHT))
                && w > 0
                && h > 0
            {
                t.SetUINT64(
                    &MF_MT_FRAME_SIZE,
                    (u64::from(w as u32) << 32) | u64::from(h as u32),
                )
                .map_err(e)?;
            }
            if let Some(r) = f.get(mf::FRAME_RATE).and_then(|v| match v {
                mf::Value::Float(x) => Some(*x),
                mf::Value::Int(x) => Some(*x as f32),
                _ => None,
            }) && r > 0.0
            {
                t.SetUINT64(
                    &MF_MT_FRAME_RATE,
                    (u64::from((r * 1000.0) as u32) << 32) | 1000,
                )
                .map_err(e)?;
            }
            t.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)
                .map_err(e)?;
            Ok(t)
        } else {
            let t = new_type(&MFMediaType_Audio, &kind.subtype).map_err(e)?;
            let mut rate = f.int(mf::SAMPLE_RATE).unwrap_or(0).max(0) as u32;
            let mut ch = f.int(mf::CHANNEL_COUNT).unwrap_or(0).max(0) as u32;
            if kind.mime == "audio/mp4a-latm" {
                let adts = f.int(mf::IS_ADTS) == Some(1);
                let asc = f.bytes("csd-0").map(<[u8]>::to_vec);
                if let Some((_, r, c)) = asc.as_deref().and_then(asc_info) {
                    if rate == 0 {
                        rate = r;
                    }
                    if ch == 0 {
                        ch = c;
                    }
                }
                if asc.is_none() && !adts {
                    return Err(crate::errno::EINVAL);
                }
                let payload: u16 = if adts { 1 } else { 0 };
                let mut ud = Vec::with_capacity(14);
                ud.extend_from_slice(&payload.to_le_bytes());
                ud.extend_from_slice(&0xfeu16.to_le_bytes()); // no profile indication
                ud.extend_from_slice(&[0u8; 8]);
                if let Some(asc) = asc {
                    ud.extend_from_slice(&asc);
                }
                t.SetUINT32(&MF_MT_AAC_PAYLOAD_TYPE, u32::from(payload))
                    .map_err(e)?;
                t.SetBlob(&MF_MT_USER_DATA, &ud).map_err(e)?;
                t.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16).map_err(e)?;
            } else if kind.mime == "audio/flac" {
                // csd-0: "fLaC" and the STREAMINFO block (with its header).
                if let Some(c) = f.bytes("csd-0") {
                    let si = c.strip_prefix(b"fLaC").unwrap_or(c);
                    if si.len() >= 4 + 18 {
                        let b = &si[4..];
                        let r = (u32::from(b[10]) << 12)
                            | (u32::from(b[11]) << 4)
                            | u32::from(b[12] >> 4);
                        let c2 = u32::from((b[12] >> 1) & 7) + 1;
                        let bits = ((u32::from(b[12] & 1) << 4) | u32::from(b[13] >> 4)) + 1;
                        if rate == 0 {
                            rate = r;
                        }
                        if ch == 0 {
                            ch = c2;
                        }
                        t.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, bits).map_err(e)?;
                    }
                    t.SetBlob(&MF_MT_USER_DATA, si).map_err(e)?;
                }
            } else if let Some(c) = f.bytes("csd-0") {
                t.SetBlob(&MF_MT_USER_DATA, c).map_err(e)?;
            }
            if rate == 0 || ch == 0 {
                return Err(crate::errno::EINVAL);
            }
            t.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, rate)
                .map_err(e)?;
            t.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, ch).map_err(e)?;
            Ok(t)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parameter_sets_from_both_forms() {
        let annexb = [0, 0, 0, 1, 0x67, 1, 2, 0, 0, 1, 0x68, 3];
        let s = parameter_sets(&annexb, false);
        assert_eq!(s, vec![vec![0x67, 1, 2], vec![0x68, 3]]);
        let avcc = [
            1, 0x64, 0, 0x1f, 0xff, 0xe1, 0, 3, 0x67, 1, 2, 1, 0, 2, 0x68, 3,
        ];
        assert_eq!(parameter_sets(&avcc, false), s);
    }

    #[test]
    fn aac_configs() {
        // ADTS, AAC LC, 48 kHz (index 3), stereo.
        let h = [0xff, 0xf1, 0x4c, 0x80, 0x01, 0x3f, 0xfc];
        let (asc, rate, ch) = adts_config(&h).unwrap();
        assert_eq!((rate, ch), (48_000, 2));
        assert_eq!(asc, vec![0x11, 0x90]);
        assert_eq!(asc_info(&asc), Some((2, 48_000, 2)));
        assert_eq!(adts_header_len(&h), Some(7));
    }
}
