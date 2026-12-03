const ECC_M_CODEWORDS: [i32; 41] = [
    -1, 10, 16, 26, 18, 24, 16, 18, 22, 22, 26, 30, 22, 22, 24, 24, 28, 28, 26, 26, 26, 26, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28,
    28, 28, 28, 28, 28, 28, 28, 28, 28,
];
const ECC_M_BLOCKS: [i32; 41] = [
    -1, 1, 1, 1, 2, 2, 4, 4, 4, 5, 5, 5, 8, 9, 9, 10, 10, 11, 13, 14, 16, 17, 17, 18, 20, 21, 23, 25, 26, 28, 29, 31, 33, 35, 37, 38,
    40, 43, 45, 47, 49,
];

fn gf_mul(x: u32, y: u32) -> u32 {
    let mut z: u32 = 0;
    for i in (0..8).rev() {
        z = (z << 1) ^ ((z >> 7) * 0x11D);
        z ^= ((y >> i) & 1) * x;
    }
    z
}

fn rs_divisor(degree: usize) -> Vec<u32> {
    let mut result = vec![0u32; degree - 1];
    result.push(1);
    let mut root = 1;
    for _ in 0..degree {
        for j in 0..degree {
            result[j] = gf_mul(result[j], root);
            if j + 1 < degree {
                result[j] ^= result[j + 1];
            }
        }
        root = gf_mul(root, 0x02);
    }
    result
}

fn rs_remainder(data: &[u32], divisor: &[u32]) -> Vec<u32> {
    let mut result = vec![0u32; divisor.len()];
    for &b in data {
        let factor = b ^ result.remove(0);
        result.push(0);
        for (i, &coef) in divisor.iter().enumerate() {
            result[i] ^= gf_mul(coef, factor);
        }
    }
    result
}

fn raw_modules(ver: i32) -> i32 {
    let mut result = (16 * ver + 128) * ver + 64;
    if ver >= 2 {
        let n = ver / 7 + 2;
        result -= (25 * n - 10) * n - 55;
        if ver >= 7 {
            result -= 36;
        }
    }
    result
}

fn data_codewords(ver: i32) -> i32 {
    raw_modules(ver) / 8 - ECC_M_CODEWORDS[ver as usize] * ECC_M_BLOCKS[ver as usize]
}

fn align_positions(ver: i32, size: i32) -> Vec<i32> {
    if ver == 1 {
        return vec![];
    }
    let n = ver / 7 + 2;
    let step = (ver * 8 + n * 3 + 5) / (n * 4 - 4) * 2;
    let mut result: Vec<i32> = (0..n - 1).map(|i| size - 7 - i * step).collect();
    result.push(6);
    result.reverse();
    result
}

pub struct Qr {
    pub version: i32,
    pub size: i32,
    pub mask: i32,
    modules: Vec<Vec<bool>>,
    function: Vec<Vec<bool>>,
}

impl Qr {
    pub fn new(data: &[u8], mask: i32) -> Result<Qr, String> {
        let mut found = None;
        for ver in 1..41 {
            let cc = if ver <= 9 { 8 } else { 16 };
            if 4 + cc + (data.len() as i64) * 8 <= (data_codewords(ver) as i64) * 8 {
                found = Some((ver, cc));
                break;
            }
        }
        let (ver, cc) = found.ok_or_else(|| "data too long for a QR code".to_string())?;
        let size = ver * 4 + 17;
        let mut bits: Vec<u8> = Vec::new();
        fn put(bits: &mut Vec<u8>, val: u32, n: i32) {
            for i in (0..n).rev() {
                bits.push(((val >> i) & 1) as u8);
            }
        }
        put(&mut bits, 4, 4);
        put(&mut bits, data.len() as u32, cc as i32);
        for &b in data {
            put(&mut bits, b as u32, 8);
        }
        let cap = (data_codewords(ver) * 8) as usize;
        let term = std::cmp::min(4, cap as i32 - bits.len() as i32);
        put(&mut bits, 0, term);
        let pad_bits = ((8 - bits.len() % 8) % 8) as i32;
        put(&mut bits, 0, pad_bits);
        let mut pad = 0xECu32;
        while bits.len() < cap {
            put(&mut bits, pad, 8);
            pad ^= 0xEC ^ 0x11;
        }
        let words: Vec<u32> = bits.chunks(8).map(|c| c.iter().fold(0u32, |a, &b| (a << 1) | b as u32)).collect();
        let s = size as usize;
        let mut q = Qr { version: ver, size, mask: 0, modules: vec![vec![false; s]; s], function: vec![vec![false; s]; s] };
        q.draw_functions();
        let inter = q.interleave(&words);
        q.draw_codewords(&inter);
        let mut mask = mask;
        if mask < 0 {
            let mut best: Option<(i64, i32)> = None;
            for m in 0..8 {
                q.apply_mask(m);
                q.draw_format(m);
                let p = q.penalty();
                if best.map(|b| p < b.0).unwrap_or(true) {
                    best = Some((p, m));
                }
                q.apply_mask(m);
            }
            mask = best.unwrap().1;
        }
        q.mask = mask;
        q.apply_mask(mask);
        q.draw_format(mask);
        Ok(q)
    }

