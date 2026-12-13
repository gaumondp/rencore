//! Byte reader with the semantics REncore needs from the original Qt
//! `QDataStream` + `QBuffer` pair:
//!
//! * integers are read in the byte order chosen after the magic string,
//! * a read past the end returns 0 and does not move the position,
//! * `skip` with a negative count does nothing,
//! * `seek` beyond the end of the data fails and does not move the position.

/// Cursor over an in-memory Encore file.
#[derive(Debug, Clone)]
pub struct Reader<'a> {
    buf: &'a [u8],
    pos: usize,
    little_endian: bool,
}

impl<'a> Reader<'a> {
    /// Creates a reader at position 0. Integers are big-endian until
    /// [`Reader::set_little_endian`] is called, like `QDataStream`.
    pub fn new(buf: &'a [u8]) -> Self {
        Self {
            buf,
            pos: 0,
            little_endian: false,
        }
    }

    /// Selects the byte order used by the multi-byte reads.
    pub fn set_little_endian(&mut self, little_endian: bool) {
        self.little_endian = little_endian;
    }

    /// Current position in bytes from the start of the data.
    pub fn pos(&self) -> usize {
        self.pos
    }

    /// Total size of the data in bytes.
    pub fn len(&self) -> usize {
        self.buf.len()
    }

    /// True when the data is empty.
    pub fn is_empty(&self) -> bool {
        self.buf.is_empty()
    }

    /// True when no byte is left to read.
    pub fn at_end(&self) -> bool {
        self.pos >= self.buf.len()
    }

    /// Moves to an absolute position. Returns false and stays in place when
    /// `pos` is beyond the end of the data (the end itself is allowed).
    pub fn seek(&mut self, pos: i64) -> bool {
        if pos < 0 || pos as usize > self.buf.len() {
            return false;
        }
        self.pos = pos as usize;
        true
    }

    /// Skips `n` bytes, or as many as are left. Negative counts do nothing.
    pub fn skip(&mut self, n: i64) {
        if n <= 0 {
            return;
        }
        self.pos = self.pos.saturating_add(n as usize).min(self.buf.len());
    }

    /// Reads `N` bytes, or returns `None` (without moving) if fewer are left.
    fn take<const N: usize>(&mut self) -> Option<[u8; N]> {
        let end = self.pos.checked_add(N)?;
        let bytes = self.buf.get(self.pos..end)?;
        self.pos = end;
        Some(bytes.try_into().expect("slice length equals N"))
    }

    /// Reads an unsigned byte; 0 past the end.
    pub fn u8(&mut self) -> u8 {
        self.take::<1>().map_or(0, |b| b[0])
    }

    /// Reads a signed byte; 0 past the end.
    pub fn i8(&mut self) -> i8 {
        self.u8() as i8
    }

    /// Reads an unsigned 16-bit integer; 0 past the end.
    pub fn u16(&mut self) -> u16 {
        let le = self.little_endian;
        self.take::<2>().map_or(0, |b| {
            if le {
                u16::from_le_bytes(b)
            } else {
                u16::from_be_bytes(b)
            }
        })
    }

    /// Reads a signed 16-bit integer; 0 past the end.
    pub fn i16(&mut self) -> i16 {
        self.u16() as i16
    }

    /// Reads an unsigned 32-bit integer; 0 past the end.
    pub fn u32(&mut self) -> u32 {
        let le = self.little_endian;
        self.take::<4>().map_or(0, |b| {
            if le {
                u32::from_le_bytes(b)
            } else {
                u32::from_be_bytes(b)
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn big_endian_by_default() {
        let mut r = Reader::new(&[0x12, 0x34, 0x00, 0x00, 0x00, 0x05]);
        assert_eq!(r.u16(), 0x1234);
        assert_eq!(r.u32(), 5);
    }

    #[test]
    fn little_endian_when_selected() {
        let mut r = Reader::new(&[0x34, 0x12, 0x05, 0x00, 0x00, 0x00]);
        r.set_little_endian(true);
        assert_eq!(r.u16(), 0x1234);
        assert_eq!(r.u32(), 5);
    }

    #[test]
    fn read_past_end_gives_zero_and_keeps_position() {
        let mut r = Reader::new(&[0xAB]);
        assert_eq!(r.u16(), 0);
        assert_eq!(r.pos(), 0);
        assert_eq!(r.u8(), 0xAB);
        assert_eq!(r.u8(), 0);
        assert!(r.at_end());
    }

    #[test]
    fn skip_is_clamped_and_ignores_negative_counts() {
        let mut r = Reader::new(&[1, 2, 3]);
        r.skip(-5);
        assert_eq!(r.pos(), 0);
        r.skip(100);
        assert_eq!(r.pos(), 3);
    }

    #[test]
    fn seek_fails_beyond_end_but_allows_the_end() {
        let mut r = Reader::new(&[1, 2, 3]);
        assert!(r.seek(3));
        assert!(!r.seek(4));
        assert_eq!(r.pos(), 3);
        assert!(!r.seek(-1));
    }

    #[test]
    fn signed_reads_reinterpret_bits() {
        let mut r = Reader::new(&[0xFF, 0xFE, 0xFF]);
        assert_eq!(r.i8(), -1);
        r.set_little_endian(true);
        assert_eq!(r.i16(), -2);
    }
}
