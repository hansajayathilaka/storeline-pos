//! Barcode encoding on top of the `barcoders` crate: EAN-13 and Code 128 as
//! module arrays (1 = bar, 0 = space) and as standalone SVG (backend plan
//! §4.5). Internal EAN-13 digits are produced by `sl_domain::barcode`.

use barcoders::sym::code128::Code128;
use barcoders::sym::ean13::EAN13;
use sl_app::error::{AppError, AppResult};

/// EAN-13 modules for a 13-digit code (the check digit is computed).
pub fn ean13_modules(digits: &str) -> AppResult<Vec<u8>> {
    if digits.len() != 13 || !digits.chars().all(|c| c.is_ascii_digit()) {
        return Err(AppError::internal(format!("invalid EAN-13 `{digits}`")));
    }
    let ean = EAN13::new(&digits[..12])
        .map_err(|e| AppError::internal(format!("ean-13 {digits}: {e}")))?;
    Ok(ean.encode())
}

/// Code 128 modules for arbitrary alphanumeric data (subset B).
pub fn code128_modules(data: &str) -> AppResult<Vec<u8>> {
    // U+0181 switches to character set B.
    let prefixed = format!("\u{0181}{data}");
    let code =
        Code128::new(&prefixed).map_err(|e| AppError::internal(format!("code-128 {data}: {e}")))?;
    Ok(code.encode())
}

/// A standalone SVG of a module array (foreground black, background white).
pub fn modules_svg(modules: &[u8], height: u32, xdim: u32) -> String {
    let width = modules.len() as u32 * xdim;
    let mut rects = String::new();
    for (i, &m) in modules.iter().enumerate() {
        if m == 1 {
            rects.push_str(&format!(
                "<rect x=\"{}\" y=\"0\" width=\"{xdim}\" height=\"{height}\" fill=\"#000\"/>",
                i as u32 * xdim
            ));
        }
    }
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {width} {height}\">\
         <rect x=\"0\" y=\"0\" width=\"{width}\" height=\"{height}\" fill=\"#fff\"/>{rects}</svg>"
    )
}
