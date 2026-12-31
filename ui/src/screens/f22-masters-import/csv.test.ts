// The CSV reader: RFC 4180 quotes, line ends, byte order mark and delimiter detection.
import { describe, expect, it } from 'vitest';
import { CsvSyntaxError, parseCsv, parseRecords, writeCsv } from './csv';

const rows = (text: string) => parseCsv(text).records;

function syntax(text: string): { code: string; row: number | null } {
  try {
    parseCsv(text);
  } catch (e) {
    if (e instanceof CsvSyntaxError) return { code: e.code, row: e.row };
  }
  throw new Error('no syntax error');
}

describe('parseCsv', () => {
  it('reads quoted cells with commas, doubled quotes and line breaks', () => {
    expect(rows('a,b,c\r\n"x, y","say ""hi""","one\r\ntwo"\r\n1,2,3')).toEqual([
      ['a', 'b', 'c'],
      ['x, y', 'say "hi"', 'one\r\ntwo'],
      ['1', '2', '3'],
    ]);
  });

  it('accepts CRLF, LF and CR line ends, with or without a last one', () => {
    const want = [
      ['a', 'b'],
      ['1', '2'],
    ];
    for (const text of ['a,b\r\n1,2\r\n', 'a,b\n1,2', 'a,b\r1,2\r', 'a,b\n1,2\n']) {
      expect(rows(text)).toEqual(want);
    }
  });

  it('keeps empty cells, also at the end of a row and of the file, and blank lines', () => {
    expect(rows('a,b,c\n,,\n\n1,,')).toEqual([['a', 'b', 'c'], ['', '', ''], [''], ['1', '', '']]);
    expect(rows('a,b\n"",""')).toEqual([
      ['a', 'b'],
      ['', ''],
    ]);
  });

  it('drops a byte order mark, also before a quoted heading', () => {
    expect(rows('\uFEFF"a",b\n1,2')[0]).toEqual(['a', 'b']);
  });

  it('keeps a quote inside an unquoted cell', () => {
    expect(rows('a,b\n3" pipe,2')[1]).toEqual(['3" pipe', '2']);
  });

  it('finds comma, semicolon and tab, ignoring those inside quotes', () => {
    expect(parseCsv('a,b,c\n1,2,3').delimiter).toBe(',');
    expect(parseCsv('a;b;c\n1,5;2;3').delimiter).toBe(';');
    expect(parseCsv('a\tb\n1\t2').delimiter).toBe('\t');
    expect(parseCsv('"a;b;c;d",e\n1,2').delimiter).toBe(',');
    expect(parseCsv('one\ntwo').delimiter).toBe(',');
  });

  it('prefers the delimiter whose headings are known', () => {
    const score = (h: readonly string[]) => h.filter((x) => x === 'Code' || x === 'Name').length;
    expect(parseCsv('Code;Name;a,b,c,d', score).delimiter).toBe(';');
  });

  it('refuses broken quotes with their row', () => {
    expect(syntax('a,b\n1,"open')).toEqual({ code: 'QUOTE_OPEN', row: 2 });
    expect(syntax('a,b\n1,2\n"x"y,2')).toEqual({ code: 'QUOTE_TEXT', row: 3 });
  });

  it('refuses text that is not UTF-8 and an empty file', () => {
    expect(syntax('a,b\nCaf\uFFFD,1').code).toBe('ENCODING');
    expect(syntax('a\0,\0b\0').code).toBe('ENCODING');
    expect(syntax('\uFEFF\r\n ').code).toBe('EMPTY_FILE');
  });

  it('stops at the record limit', () => {
    expect(parseRecords('a\nb\nc', ',', 1)).toEqual([['a']]);
  });
});

describe('writeCsv', () => {
  it('writes what parseCsv reads back', () => {
    const data = [
      ['a', 'b;c'],
      ['x, y', 'say "hi"'],
      ['', 'one\ntwo'],
    ];
    const text = writeCsv(data);
    expect(text.startsWith('\uFEFF')).toBe(true);
    expect(rows(text)).toEqual(data);
  });
});
