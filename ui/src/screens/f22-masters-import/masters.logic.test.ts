// F22 master data import: the file checks and the small helpers the screen uses.
import { describe, expect, it } from 'vitest';
import {
  MAX_PACKAGE_BYTES,
  PackageFileError,
  isPackageName,
  newRequestId,
  readPackageFile,
  totals,
} from './masters.logic';

describe('package file names', () => {
  it('accepts .json and .slmasters in any case and nothing else', () => {
    expect(isPackageName('buddhika-masters.json')).toBe(true);
    expect(isPackageName('MASTERS.SLMASTERS')).toBe(true);
    expect(isPackageName('notes.txt')).toBe(false);
    expect(isPackageName('masters.json.zip')).toBe(false);
  });
});

describe('readPackageFile', () => {
  it('reads the text of a package file and keeps its name and size', async () => {
    const text = '{"format":"storeline-seed","version":1}';
    const file = new File([text], 'buddhika.json', { type: 'application/json' });
    const picked = await readPackageFile(file);
    expect(picked).toEqual({ name: 'buddhika.json', content: text, bytes: file.size });
  });

  it('refuses a file of another type before it reads it', async () => {
    const file = new File(['a,b'], 'items.csv', { type: 'text/csv' });
    await expect(readPackageFile(file)).rejects.toMatchObject({ code: 'WRONG_TYPE' });
  });

  it('refuses a file above the package limit before it reads it', async () => {
    const file = new File(['{}'], 'huge.json');
    Object.defineProperty(file, 'size', { value: MAX_PACKAGE_BYTES + 1 });
    const error = await readPackageFile(file).catch((e: unknown) => e);
    expect(error).toBeInstanceOf(PackageFileError);
    expect((error as PackageFileError).code).toBe('TOO_LARGE');
  });
});

describe('request ids', () => {
  it('are unique per attempt and within the 64 character limit', () => {
    const a = newRequestId(1_797_000_000_000, () => 0.123456789);
    const b = newRequestId(1_797_000_000_001, () => 0.123456789);
    expect(a).not.toBe(b);
    expect(a.length).toBeLessThanOrEqual(64);
    expect(a.startsWith('masters-')).toBe(true);
  });
});

describe('totals', () => {
  it('sums the per entity counts', () => {
    const sum = totals([
      { entity: 'items', file: 3, inserted: 2, updated: 1, unchanged: 0, rejected: 0 },
      { entity: 'customers', file: 4, inserted: 0, updated: 0, unchanged: 3, rejected: 1 },
    ]);
    expect(sum).toEqual({ file: 7, inserted: 2, updated: 1, unchanged: 3, rejected: 1 });
    expect(totals([])).toEqual({ file: 0, inserted: 0, updated: 0, unchanged: 0, rejected: 0 });
  });
});
