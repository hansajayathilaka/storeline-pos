//! Report files (F18-FR-002): CSV text and XLSX workbooks.
//!
//! Both writers take the same [`ReportTable`] the screen shows, so the totals of
//! an export match the screen (F18-AC-003). Amounts are formatted from integers
//! (cents, thousandths, basis points), never through floating point (rule 4).
//!
//! The XLSX file is a zip archive of plain XML parts. The entries are stored
//! without compression, which every spreadsheet program reads; the CRC-32 of each
//! entry comes from `crc32fast`.

use sl_app::render::{ReportTable, ReportTableCell, ReportTableKind};

/// `value` with `places` decimals, from integers: `decimal(1234, 2)` is `12.34`.
pub fn decimal(value: i64, places: u32) -> String {
    let scale = 10u64.pow(places);
    let abs = value.unsigned_abs();
    let sign = if value < 0 { "-" } else { "" };
    let whole = abs / scale;
    let frac = abs % scale;
    if places == 0 {
        format!("{sign}{whole}")
    } else {
        format!("{sign}{whole}.{frac:0width$}", width = places as usize)
    }
}

/// The text of one cell as a CSV field, before quoting.
fn cell_text(cell: &ReportTableCell, kind: ReportTableKind) -> String {
    match cell {
        ReportTableCell::Empty => String::new(),
        ReportTableCell::Text(t) => t.clone(),
        ReportTableCell::Int(v) => match kind {
            ReportTableKind::Money => decimal(*v, 2),
            ReportTableKind::Qty => decimal(*v, 3),
            ReportTableKind::Pct => decimal(*v, 2),
            ReportTableKind::Int | ReportTableKind::Text | ReportTableKind::Date => v.to_string(),
        },
    }
}

/// A CSV field, quoted when it holds a comma, a quote or a line break.
fn csv_field(text: &str) -> String {
    if text.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text.to_string()
    }
}

fn csv_line(fields: &[String]) -> String {
    fields
        .iter()
        .map(|f| csv_field(f))
        .collect::<Vec<_>>()
        .join(",")
}

/// The report as CSV: header lines, a blank line, the column headers, the rows and
/// the totals row. Lines end in `\r\n` (the common spreadsheet convention).
pub fn csv(table: &ReportTable) -> String {
    let mut lines: Vec<String> = Vec::new();
    for (key, value) in &table.meta {
        lines.push(csv_line(&[key.clone(), value.clone()]));
    }
    lines.push(String::new());
    lines.push(csv_line(
        &table
            .columns
            .iter()
            .map(|c| c.header.clone())
            .collect::<Vec<_>>(),
    ));
    for row in &table.rows {
        lines.push(csv_line(
            &table
                .columns
                .iter()
                .zip(row)
                .map(|(c, cell)| cell_text(cell, c.kind))
                .collect::<Vec<_>>(),
        ));
    }
    if !table.totals.is_empty() {
        lines.push(csv_line(
            &table
                .columns
                .iter()
                .zip(&table.totals)
                .map(|(c, cell)| cell_text(cell, c.kind))
                .collect::<Vec<_>>(),
        ));
    }
    let mut out = lines.join("\r\n");
    out.push_str("\r\n");
    out
}

/// The XML escape of text content.
fn xml_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c if u32::from(c) < 0x20 && c != '\t' && c != '\n' && c != '\r' => {}
            c => out.push(c),
        }
    }
    out
}

