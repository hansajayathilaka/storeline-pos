// The field list of FormDialog and the small helpers that turn its values into a request.

export type FormValue = string | number | boolean;
export type FormValues = Record<string, FormValue>;

export type FormFieldType =
  | 'text'
  | 'password'
  | 'textarea'
  | 'int'
  /** Cents. */
  | 'money'
  /** Basis points. */
  | 'pct'
  /** `YYYY-MM-DD`, or an empty string. */
  | 'date'
  | 'select'
  | 'check';

export interface FormOption {
  value: string;
  label: string;
}

export interface FormField {
  /** The request field; a backend field error with this name is shown at the field. */
  name: string;
  label: string;
  type: FormFieldType;
  required?: boolean;
  maxlength?: number;
  hint?: string;
  options?: FormOption[];
  /** The field takes the whole row. */
  wide?: boolean;
  /** Text is turned to capitals (codes). */
  upper?: boolean;
  disabled?: boolean;
  allowFuture?: boolean;
  /** Shown (and checked) only while this is true. */
  when?: (values: FormValues) => boolean;
}

export interface FormSubmit {
  values: FormValues;
  /** Stays the same for every retry of one dialog. */
  requestId: string;
  /** The keys of the warnings the user accepted. */
  acknowledged: string[];
}

const EMPTY: Record<FormFieldType, FormValue> = {
  text: '',
  password: '',
  textarea: '',
  int: 0,
  money: 0,
  pct: 0,
  date: '',
  select: '',
  check: false,
};

export function initialValues(fields: FormField[], given: FormValues = {}): FormValues {
  return Object.fromEntries(fields.map((f) => [f.name, given[f.name] ?? EMPTY[f.type]]));
}

/** The first required field that is still empty, among the fields that are shown. */
export function firstMissing(fields: FormField[], values: FormValues): FormField | undefined {
  return fields.find((f) => {
    if (!f.required || (f.when && !f.when(values))) return false;
    const v = values[f.name];
    if (f.type === 'money' || f.type === 'int') return !(Number(v) > 0);
    return typeof v === 'string' && v.trim() === '';
  });
}

export function text(values: FormValues, name: string): string {
  return String(values[name] ?? '').trim();
}

/** The trimmed text, or nothing at all: optional fields are left out of a create request. */
export function optional<N extends string>(values: FormValues, name: N): { [K in N]?: string } {
  const v = text(values, name);
  return (v === '' ? {} : { [name]: v }) as { [K in N]?: string };
}

export function num(values: FormValues, name: string): number {
  return Number(values[name] ?? 0);
}

/** A chosen id of a select, or nothing at all. */
export function optionalId<N extends string>(values: FormValues, name: N): { [K in N]?: number } {
  const v = text(values, name);
  return (v === '' ? {} : { [name]: Number(v) }) as { [K in N]?: number };
}

export function flag(values: FormValues, name: string): boolean {
  return values[name] === true;
}
