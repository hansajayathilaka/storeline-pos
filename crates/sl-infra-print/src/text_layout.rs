//! Fixed-width text helpers: display width, padding, truncation and money/qty
//! formatting (backend plan §4.5). Width is measured in characters, so Sinhala
//! and other multi-byte text is counted per glyph, not per byte.

/// Display width in fixed-width cells: one cell per character.
pub fn display_width(s: &str) -> usize {
    s.chars().count()
}

/// Truncate `s` to at most `width` cells.
pub fn truncate(s: &str, width: usize) -> String {
    if display_width(s) <= width {
        s.to_string()
    } else {
        s.chars().take(width).collect()
    }
}

/// Right-aligned field of exactly `width` cells.
pub fn pad_right(s: &str, width: usize) -> String {
    let mut out = truncate(s, width);
    while display_width(&out) < width {
        out.push(' ');
    }
    out
}

/// Left-aligned field of exactly `width` cells.
pub fn pad_left(s: &str, width: usize) -> String {
    let s = truncate(s, width);
    let pad = width.saturating_sub(display_width(&s));
    format!("{}{}", " ".repeat(pad), s)
}

/// Centred field of exactly `width` cells.
pub fn center(s: &str, width: usize) -> String {
    let s = truncate(s, width);
    let total = width.saturating_sub(display_width(&s));
    let left = total / 2;
    let right = total - left;
    format!("{}{}{}", " ".repeat(left), s, " ".repeat(right))
}

fn group_thousands(n: u64) -> String {
    let digits = n.to_string();
    let len = digits.len();
    let mut out = String::with_capacity(len + len / 3);
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (len - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// `1,234.50` with a leading `-` for negatives (data-conventions §1).
pub fn format_money(cents: i64) -> String {
    let negative = cents < 0;
    let abs = cents.unsigned_abs();
    let rupees = abs / 100;
    let rem = abs % 100;
    let sign = if negative { "-" } else { "" };
    format!("{sign}{}.{rem:02}", group_thousands(rupees))
}

/// Quantity in thousandths; trailing zeros on the fraction are dropped, so
/// `5000` → `5` and `1250` → `1.25`.
pub fn format_qty(thousandths: i64) -> String {
    let negative = thousandths < 0;
    let abs = thousandths.unsigned_abs();
    let whole = abs / 1000;
    let frac = abs % 1000;
    let mut out = group_thousands(whole);
    if frac != 0 {
        let mut f = format!("{frac:03}");
        while f.ends_with('0') {
            f.pop();
        }
        out.push('.');
        out.push_str(&f);
    }
    if negative { format!("-{out}") } else { out }
}

/// A money amount right-aligned in `width` cells (`1,234.50`).
pub fn money_column(cents: i64, width: usize) -> String {
    pad_left(&format_money(cents), width)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn money_formats_with_thousands_and_cents() {
        assert_eq!(format_money(0), "0.00");
        assert_eq!(format_money(123450), "1,234.50");
        assert_eq!(format_money(3850000), "38,500.00");
        assert_eq!(format_money(-123450), "-1,234.50");
    }

    #[test]
    fn qty_drops_trailing_zeros() {
        assert_eq!(format_qty(5000), "5");
        assert_eq!(format_qty(1000), "1");
        assert_eq!(format_qty(1250), "1.25");
        assert_eq!(format_qty(1500), "1.5");
        assert_eq!(format_qty(0), "0");
        assert_eq!(format_qty(-2500), "-2.5");
    }

    #[test]
    fn columns_pad_and_truncate() {
        assert_eq!(pad_right("AB", 5), "AB   ");
        assert_eq!(pad_left("7", 4), "   7");
        assert_eq!(truncate("ABCDEF", 3), "ABC");
        assert_eq!(center("X", 5), "  X  ");
    }
}