/// Standard base64 (RFC 4648) with `=` padding.
pub fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = chunk.get(1).copied().map_or(0, u32::from);
        let b2 = chunk.get(2).copied().map_or(0, u32::from);
        let n = (b0 << 16) | (b1 << 8) | b2;
        for i in 0..4 {
            if i <= chunk.len() {
                let idx = usize::try_from((n >> (18 - 6 * i)) & 0x3f).unwrap_or(0);
                out.push(char::from(ALPHABET[idx]));
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// `A`, `B`, … `Z`, `AA`, … for a zero-based column index.
fn column_letters(index: usize) -> String {
    let mut n = index + 1;
    let mut out = String::new();
    while n > 0 {
        let rem = (n - 1) % 26;
        out.insert(0, char::from(b'A' + u8::try_from(rem).unwrap_or(0)));
        n = (n - 1) / 26;
    }
    out
}

/// Cell style indexes into `styles.xml` (see [`styles_xml`]).
const STYLE_TEXT: u32 = 0;
const STYLE_BOLD: u32 = 1;
const STYLE_MONEY: u32 = 2;
const STYLE_QTY: u32 = 3;
const STYLE_PCT: u32 = 4;
const STYLE_INT: u32 = 5;

fn style_of(kind: ReportTableKind) -> u32 {
    match kind {
        ReportTableKind::Money => STYLE_MONEY,
        ReportTableKind::Qty => STYLE_QTY,
        ReportTableKind::Pct => STYLE_PCT,
        ReportTableKind::Int => STYLE_INT,
        ReportTableKind::Text | ReportTableKind::Date => STYLE_TEXT,
    }
}

/// One `<c>` element. Numbers are written as decimal text (no binary float).
fn cell_xml(reference: &str, cell: &ReportTableCell, kind: ReportTableKind, bold: bool) -> String {
    let style = if bold { STYLE_BOLD } else { style_of(kind) };
    match cell {
        ReportTableCell::Empty => String::new(),
        ReportTableCell::Text(t) => format!(
            r#"<c r="{reference}" s="{style}" t="inlineStr"><is><t xml:space="preserve">{}</t></is></c>"#,
            xml_escape(t)
        ),
        ReportTableCell::Int(v) => {
            let text = match kind {
                ReportTableKind::Money | ReportTableKind::Pct => decimal(*v, 2),
                ReportTableKind::Qty => decimal(*v, 3),
                ReportTableKind::Int | ReportTableKind::Text | ReportTableKind::Date => {
                    v.to_string()
                }
            };
            format!(r#"<c r="{reference}" s="{style}"><v>{text}</v></c>"#)
        }
    }
}

fn sheet_name(title: &str) -> String {
    let cleaned: String = title
        .chars()
        .map(|c| {
            if "[]:*?/\\".contains(c) || u32::from(c) < 0x20 {
                ' '
            } else {
                c
            }
        })
        .collect();
    let trimmed: String = cleaned.trim().chars().take(31).collect();
    if trimmed.is_empty() {
        "Report".to_string()
    } else {
        trimmed
    }
}

fn sheet_xml(table: &ReportTable) -> String {
    let width = table.columns.len().max(2);
    // Each entry is (cells, bold); a row's number is its position plus one.
    let mut rows: Vec<String> = Vec::new();
    for (key, value) in &table.meta {
        let row = rows.len() + 1;
        rows.push(format!(
            "{}{}",
            cell_xml(
                &format!("A{row}"),
                &ReportTableCell::Text(key.clone()),
                ReportTableKind::Text,
                true
            ),
            cell_xml(
                &format!("B{row}"),
                &ReportTableCell::Text(value.clone()),
                ReportTableKind::Text,
                false
            ),
        ));
    }
    rows.push(String::new());
    let header_row = rows.len() + 1;
    rows.push(
        table
            .columns
            .iter()
            .enumerate()
            .map(|(i, c)| {
                cell_xml(
                    &format!("{}{header_row}", column_letters(i)),
                    &ReportTableCell::Text(c.header.clone()),
                    c.kind,
                    true,
                )
            })
            .collect(),
    );
    let mut body: Vec<(&[ReportTableCell], bool)> =
        table.rows.iter().map(|r| (r.as_slice(), false)).collect();
    if !table.totals.is_empty() {
        body.push((table.totals.as_slice(), true));
    }
    for (cells, bold) in body {
        let row = rows.len() + 1;
        rows.push(
            table
                .columns
                .iter()
                .zip(cells)
                .enumerate()
                .map(|(i, (c, cell))| {
                    cell_xml(&format!("{}{row}", column_letters(i)), cell, c.kind, bold)
                })
                .collect(),
        );
    }
    let sheet_rows: String = rows
        .iter()
        .enumerate()
        .map(|(i, cells)| format!(r#"<row r="{}">{cells}</row>"#, i + 1))
        .collect();
    let cols = format!(r#"<cols><col min="1" max="{width}" width="18" customWidth="1"/></cols>"#);
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetViews><sheetView workbookViewId="0"/></sheetViews>{cols}<sheetData>{sheet_rows}</sheetData></worksheet>"#
    )
}

fn styles_xml() -> &'static str {
    r##"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><numFmts count="2"><numFmt numFmtId="164" formatCode="#,##0.00"/><numFmt numFmtId="165" formatCode="#,##0.000"/></numFmts><fonts count="2"><font><sz val="11"/><name val="Calibri"/></font><font><b/><sz val="11"/><name val="Calibri"/></font></fonts><fills count="2"><fill><patternFill patternType="none"/></fill><fill><patternFill patternType="gray125"/></fill></fills><borders count="1"><border><left/><right/><top/><bottom/><diagonal/></border></borders><cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs><cellXfs count="6"><xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"/><xf numFmtId="0" fontId="1" fillId="0" borderId="0" xfId="0" applyFont="1"/><xf numFmtId="164" fontId="0" fillId="0" borderId="0" xfId="0" applyNumberFormat="1"/><xf numFmtId="165" fontId="0" fillId="0" borderId="0" xfId="0" applyNumberFormat="1"/><xf numFmtId="2" fontId="0" fillId="0" borderId="0" xfId="0" applyNumberFormat="1"/><xf numFmtId="3" fontId="0" fillId="0" borderId="0" xfId="0" applyNumberFormat="1"/></cellXfs><cellStyles count="1"><cellStyle name="Normal" xfId="0" builtinId="0"/></cellStyles></styleSheet>"##
}

const CONTENT_TYPES: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/><Override PartName="/xl/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml"/></Types>"#;

const ROOT_RELS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>"#;

const WORKBOOK_RELS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/></Relationships>"#;

fn workbook_xml(name: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="{}" sheetId="1" r:id="rId1"/></sheets></workbook>"#,
        xml_escape(name)
    )
}

/// A zip archive with every entry stored (method 0), as the XLSX container needs.
pub fn zip_store(entries: &[(&str, Vec<u8>)]) -> Vec<u8> {
    // 1980-01-01 00:00, the earliest DOS timestamp.
    const DOS_DATE: u16 = (1 << 5) | 1;
    let mut out: Vec<u8> = Vec::new();
    let mut central: Vec<u8> = Vec::new();
    for (name, data) in entries {
        let offset = u32::try_from(out.len()).unwrap_or(u32::MAX);
        let crc = crc32fast::hash(data);
        let size = u32::try_from(data.len()).unwrap_or(u32::MAX);
        let name_bytes = name.as_bytes();
        let name_len = u16::try_from(name_bytes.len()).unwrap_or(u16::MAX);
        // Local file header.
        out.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
        out.extend_from_slice(&20u16.to_le_bytes()); // version needed
        out.extend_from_slice(&0x0800u16.to_le_bytes()); // UTF-8 names
        out.extend_from_slice(&0u16.to_le_bytes()); // method: stored
        out.extend_from_slice(&0u16.to_le_bytes()); // time
        out.extend_from_slice(&DOS_DATE.to_le_bytes());
        out.extend_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&size.to_le_bytes()); // compressed
        out.extend_from_slice(&size.to_le_bytes()); // uncompressed
        out.extend_from_slice(&name_len.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes()); // extra length
        out.extend_from_slice(name_bytes);
        out.extend_from_slice(data);
        // Central directory entry.
        central.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes()); // version made by
        central.extend_from_slice(&20u16.to_le_bytes()); // version needed
        central.extend_from_slice(&0x0800u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&DOS_DATE.to_le_bytes());
        central.extend_from_slice(&crc.to_le_bytes());
        central.extend_from_slice(&size.to_le_bytes());
        central.extend_from_slice(&size.to_le_bytes());
        central.extend_from_slice(&name_len.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes()); // extra
        central.extend_from_slice(&0u16.to_le_bytes()); // comment
        central.extend_from_slice(&0u16.to_le_bytes()); // disk
        central.extend_from_slice(&0u16.to_le_bytes()); // internal attributes
        central.extend_from_slice(&0u32.to_le_bytes()); // external attributes
        central.extend_from_slice(&offset.to_le_bytes());
        central.extend_from_slice(name_bytes);
    }
    let cd_offset = u32::try_from(out.len()).unwrap_or(u32::MAX);
    let cd_size = u32::try_from(central.len()).unwrap_or(u32::MAX);
    let count = u16::try_from(entries.len()).unwrap_or(u16::MAX);
    out.extend_from_slice(&central);
    // End of central directory.
    out.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&cd_size.to_le_bytes());
    out.extend_from_slice(&cd_offset.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out
}

/// The report as an XLSX workbook: one sheet, the header lines, the columns, the
/// rows and the totals row, with money, quantity and percentage cell formats.
pub fn xlsx(table: &ReportTable) -> Vec<u8> {
    let entries: Vec<(&str, Vec<u8>)> = vec![
        ("[Content_Types].xml", CONTENT_TYPES.as_bytes().to_vec()),
        ("_rels/.rels", ROOT_RELS.as_bytes().to_vec()),
        (
            "xl/workbook.xml",
            workbook_xml(&sheet_name(&table.title)).into_bytes(),
        ),
        (
            "xl/_rels/workbook.xml.rels",
            WORKBOOK_RELS.as_bytes().to_vec(),
        ),
        ("xl/styles.xml", styles_xml().as_bytes().to_vec()),
        ("xl/worksheets/sheet1.xml", sheet_xml(table).into_bytes()),
    ];
    zip_store(&entries)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sl_app::render::ReportTableColumn;

    #[test]
    fn decimal_formats_integers_without_floats() {
        assert_eq!(decimal(0, 2), "0.00");
        assert_eq!(decimal(5, 2), "0.05");
        assert_eq!(decimal(123_456, 2), "1234.56");
        assert_eq!(decimal(-1_250, 2), "-12.50");
        assert_eq!(decimal(10_500, 3), "10.500");
        assert_eq!(decimal(42, 0), "42");
    }

    #[test]
    fn csv_quotes_fields_that_need_it() {
        assert_eq!(csv_field("plain"), "plain");
        assert_eq!(csv_field("a,b"), "\"a,b\"");
        assert_eq!(csv_field("say \"hi\""), "\"say \"\"hi\"\"\"");
    }

    #[test]
    fn zip_store_writes_a_readable_archive() {
        let bytes = zip_store(&[("a.txt", b"hello".to_vec())]);
        // Local header signature, then the end-of-central-directory record.
        assert_eq!(&bytes[..4], &0x0403_4b50u32.to_le_bytes());
        assert_eq!(
            &bytes[bytes.len() - 22..bytes.len() - 18],
            &0x0605_4b50u32.to_le_bytes()
        );
        // The stored CRC matches the data.
        assert_eq!(&bytes[14..18], &crc32fast::hash(b"hello").to_le_bytes());
    }

    #[test]
    fn base64_matches_rfc4648_vectors() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
    }

    #[test]
    fn column_letters_roll_over() {
        assert_eq!(column_letters(0), "A");
        assert_eq!(column_letters(25), "Z");
        assert_eq!(column_letters(26), "AA");
    }

    #[test]
    fn csv_has_header_rows_and_totals_in_order() {
        let table = ReportTable {
            title: "T".into(),
            meta: vec![("Report".into(), "T".into())],
            columns: vec![
                ReportTableColumn {
                    header: "Customer".into(),
                    kind: ReportTableKind::Text,
                },
                ReportTableColumn {
                    header: "Net".into(),
                    kind: ReportTableKind::Money,
                },
            ],
            rows: vec![vec![
                ReportTableCell::Text("A, Ltd".into()),
                ReportTableCell::Int(12_345),
            ]],
            totals: vec![
                ReportTableCell::Text("Total".into()),
                ReportTableCell::Int(12_345),
            ],
        };
        assert_eq!(
            csv(&table),
            "Report,T\r\n\r\nCustomer,Net\r\n\"A, Ltd\",123.45\r\nTotal,123.45\r\n"
        );
    }
}