    fn set(&mut self, x: i32, y: i32, dark: bool) {
        self.modules[y as usize][x as usize] = dark;
        self.function[y as usize][x as usize] = true;
    }

    fn draw_functions(&mut self) {
        let s = self.size;
        for i in 0..s {
            self.set(6, i, i % 2 == 0);
            self.set(i, 6, i % 2 == 0);
        }
        for (cx, cy) in [(3, 3), (s - 4, 3), (3, s - 4)] {
            for dy in -4..5 {
                for dx in -4..5 {
                    let (xx, yy) = (cx + dx, cy + dy);
                    if 0 <= xx && xx < s && 0 <= yy && yy < s {
                        let d = std::cmp::max(dx.abs(), dy.abs());
                        self.set(xx, yy, d != 2 && d != 4);
                    }
                }
            }
        }
        let pos = align_positions(self.version, s);
        let n = pos.len();
        for i in 0..n {
            for j in 0..n {
                if (i == 0 && j == 0) || (i == 0 && j == n - 1) || (i == n - 1 && j == 0) {
                    continue;
                }
                for dy in -2..3 {
                    for dx in -2..3 {
                        self.set(pos[i] + dx, pos[j] + dy, std::cmp::max(dx.abs(), dy.abs()) != 1);
                    }
                }
            }
        }
        self.draw_format(0);
        if self.version >= 7 {
            let mut rem = self.version;
            for _ in 0..12 {
                rem = (rem << 1) ^ ((rem >> 11) * 0x1F25);
            }
            let b = self.version << 12 | rem;
            for i in 0..18 {
                let bit = (b >> i) & 1 == 1;
                let a = s - 11 + i % 3;
                let c = i / 3;
                self.set(a, c, bit);
                self.set(c, a, bit);
            }
        }
    }

    fn draw_format(&mut self, mask: i32) {
        let data = mask;
        let mut rem = data;
        for _ in 0..10 {
            rem = (rem << 1) ^ ((rem >> 9) * 0x537);
        }
        let b = (data << 10 | rem) ^ 0x5412;
        let s = self.size;
        let bit = |i: i32| (b >> i) & 1 == 1;
        for i in 0..6 {
            self.set(8, i, bit(i));
        }
        self.set(8, 7, bit(6));
        self.set(8, 8, bit(7));
        self.set(7, 8, bit(8));
        for i in 9..15 {
            self.set(14 - i, 8, bit(i));
        }
        for i in 0..8 {
            self.set(s - 1 - i, 8, bit(i));
        }
        for i in 8..15 {
            self.set(8, s - 15 + i, bit(i));
        }
        self.set(8, s - 8, true);
    }

    fn interleave(&self, data: &[u32]) -> Vec<u32> {
        let ver = self.version as usize;
        let nblocks = ECC_M_BLOCKS[ver] as usize;
        let ecclen = ECC_M_CODEWORDS[ver] as usize;
        let raw = (raw_modules(self.version) / 8) as usize;
        let nshort = nblocks - raw % nblocks;
        let shortlen = raw / nblocks;
        let div = rs_divisor(ecclen);
        let mut blocks: Vec<Vec<u32>> = Vec::new();
        let mut k = 0usize;
        for i in 0..nblocks {
            let n = shortlen - ecclen + if i < nshort { 0 } else { 1 };
            let end = std::cmp::min(k + n, data.len());
            let mut dat: Vec<u32> = data[std::cmp::min(k, data.len())..end].to_vec();
            k += n;
            let ecc = rs_remainder(&dat, &div);
            if i < nshort {
                dat.push(0);
            }
            dat.extend(ecc);
            blocks.push(dat);
        }
        let mut out = Vec::new();
        for i in 0..blocks[0].len() {
            for (j, blk) in blocks.iter().enumerate() {
                if i != shortlen - ecclen || j >= nshort {
                    out.push(blk[i]);
                }
            }
        }
        out
    }

    fn draw_codewords(&mut self, data: &[u32]) {
        let s = self.size;
        let mut i: usize = 0;
        let mut right = s - 1;
        while right >= 1 {
            if right == 6 {
                right = 5;
            }
            for vert in 0..s {
                for j in 0..2 {
                    let x = right - j;
                    let upward = ((right + 1) & 2) == 0;
                    let y = if upward { s - 1 - vert } else { vert };
                    if !self.function[y as usize][x as usize] && i < data.len() * 8 {
                        self.modules[y as usize][x as usize] = (data[i >> 3] >> (7 - (i & 7))) & 1 == 1;
                        i += 1;
                    }
                }
            }
            right -= 2;
        }
    }

