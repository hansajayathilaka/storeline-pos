// CSV reading for the Master import screen (RFC 4180). Pure: no Svelte, no I/O, linear in the text.
// Accepts quoted cells with commas, doubled quotes and line breaks, CRLF, LF or CR line ends, and a
// UTF-8 byte order mark. A broken quote is an error, never a guess.

export type Delimiter = ',' | ';' | '\t';
export const DELIMITERS: readonly Delimiter[] = [',', ';', '\t'];

export interface CsvTable {
  delimiter: Delimiter;
  /** Every record, headings included. `records[n]` is row n + 1 of the spreadsheet. */
  records: string[][];
}

export type CsvSyntaxCode = 'ENCODING' | 'EMPTY_FILE' | 'QUOTE_OPEN' | 'QUOTE_TEXT';

/** The text is not a CSV file that can be read without guessing. */
export class CsvSyntaxError extends Error {
  constructor(
    readonly code: CsvSyntaxCode,
    readonly row: number | null = null,
  ) {
    super(code);
    this.name = 'CsvSyntaxError';
  }
}

const QUOTE = 34;
const LF = 10;
const CR = 13;

/** Split text into records. `limit` stops after that many records (used to look at the headings). */
export function parseRecords(text: string, delimiter: Delimiter, limit = Infinity): string[][] {
  const delim = delimiter.charCodeAt(0);
  const end = text.length;
  const records: string[][] = [];
  let record: string[] = [];
  let pos = 0;

  while (pos < end && records.length < limit) {
    let cell: string;
    if (text.charCodeAt(pos) === QUOTE) {
      cell = '';
      let from = pos + 1;
      for (;;) {
        const close = text.indexOf('"', from);
        if (close === -1) throw new CsvSyntaxError('QUOTE_OPEN', records.length + 1);
        cell += text.slice(from, close);
        if (text.charCodeAt(close + 1) !== QUOTE) {
          pos = close + 1;
          break;
        }
        cell += '"';
        from = close + 2;
      }
      const next = text.charCodeAt(pos);
      if (pos < end && next !== delim && next !== LF && next !== CR) {
        throw new CsvSyntaxError('QUOTE_TEXT', records.length + 1);
      }
    } else {
      const from = pos;
      while (pos < end) {
        const c = text.charCodeAt(pos);
        if (c === delim || c === LF || c === CR) break;
        pos++;
      }
      cell = text.slice(from, pos);
    }
    record.push(cell);

    if (pos < end && text.charCodeAt(pos) === delim) {
      pos++;
      // A delimiter at the very end of the text is followed by one last, empty cell.
      if (pos === end) record.push('');
      else continue;
    } else if (text.charCodeAt(pos) === CR && text.charCodeAt(pos + 1) === LF) {
      pos += 2;
    } else if (pos < end) {
      pos++;
    }
    records.push(record);
    record = [];
  }
  return records;
}

/**
 * Parse a CSV text. The delimiter is the one whose heading row scores best (`score` counts the
 * headings the caller knows), then the one that gives the most columns.
 */
export function parseCsv(
  input: string,
  score: (headings: readonly string[]) => number = () => 0,
): CsvTable {
  const text = input.charCodeAt(0) === 0xfeff ? input.slice(1) : input;
  // U+FFFD: the bytes were not UTF-8. NUL: a UTF-16 or binary file.
  if (text.includes('\uFFFD') || text.includes('\0')) throw new CsvSyntaxError('ENCODING');
  if (text.trim() === '') throw new CsvSyntaxError('EMPTY_FILE');

  let best: { delimiter: Delimiter; score: number; columns: number } | null = null;
  let failure: unknown = null;
  for (const delimiter of DELIMITERS) {
    try {
      const headings = parseRecords(text, delimiter, 1)[0] ?? [];
      const found = { delimiter, score: score(headings), columns: headings.length };
      if (
        !best ||
        found.score > best.score ||
        (found.score === best.score && found.columns > best.columns)
      ) {
        best = found;
      }
    } catch (e) {
      failure ??= e;
    }
  }
  if (!best) throw failure;
  return { delimiter: best.delimiter, records: parseRecords(text, best.delimiter) };
}

/** Write rows as CSV with a byte order mark and CRLF line ends, so that Excel opens it as UTF-8. */
export function writeCsv(rows: readonly (readonly string[])[]): string {
  const cell = (v: string): string => (/[",;\t\r\n]/.test(v) ? `"${v.replace(/"/g, '""')}"` : v);
  return `\uFEFF${rows.map((r) => r.map(cell).join(',')).join('\r\n')}\r\n`;
}
