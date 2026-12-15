//! ESC/POS byte writer for thermal receipt and label printers (backend plan
//! §4.5, F19-FR-001). 42 or 48 characters wide, LF line endings.

pub const ESC: u8 = 0x1B;
pub const GS: u8 = 0x1D;

#[derive(Debug)]
pub struct EscPos {
    buf: Vec<u8>,
}

impl EscPos {
    #[must_use]
    pub fn new() -> Self {
        Self { buf: Vec::new() }
    }

    /// `ESC @` — initialise.
    pub fn init(&mut self) {
        self.buf.extend_from_slice(&[ESC, b'@']);
    }

    /// `ESC a n` — 0 left, 1 centre, 2 right.
    pub fn align(&mut self, n: u8) {
        self.buf.extend_from_slice(&[ESC, b'a', n]);
    }

    /// `ESC E n` — bold on/off.
    pub fn bold(&mut self, on: bool) {
        self.buf.extend_from_slice(&[ESC, b'E', u8::from(on)]);
    }

    /// A line of text terminated by `LF`.
    pub fn line(&mut self, s: &str) {
        self.buf.extend_from_slice(s.as_bytes());
        self.buf.push(b'\n');
    }

    /// An empty line.
    pub fn blank_line(&mut self) {
        self.buf.push(b'\n');
    }

    /// `GS V 0` — partial cut.
    pub fn cut(&mut self) {
        self.buf.extend_from_slice(&[GS, b'V', 0]);
    }

    /// `ESC p m t1 t2` — kick the cash drawer (pin 2, on/off 25/250 ms).
    pub fn drawer_kick(&mut self) {
        self.buf.extend_from_slice(&[ESC, b'p', 0, 25, 250]);
    }

    /// `GS k 67 n d1..dn` — EAN-13 (13 digits including check digit).
    pub fn barcode_ean13(&mut self, digits: &str) {
        self.buf.extend_from_slice(&[GS, b'k', 67]);
        self.buf.push(digits.len() as u8);
        self.buf.extend_from_slice(digits.as_bytes());
    }

    /// `GS k 73 n d1..dn` — Code 128 (auto subset).
    pub fn barcode_code128(&mut self, data: &str) {
        self.buf.extend_from_slice(&[GS, b'k', 73]);
        self.buf.push(data.len() as u8);
        self.buf.extend_from_slice(data.as_bytes());
    }

    #[must_use]
    pub fn into_bytes(self) -> Vec<u8> {
        self.buf
    }
}

impl Default for EscPos {
    fn default() -> Self {
        Self::new()
    }
}
