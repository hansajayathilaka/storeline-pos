import type { BindingSpec } from '../../lib/keyboard/manager.svelte';
import type { QuotationMode } from './quotations.state.svelte';

export interface QuotationKeyActions {
  mode: () => QuotationMode;
  move: (delta: number) => void;
  first: () => void;
  last: () => void;
  open: () => void;
  newQuotation: () => void;
  run: () => void;
  save: () => void;
  back: () => void;
  item: () => void;
  customer: () => void;
  convert: () => void;
  print: () => void;
  duplicate: () => void;
  cancel: () => void;
  issue: () => void;
}

/** Quotation list and editor keys (plan §5, S40). */
export function quotationKeys(a: QuotationKeyActions): BindingSpec[] {
  return [
    {
      keys: 'arrowdown',
      handler: () => (a.mode() === 'list' ? (a.move(1), true) : false),
      legend: 'legend.move',
      display: '↑↓',
    },
    {
      keys: 'arrowup',
      handler: () => (a.mode() === 'list' ? (a.move(-1), true) : false),
    },
    { keys: 'home', handler: () => (a.mode() === 'list' ? (a.first(), true) : false) },
    { keys: 'end', handler: () => (a.mode() === 'list' ? (a.last(), true) : false) },
    {
      keys: 'enter',
      handler: () => (a.mode() === 'list' ? (a.open(), true) : false),
      legend: 'legend.open',
      allowInInput: true,
    },
    {
      keys: 'f2',
      handler: () => {
        a.newQuotation();
        return true;
      },
      legend: 'legend.newQuotation',
    },
    {
      keys: 'f3',
      handler: () => (a.mode() === 'edit' ? (a.item(), true) : false),
      legend: 'legend.itemSearch',
    },
    {
      keys: 'f4',
      handler: () => (a.mode() === 'edit' ? (a.customer(), true) : false),
      legend: 'legend.customerSearch',
    },
    {
      keys: 'f5',
      handler: () => {
        if (a.mode() === 'edit') {
          a.save();
          return true;
        }
        if (a.mode() === 'view') {
          a.convert();
          return true;
        }
        a.run();
        return true;
      },
      legend: 'legend.save',
    },
    {
      keys: 'f8',
      handler: () => (a.mode() === 'view' ? (a.print(), true) : false),
      legend: 'legend.print',
    },
    {
      keys: 'alt+d',
      handler: () => (a.mode() === 'view' ? (a.duplicate(), true) : false),
      legend: 'quot.duplicate',
    },
    {
      keys: 'alt+i',
      handler: () => (a.mode() === 'view' ? (a.issue(), true) : false),
      legend: 'quot.issue',
    },
    {
      keys: 'alt+x',
      handler: () => (a.mode() === 'view' ? (a.cancel(), true) : false),
      legend: 'quot.cancel',
    },
    {
      keys: 'escape',
      handler: () => {
        if (a.mode() === 'list') return false;
        a.back();
        return true;
      },
      legend: 'legend.back',
      allowInInput: true,
    },
  ];
}
