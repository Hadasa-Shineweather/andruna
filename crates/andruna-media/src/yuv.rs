//! NV12 to RGBA, for decoded video drawn into a window's CPU buffer
//! (MediaCodec and MediaPlayer output to a Surface). BT.601 or BT.709,
//! limited or full range, in 16.16 fixed point.

/// The layout of an NV12 frame: the luma plane (`stride` bytes a row,
/// `slice_height` rows), then the interleaved chroma plane at half height.
#[derive(Clone, Copy, Debug)]
pub struct Nv12 {
    pub width: u32,
    pub height: u32,
    pub stride: u32,
    pub slice_height: u32,
    pub bt709: bool,
    pub full_range: bool,
}

/// Converts the rectangle (`x`, `y`, `w`, `h`) of the frame into RGBA
/// (bytes R, G, B, A) rows of `dst_stride` pixels. Returns false when the
/// source or destination is too small.
pub fn nv12_to_rgba(
    src: &[u8],
    l: &Nv12,
    rect: (u32, u32, u32, u32),
    dst: &mut [u8],
    dst_stride: u32,
) -> bool {
    let (x0, y0, w, h) = rect;
    let stride = l.stride as usize;
    let luma = stride * l.slice_height as usize;
    let need = luma + stride * l.slice_height.div_ceil(2) as usize;
    if src.len() < need.min(luma + stride * (y0 + h).div_ceil(2) as usize)
        || x0 + w > l.width
        || y0 + h > l.height
        || dst_stride < w
        || dst.len() < (dst_stride as usize * h.saturating_sub(1) as usize + w as usize) * 4
    {
        return false;
    }
    // Coefficients * 65536.
    let (ry, rv, gu, gv, bu) = match (l.bt709, l.full_range) {
        (false, false) => (76309, 104597, 25675, 53279, 132201),
        (true, false) => (76309, 117489, 13975, 34925, 138438),
        (false, true) => (65536, 91881, 22554, 46802, 116130),
        (true, true) => (65536, 103206, 12276, 30679, 121609),
    };
    let yoff = if l.full_range { 0 } else { 16 };
    for row in 0..h as usize {
        let sy = y0 as usize + row;
        let yrow = &src[sy * stride..];
        let crow = &src[luma + (sy / 2) * stride..];
        let drow = &mut dst[row * dst_stride as usize * 4..];
        for col in 0..w as usize {
            let sx = x0 as usize + col;
            let yv = (i32::from(yrow[sx]) - yoff) * ry;
            let c = sx & !1;
            let u = i32::from(crow[c]) - 128;
            let v = i32::from(crow[c + 1]) - 128;
            let r = (yv + rv * v + 32768) >> 16;
            let g = (yv - gu * u - gv * v + 32768) >> 16;
            let b = (yv + bu * u + 32768) >> 16;
            let d = &mut drow[col * 4..col * 4 + 4];
            d[0] = r.clamp(0, 255) as u8;
            d[1] = g.clamp(0, 255) as u8;
            d[2] = b.clamp(0, 255) as u8;
            d[3] = 255;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grays_and_colors() {
        // 4x2: luma 16 (black), 235 (white); chroma neutral, then red-ish.
        let l = Nv12 {
            width: 4,
            height: 2,
            stride: 4,
            slice_height: 2,
            bt709: false,
            full_range: false,
        };
        let mut src = vec![16, 16, 235, 235, 16, 16, 235, 235];
        src.extend_from_slice(&[128, 128, 90, 240]);
        let mut dst = vec![0u8; 4 * 2 * 4];
        assert!(nv12_to_rgba(&src, &l, (0, 0, 4, 2), &mut dst, 4));
        assert_eq!(&dst[0..4], &[0, 0, 0, 255]);
        assert_eq!(&dst[4 * 4..4 * 4 + 4], &[0, 0, 0, 255]);
        // White over neutral chroma is white.
        let mut white = vec![235u8; 8];
        white.extend_from_slice(&[128, 128, 128, 128]);
        assert!(nv12_to_rgba(&white, &l, (0, 0, 4, 2), &mut dst, 4));
        assert_eq!(&dst[0..4], &[255, 255, 255, 255]);
        // V high: red dominates.
        let px = &{
            let mut d = vec![0u8; 32];
            nv12_to_rgba(&src, &l, (0, 0, 4, 2), &mut d, 4);
            d
        }[2 * 4..2 * 4 + 4];
        assert!(px[0] > px[1] && px[0] > px[2], "{px:?}");
        assert!(!nv12_to_rgba(&src[..6], &l, (0, 0, 4, 2), &mut dst, 4));
    }
}
