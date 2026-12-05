import type { ClosePreparation } from '@sodashitsu/client-core';
import { markRaw } from 'vue';

/** Keep the native one-shot capability intact through the reactive dialog store. */
export function preserveClosePreparation(preparation: ClosePreparation): ClosePreparation {
  return markRaw(preparation);
}