    fn apply_mask(&mut self, mask: i32) {
        let f = |x: i32, y: i32| -> bool {
            match mask {
                0 => (x + y) % 2 == 0,
                1 => y % 2 == 0,
                2 => x % 3 == 0,
                3 => (x + y) % 3 == 0,
                4 => (x / 3 + y / 2) % 2 == 0,
                5 => x * y % 2 + x * y % 3 == 0,
                6 => (x * y % 2 + x * y % 3) % 2 == 0,
                _ => ((x + y) % 2 + x * y % 3) % 2 == 0,
            }
        };
        for y in 0..self.size {
            for x in 0..self.size {
                if !self.function[y as usize][x as usize] && f(x, y) {
                    let v = &mut self.modules[y as usize][x as usize];
                    *v = !*v;
                }
            }
        }
    }

    fn finder_count(h: &[i64; 7]) -> i64 {
        let n = h[1];
        let core = n > 0 && h[2] == n && h[4] == n && h[5] == n && h[3] == n * 3;
        (if core && h[0] >= n * 4 && h[6] >= n { 1 } else { 0 }) + (if core && h[6] >= n * 4 && h[0] >= n { 1 } else { 0 })
    }

    fn finder_add(&self, run: i64, h: &mut [i64; 7]) {
        let mut run = run;
        if h[0] == 0 {
            run += self.size as i64;
        }
        for i in (1..7).rev() {
            h[i] = h[i - 1];
        }
        h[0] = run;
    }

    fn finder_end(&self, color: bool, run: i64, h: &mut [i64; 7]) -> i64 {
        let mut run = run;
        if color {
            self.finder_add(run, h);
            run = 0;
        }
        run += self.size as i64;
        self.finder_add(run, h);
        Self::finder_count(h)
    }

    fn penalty(&self) -> i64 {
        let s = self.size as usize;
        let m = &self.modules;
        let mut result: i64 = 0;
        let cols: Vec<Vec<bool>> = (0..s).map(|x| (0..s).map(|y| m[y][x]).collect()).collect();
        for line in [m, &cols] {
            for row in line.iter() {
                let mut color = false;
                let mut run: i64 = 0;
                let mut h = [0i64; 7];
                for &v in row.iter() {
                    if v == color {
                        run += 1;
                        if run == 5 {
                            result += 3;
                        } else if run > 5 {
                            result += 1;
                        }
                    } else {
                        self.finder_add(run, &mut h);
                        if !color {
                            result += Self::finder_count(&h) * 40;
                        }
                        color = v;
                        run = 1;
                    }
                }
                result += self.finder_end(color, run, &mut h) * 40;
            }
        }
        for y in 0..s - 1 {
            for x in 0..s - 1 {
                let c = m[y][x];
                if c == m[y][x + 1] && c == m[y + 1][x] && c == m[y + 1][x + 1] {
                    result += 3;
                }
            }
        }
        let dark: i64 = m.iter().map(|r| r.iter().filter(|&&v| v).count() as i64).sum();
        let total = (s * s) as i64;
        let k = ((dark * 20 - total * 10).abs() + total - 1).div_euclid(total) - 1;
        result += k * 10;
        result
    }

    pub fn rows(&self) -> Vec<String> {
        self.modules.iter().map(|r| r.iter().map(|&v| if v { '1' } else { '0' }).collect()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};

    fn digest(q: &Qr) -> String {
        let h = Sha256::digest(q.rows().join("\n").as_bytes());
        h.iter().map(|b| format!("{:02x}", b)).collect::<String>()[..16].to_string()
    }

    #[test]
    fn matches_reference_codes() {
        let q = Qr::new(b"WIFI:T:WPA;S:Home;P:secret123;;", -1).unwrap();
        assert_eq!((q.version, q.mask, q.size), (3, 6, 29));
        assert_eq!(digest(&q), "43cc90105a5d9db1");
        let q = Qr::new(b"WIFI:T:nopass;S:Cafe;;", -1).unwrap();
        assert_eq!((q.version, q.mask, q.size), (2, 2, 25));
        assert_eq!(digest(&q), "a2eec3c772d48e5a");
    }

    #[test]
    fn structure() {
        let q = Qr::new(&[b'x'; 150], -1).unwrap();
        assert!(q.version >= 7);
        let rows = q.rows();
        let s = q.size as usize;
        assert_eq!(rows.len(), s);
        let finder = ["1111111", "1000001", "1011101", "1011101", "1011101", "1000001", "1111111"];
        for y in 0..7 {
            assert_eq!(&rows[y][..7], finder[y]);
            assert_eq!(&rows[y][s - 7..], finder[y]);
            assert_eq!(&rows[s - 7 + y][..7], finder[y]);
        }
        let timing: String = (8..s - 8).map(|i| if i % 2 == 0 { '1' } else { '0' }).collect();
        assert_eq!(&rows[6][8..s - 8], timing);
        assert!(Qr::new(&[b'y'; 3000], -1).is_err());
    }
}
