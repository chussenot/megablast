//! Dependency-free PNG writer for the snapshot tool (the spec's
//! dependency budget rules out pulling in an image crate for one
//! function). Writes 8-bit RGBA, non-interlaced, every row "Sub"-filtered
//! and compressed with a single fixed-Huffman deflate block whose only
//! back-references are byte runs (distance 1). Game frames are mostly
//! flat color, which Sub turns into long zero runs, so a 600x800 frame
//! typically lands well under 100 KB instead of ~1.9 MB stored.

/// Encodes `rgba` (`width * height * 4` bytes, rows top-down) as a PNG.
pub fn encode_rgba(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    assert_eq!(
        rgba.len(),
        width as usize * height as usize * 4,
        "rgba buffer does not match {width}x{height}"
    );
    let mut out = Vec::new();
    out.extend_from_slice(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]);

    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    // Bit depth 8, color type 6 (RGBA), deflate, adaptive filtering, no
    // interlace.
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
    write_chunk(&mut out, b"IHDR", &ihdr);
    write_chunk(&mut out, b"IDAT", &zlib(&sub_filtered(width, height, rgba)));
    write_chunk(&mut out, b"IEND", &[]);
    out
}

/// Prefixes each row with filter type 1 (Sub): every byte minus the byte
/// one pixel to its left.
fn sub_filtered(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    let row = width as usize * 4;
    let mut out = Vec::with_capacity((row + 1) * height as usize);
    for r in rgba.chunks_exact(row) {
        out.push(1);
        for i in 0..row {
            let left = if i >= 4 { r[i - 4] } else { 0 };
            out.push(r[i].wrapping_sub(left));
        }
    }
    out
}

fn write_chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    let start = out.len();
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    let crc = crc32(&out[start..]);
    out.extend_from_slice(&crc.to_be_bytes());
}

const CRC_TABLE: [u32; 256] = {
    let mut table = [0u32; 256];
    let mut n = 0;
    while n < 256 {
        let mut c = n as u32;
        let mut k = 0;
        while k < 8 {
            c = if c & 1 != 0 {
                0xEDB8_8320 ^ (c >> 1)
            } else {
                c >> 1
            };
            k += 1;
        }
        table[n] = c;
        n += 1;
    }
    table
};

fn crc32(data: &[u8]) -> u32 {
    let mut c = 0xFFFF_FFFFu32;
    for &b in data {
        c = CRC_TABLE[((c ^ b as u32) & 0xFF) as usize] ^ (c >> 8);
    }
    c ^ 0xFFFF_FFFF
}

fn adler32(data: &[u8]) -> u32 {
    const MOD: u32 = 65_521;
    let (mut a, mut b) = (1u32, 0u32);
    for chunk in data.chunks(5552) {
        for &x in chunk {
            a += x as u32;
            b += a;
        }
        a %= MOD;
        b %= MOD;
    }
    (b << 16) | a
}

/// zlib stream: header, one fixed-Huffman deflate block, Adler-32.
fn zlib(data: &[u8]) -> Vec<u8> {
    let mut bits = BitWriter::default();
    // CMF 0x78 (deflate, 32K window), FLG 0x01 (check bits, fastest).
    bits.bytes.extend_from_slice(&[0x78, 0x01]);
    bits.put(1, 1); // BFINAL
    bits.put(1, 2); // BTYPE = 01, fixed Huffman
    let mut i = 0;
    while i < data.len() {
        let run = if i > 0 {
            data[i..]
                .iter()
                .take(258)
                .take_while(|&&b| b == data[i - 1])
                .count()
        } else {
            0
        };
        if run >= 3 {
            bits.length(run);
            bits.put_huffman(0, 5); // distance code 0 = distance 1
            i += run;
        } else {
            bits.literal(data[i] as u16);
            i += 1;
        }
    }
    bits.literal(256); // end of block
    let mut out = bits.finish();
    out.extend_from_slice(&adler32(data).to_be_bytes());
    out
}

/// LSB-first bit packer, as deflate wants.
#[derive(Default)]
struct BitWriter {
    bytes: Vec<u8>,
    acc: u32,
    n: u32,
}

/// Deflate length codes 257..=285: (base length, extra bits).
const LENGTHS: [(u16, u32); 29] = [
    (3, 0),
    (4, 0),
    (5, 0),
    (6, 0),
    (7, 0),
    (8, 0),
    (9, 0),
    (10, 0),
    (11, 1),
    (13, 1),
    (15, 1),
    (17, 1),
    (19, 2),
    (23, 2),
    (27, 2),
    (31, 2),
    (35, 3),
    (43, 3),
    (51, 3),
    (59, 3),
    (67, 4),
    (83, 4),
    (99, 4),
    (115, 4),
    (131, 5),
    (163, 5),
    (195, 5),
    (227, 5),
    (258, 0),
];

impl BitWriter {
    /// Appends the low `n` bits of `v`, least significant first.
    fn put(&mut self, v: u32, n: u32) {
        self.acc |= v << self.n;
        self.n += n;
        while self.n >= 8 {
            self.bytes.push(self.acc as u8);
            self.acc >>= 8;
            self.n -= 8;
        }
    }

    /// Huffman codes are defined most significant bit first.
    fn put_huffman(&mut self, code: u32, n: u32) {
        self.put(code.reverse_bits() >> (32 - n), n);
    }

