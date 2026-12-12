/**
 * Calculator arithmetic (F9). Scaled BigInt (6 decimals), so no floating point is involved.
 * Grammar: expr = term (('+'|'-') term)*; term = factor (('*'|'/') factor)*; factor = '-' factor | number | '(' expr ')'.
 */
const SCALE = 1_000_000n;

export type CalcResult =
  { ok: true; value: string } | { ok: false; reason: 'empty' | 'syntax' | 'divide_by_zero' };

class CalcError extends Error {
  constructor(readonly reason: 'syntax' | 'divide_by_zero') {
    super(reason);
  }
}

function tokenize(src: string): string[] {
  const out: string[] = [];
  const re = /\s*(\d[\d,]*\.?\d*|\.\d+|[-+*/×÷x()])/gy;
  let pos = 0;
  while (pos < src.length) {
    re.lastIndex = pos;
    const m = re.exec(src);
    if (!m || m[1] === undefined) {
      if (src.slice(pos).trim() === '') break;
      throw new CalcError('syntax');
    }
    out.push(m[1]);
    pos = re.lastIndex;
  }
  return out;
}

function parseNumber(tok: string): bigint {
  const clean = tok.replace(/,/g, '');
  const [i = '0', f = ''] = clean.split('.');
  if (f.length > 6) throw new CalcError('syntax');
  return BigInt(i || '0') * SCALE + BigInt((f + '000000').slice(0, 6));
}

function divRound(a: bigint, b: bigint): bigint {
  const neg = a < 0n !== b < 0n;
  const x = a < 0n ? -a : a;
  const y = b < 0n ? -b : b;
  const q = (x * 2n + y) / (y * 2n); // round half up on magnitude
  return neg ? -q : q;
}

function evaluateTokens(tokens: string[]): bigint {
  let i = 0;
  const peek = (): string | undefined => tokens[i];

  function factor(): bigint {
    const tok = tokens[i++];
    if (tok === undefined) throw new CalcError('syntax');
    if (tok === '-') return -factor();
    if (tok === '+') return factor();
    if (tok === '(') {
      const v = expr();
      if (tokens[i++] !== ')') throw new CalcError('syntax');
      return v;
    }
    if (/^[\d.]/.test(tok)) return parseNumber(tok);
    throw new CalcError('syntax');
  }
  function term(): bigint {
    let v = factor();
    for (
      let op = peek();
      op === '*' || op === '×' || op === 'x' || op === '/' || op === '÷';
      op = peek()
    ) {
      i++;
      const r = factor();
      if (op === '/' || op === '÷') {
        if (r === 0n) throw new CalcError('divide_by_zero');
        v = divRound(v * SCALE, r);
      } else {
        v = divRound(v * r, SCALE);
      }
    }
    return v;
  }
  function expr(): bigint {
    let v = term();
    for (let op = peek(); op === '+' || op === '-'; op = peek()) {
      i++;
      const r = term();
      v = op === '+' ? v + r : v - r;
    }
    return v;
  }

  const result = expr();
  if (i !== tokens.length) throw new CalcError('syntax');
  return result;
}

/** Plain decimal text with at most 4 decimals (half up) and no trailing zeros. */
function format(v: bigint): string {
  const neg = v < 0n;
  const abs = neg ? -v : v;
  const rounded = (abs + 50n) / 100n; // 6 -> 4 decimals
  const whole = rounded / 10_000n;
  const frac = (rounded % 10_000n).toString().padStart(4, '0').replace(/0+$/, '');
  return `${neg && rounded !== 0n ? '-' : ''}${whole}${frac ? `.${frac}` : ''}`;
}

export function evaluate(src: string): CalcResult {
  if (src.trim() === '') return { ok: false, reason: 'empty' };
  try {
    return { ok: true, value: format(evaluateTokens(tokenize(src))) };
  } catch (e) {
    if (e instanceof CalcError) return { ok: false, reason: e.reason };
    throw e;
  }
}
