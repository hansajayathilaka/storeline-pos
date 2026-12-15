//! ESC/P byte writer for dot-matrix text mode (backend plan §4.5, F19-FR-001).
//!
//! The page model is `columns ∈ {80, 100, 136}` and a caller-chosen
//! `lines_per_page`; page breaks are explicit [`Escp::form_feed`].

pub const ESC: u8 = 0x1B;
/// Condensed on.
pub const SI: u8 = 0x0F;
/// Condensed off.
pub const DC2: u8 = 0x12;
/// Form feed.
pub const FF: u8 = 0x0C;

#[derive(Debug, Default)]
pub struct Escp {
    buf: Vec<u8>,
}

impl Escp {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// `ESC @` — initialise.
    pub fn init(&mut self) {
        self.buf.extend_from_slice(&[ESC, b'@']);
    }

    /// `SI` — condensed on.
    pub fn condensed_on(&mut self) {
        self.buf.push(SI);
    }

    /// `DC2` — condensed off.
    pub fn condensed_off(&mut self) {
        self.buf.push(DC2);
    }

    /// `ESC W n` — double width on/off.
    pub fn double_width(&mut self, on: bool) {
        self.buf.extend_from_slice(&[ESC, b'W', u8::from(on)]);
    }

    /// `ESC E n` — bold on/off.
    pub fn bold(&mut self, on: bool) {
        self.buf.extend_from_slice(&[ESC, b'E', u8::from(on)]);
    }

    /// `ESC 2` — default (1/6") line spacing.
    pub fn line_spacing_default(&mut self) {
        self.buf.extend_from_slice(&[ESC, b'2']);
    }

    /// A form feed (start a new page).
    pub fn form_feed(&mut self) {
        self.buf.push(FF);
    }

    /// A line of text terminated by `CR LF`.
    pub fn line(&mut self, s: &str) {
        self.buf.extend_from_slice(s.as_bytes());
        self.buf.extend_from_slice(b"\r\n");
    }

    /// An empty line.
    pub fn blank_line(&mut self) {
        self.buf.extend_from_slice(b"\r\n");
    }

    #[must_use]
    pub fn into_bytes(self) -> Vec<u8> {
        self.buf
    }
}