    /// Literal/length symbol in the fixed Huffman code (RFC 1951 3.2.6).
    fn literal(&mut self, sym: u16) {
        let s = sym as u32;
        match sym {
            0..=143 => self.put_huffman(0x30 + s, 8),
            144..=255 => self.put_huffman(0x190 + s - 144, 9),
            256..=279 => self.put_huffman(s - 256, 7),
            _ => self.put_huffman(0xC0 + s - 280, 8),
        }
    }

    /// A match length in 3..=258.
    fn length(&mut self, len: usize) {
        let len = len as u16;
        let idx = LENGTHS
            .iter()
            .rposition(|&(base, _)| base <= len)
            .expect("length >= 3");
        let (base, extra) = LENGTHS[idx];
        self.literal(257 + idx as u16);
        if extra > 0 {
            self.put((len - base) as u32, extra);
        }
    }

    fn finish(mut self) -> Vec<u8> {
        if self.n > 0 {
            self.bytes.push(self.acc as u8);
        }
        self.bytes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Test-only inflater for exactly what `zlib` emits (one fixed-Huffman
    /// block), so the encoder is checked by a round trip, not by trust.
    fn inflate_fixed(z: &[u8]) -> Vec<u8> {
        assert_eq!(&z[..2], &[0x78, 0x01]);
        let data = &z[2..z.len() - 4];
        let mut pos = 0usize; // bit position
        let bit = |pos: &mut usize| {
            let b = (data[*pos / 8] >> (*pos % 8)) & 1;
            *pos += 1;
            b as u32
        };
        let bits = |pos: &mut usize, n: u32| (0..n).fold(0, |v, i| v | (bit(pos) << i));
        let huff = |pos: &mut usize, n: u32| {
            let mut v = 0;
            for _ in 0..n {
                let b = (data[*pos / 8] >> (*pos % 8)) & 1;
                *pos += 1;
                v = (v << 1) | b as u32;
            }
            v
        };
        assert_eq!(bits(&mut pos, 1), 1, "BFINAL");
        assert_eq!(bits(&mut pos, 2), 1, "BTYPE fixed");
        let mut out: Vec<u8> = Vec::new();
        loop {
            let mut code = huff(&mut pos, 7);
            let sym = if code <= 0x17 {
                256 + code
            } else {
                code = (code << 1) | huff(&mut pos, 1);
                if (0x30..=0xBF).contains(&code) {
                    code - 0x30
                } else if (0xC0..=0xC7).contains(&code) {
                    280 + code - 0xC0
                } else {
                    code = (code << 1) | huff(&mut pos, 1);
                    144 + code - 0x190
                }
            };
            match sym {
                0..=255 => out.push(sym as u8),
                256 => break,
                _ => {
                    let (base, extra) = LENGTHS[(sym - 257) as usize];
                    let len = base as u32 + bits(&mut pos, extra);
                    let dist_code = huff(&mut pos, 5);
                    assert_eq!(dist_code, 0, "encoder only emits distance 1");
                    for _ in 0..len {
                        let b = *out.last().expect("match after a literal");
                        out.push(b);
                    }
                }
            }
        }
        let expected = u32::from_be_bytes(z[z.len() - 4..].try_into().unwrap());
        assert_eq!(adler32(&out), expected, "adler32 mismatch");
        out
    }

    #[test]
    fn zlib_round_trips_literals_and_runs() {
        let mut data = vec![7u8; 1000];
        data.extend(0..=255u8);
        data.extend([1, 1, 1, 2, 2, 9, 9, 9, 9, 9]);
        data.extend(std::iter::repeat_n(0u8, 70_000));
        assert_eq!(inflate_fixed(&zlib(&data)), data);
        assert_eq!(inflate_fixed(&zlib(&[])), Vec::<u8>::new());
    }

    #[test]
    fn known_checksums() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        assert_eq!(adler32(b"Wikipedia"), 0x11E6_0398);
    }

    #[test]
    fn png_has_valid_structure_and_decodes_back() {
        let (w, h) = (3u32, 2u32);
        let rgba: Vec<u8> = (0..w * h * 4).map(|i| (i * 37 % 251) as u8).collect();
        let png = encode_rgba(w, h, &rgba);
        assert_eq!(&png[..8], &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]);
        assert_eq!(&png[12..16], b"IHDR");
        assert_eq!(u32::from_be_bytes(png[16..20].try_into().unwrap()), w);
        assert_eq!(u32::from_be_bytes(png[20..24].try_into().unwrap()), h);
        assert!(png.ends_with(&[0, 0, 0, 0, b'I', b'E', b'N', b'D', 0xAE, 0x42, 0x60, 0x82]));

        // Undo zlib + the Sub filter and compare pixels.
        let idat_len = u32::from_be_bytes(png[33..37].try_into().unwrap()) as usize;
        assert_eq!(&png[37..41], b"IDAT");
        let raw = inflate_fixed(&png[41..41 + idat_len]);
        let row = w as usize * 4;
        let mut pixels = Vec::new();
        for r in raw.chunks_exact(row + 1) {
            assert_eq!(r[0], 1, "Sub filter");
            let start = pixels.len();
            for i in 0..row {
                let left = if i >= 4 { pixels[start + i - 4] } else { 0u8 };
                pixels.push(r[1 + i].wrapping_add(left));
            }
        }
        assert_eq!(pixels, rgba);
    }

    #[test]
    fn flat_frames_compress_well() {
        let rgba: Vec<u8> = [5u8, 5, 13, 255].repeat(600 * 800);
        let png = encode_rgba(600, 800, &rgba);
        assert!(png.len() < 40_000, "{} bytes", png.len());
    }
}
