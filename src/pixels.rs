//! NV12 planes are top-down, independent of the RGB stride a Windows driver
//! would choose. Convert each shared 2x2 chroma block once, into top-down BGRX.
pub fn visible_size(coded: (u32, u32), original: (u32, u32)) -> (u32, u32) {
    fn dimension(encoded: u32, visible: u32) -> u32 {
        if visible > 0 && visible <= 1920 && visible.next_multiple_of(16) == encoded {
            visible
        } else {
            encoded
        }
    }
    (
        dimension(coded.0, original.0),
        dimension(coded.1, original.1),
    )
}

pub struct Matrix {
    y: i32,
    black: i32,
    rv: i32,
    gu: i32,
    gv: i32,
    bu: i32,
}
impl Matrix {
    pub fn new(bt709: bool, full: bool) -> Self {
        let (rv, gu, gv, bu) = match (bt709, full) {
            (true, false) => (459, 55, 136, 541),
            (false, false) => (409, 100, 208, 516),
            (true, true) => (403, 48, 120, 475),
            (false, true) => (359, 88, 183, 454),
        };
        Self {
            y: if full { 256 } else { 298 },
            black: if full { 0 } else { 16 },
            rv,
            gu,
            gv,
            bu,
        }
    }
    #[inline(always)]
    fn pixel(&self, y: u8, r: i32, g: i32, b: i32) -> [u8; 4] {
        let l = (y as i32 - self.black) * self.y + 128;
        let channel = |offset: i32| ((l + offset) >> 8).clamp(0, 255) as u8;
        [channel(b), channel(g), channel(r), 255]
    }
    pub fn convert(
        &self,
        src: &[u8],
        w: usize,
        h: usize,
        pitch: usize,
        mut pixels: Vec<u8>,
    ) -> Option<Vec<u8>> {
        if w == 0
            || h == 0
            || w > 1920
            || h > 1920
            || w * h > 1920 * 1088
            || !w.is_multiple_of(2)
            || !h.is_multiple_of(2)
            || pitch < w
            || pitch > 8192
        {
            return None;
        }
        // Some Windows NV12 buffers put chroma after padded luma rows.
        // Match the exact plane sizes so tight frames need no repacking.
        let padded = pitch * h.next_multiple_of(16);
        let base = if src.len() == padded * 3 / 2 {
            padded
        } else {
            pitch * h
        };
        if src.len() < base + base / 2 {
            return None;
        }
        let (luma, uv) = src.split_at(base);
        pixels.resize(w * h * 4, 0);
        for (pair, lines) in pixels.chunks_exact_mut(w * 8).enumerate() {
            let (top, bottom) = lines.split_at_mut(w * 4);
            let uvs = &uv[pair * pitch..][..w];
            let line0 = &luma[pair * 2 * pitch..][..w];
            let line1 = &luma[(pair * 2 + 1) * pitch..][..w];
            for x in (0..w).step_by(2) {
                let u = uvs[x] as i32 - 128;
                let v = uvs[x + 1] as i32 - 128;
                let r = v * self.rv;
                let g = -u * self.gu - v * self.gv;
                let b = u * self.bu;
                for i in [x, x + 1] {
                    top[i * 4..i * 4 + 4].copy_from_slice(&self.pixel(line0[i], r, g, b));
                    bottom[i * 4..i * 4 + 4].copy_from_slice(&self.pixel(line1[i], r, g, b));
                }
            }
        }
        Some(pixels)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn black_top_white_bottom_with_padded_rows() {
        let src = [16, 16, 2, 2, 235, 235, 3, 3, 128, 128, 4, 4];
        let m = Matrix::new(false, false);
        let result = m.convert(&src, 2, 2, 4, vec![]).unwrap();
        assert_eq!(&result[..4], &[0, 0, 0, 255]);
        assert_eq!(&result[8..12], &[255, 255, 255, 255]);
        assert!(m.convert(&src[..7], 2, 2, 4, vec![]).is_none());
        assert!(m.convert(&src, 3, 2, 4, vec![]).is_none());
        assert!(m.convert(&src, 2, 2, 1, vec![]).is_none());
    }
    #[test]
    fn nv12_padding_after_visible_luma_stays_out_of_chroma() {
        assert_eq!(visible_size((640, 368), (640, 360)), (640, 360));
        assert_eq!(visible_size((640, 360), (1280, 720)), (640, 360));
        let m = Matrix::new(false, false);
        let mut bytes = vec![16; 640 * 368];
        bytes.extend(vec![128; 640 * 184]);
        let result = m.convert(&bytes, 640, 360, 640, vec![]).unwrap();
        assert_eq!(result.len(), 640 * 360 * 4);
        assert!(result
            .as_chunks::<4>()
            .0
            .iter()
            .all(|p| *p == [0, 0, 0, 255]));
    }
    #[test]
    fn red_is_bgrx() {
        let result = Matrix::new(false, false)
            .convert(&[81, 81, 81, 81, 90, 240], 2, 2, 2, vec![])
            .unwrap();
        assert!(result[0] < 5 && result[1] < 5 && result[2] > 248);
    }
}
