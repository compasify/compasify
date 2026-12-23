import { useCallback, useEffect, useState } from 'react';
import { draftOf, isReady, payloadOf, type FlowDraft } from '@/components/approvals/flow-draft';
import { refusalText } from '@/components/approvals/refusals';
import { useTranslation } from '@/i18n';
import { apiRequest } from '@/lib/http';
import type { ApprovalFlowOptions, ApprovalFlowSettings } from '@/types/approvals';

/** Loads and stores the approval flow behind `url`. Does nothing while `url` is null. */
export function useApprovalFlow(url: string | null) {
    const { t } = useTranslation();
    const [draft, setDraft] = useState<FlowDraft | null>(null);
    const [saved, setSaved] = useState('');
    const [options, setOptions] = useState<ApprovalFlowOptions>({ users: [], groups: [] });
    const [error, setError] = useState<string | null>(null);
    /** Set once someone tried to save, so that a step still being filled in is not marked wrong. */
    const [showProblems, setShowProblems] = useState(false);

    const apply = useCallback((settings: ApprovalFlowSettings) => {
        const next = draftOf(settings.flow);
        setDraft(next);
        setSaved(JSON.stringify(payloadOf(next)));
        setOptions(settings.options);
        setError(null);
        setShowProblems(false);
    }, []);

    const load = useCallback(async () => {
        if (!url) return;
        const res = await apiRequest<ApprovalFlowSettings>(url, { fallbackError: t('errors.serverErrorTitle') });
        if (res.ok && res.data) apply(res.data);
        else setError(res.error && refusalText(res.error, t));
    }, [url, apply, t]);

    useEffect(() => {
        setDraft(null);
        setError(null);
        void load();
    }, [load]);

    const dirty = draft !== null && JSON.stringify(payloadOf(draft)) !== saved;

    /** Resolves to whether the flow is stored as shown. */
    const save = async (): Promise<boolean> => {
        if (!url || !draft || !dirty) return true;
        setShowProblems(true);
        setError(null);
        if (!isReady(draft)) return false;
        const res = await apiRequest<ApprovalFlowSettings>(url, {
            method: 'PUT',
            body: payloadOf(draft),
            fallbackError: t('errors.serverErrorTitle'),
        });
        if (res.ok && res.data) {
            apply(res.data);
            return true;
        }
        setError(res.error && refusalText(res.error, t));
        return false;
    };

    return { draft, setDraft, options, error, showProblems, dirty, save, reload: load };
}

export type ApprovalFlowForm = ReturnType<typeof useApprovalFlow>;
