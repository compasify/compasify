import { toast } from 'sonner';
import type { TranslationKey } from '@/i18n';

type Translate = (key: TranslationKey, params?: Record<string, string | number>) => string;

/** Tells the person which edits were refused and lets them copy the text before it is gone. */
export function showUnsentDropped(t: Translate, text: string): void {
    toast.error(t('docs.sync.unsentDropped'), {
        duration: Infinity,
        closeButton: true,
        ...(text
            ? {
                  action: {
                      label: t('docs.sync.copyUnsent'),
                      onClick: () => {
                          void navigator.clipboard.writeText(text).then(
                              () => toast.success(t('docs.sync.unsentCopied')),
                              () => toast.error(t('docs.editor.copyFailed')),
                          );
                      },
                  },
              }
            : {}),
    });
}
