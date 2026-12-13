import type { Iso } from './common';

export interface CompanyProfile {
  business_name: string;
  proprietor: string;
  address1: string;
  address2: string;
  address3: string;
  phone1: string;
  phone2: string;
  email: string;
  registration_no: string;
  tax_registration_no: string;
  tagline: string;
  document_footer: string;
}

export type SettingType = 'bool' | 'int' | 'pct' | 'enum' | 'text' | 'int_list';

export interface SettingDef {
  key: string;
  module: string;
  type: SettingType;
  value: string | number | boolean | number[];
  default: string | number | boolean | number[];
  options?: string[];
  description: string;
  owner_only?: boolean;
}

export interface NumberSeries {
  doc_type: string;
  prefix: string;
  next_number: number;
  padding: number;
  yearly_reset: boolean;
  last_used: number;
  updated_at: Iso | null;
}

export interface SettingValue {
  key: string;
  value: SettingDef['value'];
}

export interface SettingsUpdateRequest {
  values: SettingValue[];
}

export interface NumberSeriesUpdateRequest {
  doc_type: string;
  prefix: string;
  next_number: number;
  padding: number;
  yearly_reset: boolean;
}

export interface PrinterProfile {
  id: number;
  name: string;
  kind: 'DOT_MATRIX' | 'THERMAL' | 'A4';
  columns: number;
  is_default: boolean;
}
