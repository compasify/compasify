import { useState } from 'react';
import { ConfirmDialog } from '@/components/approvals/ConfirmDialog';
import { useTranslation } from '@/i18n';
import { docsRequest, type DocsResponse } from '@/lib/docsApi';

type Refusal = { confirm_public_links?: boolean; public_links?: number };

/** Moves pages, asking first when public links would leave a space that requires approval. */
export function useConfirmedMove() {
    const { t } = useTranslation();
    const [question, setQuestion] = useState<{ links: number; answer: (yes: boolean) => void } | null>(null);
    const reply = (yes: boolean) => {
        question?.answer(yes);
        setQuestion(null);
    };

    /** Resolves to `null` when the person decides not to move after all. */
    const move = async <T,>(
        method: 'POST' | 'PATCH',
        url: string,
        body: Record<string, unknown>,
    ): Promise<DocsResponse<T> | null> => {
        const res = await docsRequest<T>(method, url, body);
        const refusal = res.status === 409 ? (res.data as Refusal | null) : null;
        if (!refusal?.confirm_public_links) return res;
        const confirmed = await new Promise<boolean>((answer) =>
            setQuestion({ links: refusal.public_links ?? 0, answer }),
        );
        return confirmed ? docsRequest<T>(method, url, { ...body, confirm_public_links: true }) : null;
    };

    const dialog = (
        <ConfirmDialog
            open={question !== null}
            onOpenChange={(open) => !open && reply(false)}
            title={t('docs.move.publicLinksTitle')}
            description={t('docs.move.publicLinksDesc', { count: question?.links ?? 0 })}
            confirmLabel={t('docs.move.publicLinksConfirm')}
            cancelLabel={t('common.cancel')}
            onConfirm={() => reply(true)}
        />
    );
    return { move, dialog };
}
