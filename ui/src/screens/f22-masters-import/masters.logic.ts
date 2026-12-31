// F22 master-data import: the file reading and the small pure helpers of the Master import screen.
// A JSON package goes to the backend as it is; CSV files are converted first (./csv.convert).
// A file is read as UTF-8 text in the page (never a path): the backend receives the text.
import type { MastersImportCount } from '../../lib/api/generated/MastersImportCount';

/** The largest package the app accepts (sl-contract `MAX_PACKAGE_BYTES`). */
export const MAX_PACKAGE_BYTES = 16 * 1024 * 1024;

/** The file types the screen offers: spreadsheets, and the JSON package (`.slmasters` is the same JSON). */
export const PACKAGE_ACCEPT = '.csv,.json,.slmasters,text/csv,application/json';

export interface PackageFile {
  name: string;
  content: string;
  bytes: number;
}

/** A file the screen refuses before it reads it. */
export class PackageFileError extends Error {
  constructor(readonly code: 'WRONG_TYPE' | 'TOO_LARGE' | 'UNREADABLE') {
    super(code);
    this.name = 'PackageFileError';
  }
}

/** A JSON master data package: `.json` or `.slmasters`. */
export function isPackageName(name: string): boolean {
  return /\.(json|slmasters)$/i.test(name.trim());
}

/** A spreadsheet saved as `.csv`. */
export function isCsvName(name: string): boolean {
  return /\.csv$/i.test(name.trim());
}

/** Read a package as UTF-8 text. A file over the limit is refused before it is read. */
export function readPackageFile(file: File): Promise<PackageFile> {
  return readFile(file, isPackageName);
}

/** Read a spreadsheet as UTF-8 text, under the same limit. */
export function readCsvFile(file: File): Promise<PackageFile> {
  return readFile(file, isCsvName);
}

async function readFile(file: File, accepts: (name: string) => boolean): Promise<PackageFile> {
  if (!accepts(file.name)) throw new PackageFileError('WRONG_TYPE');
  if (file.size > MAX_PACKAGE_BYTES) throw new PackageFileError('TOO_LARGE');
  const content = await readText(file);
  return { name: file.name, content, bytes: file.size };
}

function readText(file: File): Promise<string> {
  if (typeof file.text === 'function') {
    return file.text().catch(() => {
      throw new PackageFileError('UNREADABLE');
    });
  }
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(typeof reader.result === 'string' ? reader.result : '');
    reader.onerror = () => reject(new PackageFileError('UNREADABLE'));
    reader.readAsText(file, 'utf-8');
  });
}

/** One request id per import click: unique, at most 64 characters (rule 9). */
export function newRequestId(now: number = Date.now(), random: () => number = Math.random): string {
  return `masters-${now.toString(36)}-${random().toString(36).slice(2, 10)}`;
}

/** Save a text as a file on this computer (the browser download, as the report export does). */
export function saveTextFile(name: string, content: string, mime: string): void {
  const url = URL.createObjectURL(new Blob([content], { type: mime }));
  const a = document.createElement('a');
  a.href = url;
  a.download = name;
  a.click();
  URL.revokeObjectURL(url);
}

/** Records of the shop that a spreadsheet would overwrite: every column is replaced, blank ones too. */
export function overwrittenRecords(counts: readonly MastersImportCount[]): number {
  return counts
    .filter((c) => c.entity === 'items' || c.entity === 'customers' || c.entity === 'suppliers')
    .reduce((sum, c) => sum + c.updated, 0);
}

/** Sum of the per-entity counts (the screen's headline numbers). */
export function totals(counts: readonly MastersImportCount[]): {
  file: number;
  inserted: number;
  updated: number;
  unchanged: number;
  rejected: number;
} {
  return counts.reduce(
    (sum, c) => ({
      file: sum.file + c.file,
      inserted: sum.inserted + c.inserted,
      updated: sum.updated + c.updated,
      unchanged: sum.unchanged + c.unchanged,
      rejected: sum.rejected + c.rejected,
    }),
    { file: 0, inserted: 0, updated: 0, unchanged: 0, rejected: 0 },
  );
}

/** Entity names the screen shows with a translated label (others show the raw name). */
export const ENTITY_KEYS: Readonly<Record<string, string>> = {
  company: 'masters.entity.company',
  categories: 'masters.entity.categories',
  makes: 'masters.entity.makes',
  vehicle_brands: 'masters.entity.vehicleBrands',
  vehicle_models: 'masters.entity.vehicleModels',
  countries: 'masters.entity.countries',
  units: 'masters.entity.units',
  banks: 'masters.entity.banks',
  suppliers: 'masters.entity.suppliers',
  customers: 'masters.entity.customers',
  mechanics: 'masters.entity.mechanics',
  items: 'masters.entity.items',
  fitments: 'masters.entity.fitments',
  equivalents: 'masters.entity.equivalents',
  demo_users: 'masters.entity.demoUsers',
  commission_schemes: 'masters.entity.commissionSchemes',
};
