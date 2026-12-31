import { api } from '../api/client';
import type { PrintDocType } from '../api/types';

/**
 * The text of a posted document, to read on screen (F19-FR-010). It comes from the preview, so nothing
 * goes to the printer and no copy is counted; `print_document` (F8 in TextPrintDialog) does both.
 */
export async function documentText(docType: PrintDocType, docId: number): Promise<string> {
  const res = await api.sales.preview({ doc_type: docType, doc_id: docId });
  return res.lines.join('\n');
}
