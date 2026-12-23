import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { refusalText } from '@/components/approvals/refusals';
import { useTranslation } from '@/i18n';
import { apiRequest } from '@/lib/http';
import type { ApprovalStepDto, ApproverChoices, ApproverPreviewDto, ReviewerOption } from '@/types/approvals';

/** The new preview in a refusal to send, when the approvers changed since they were shown. */
export function changedPreview(status: number, body: unknown): ApproverPreviewDto | null {
    if (status !== 409 || !body || typeof body !== 'object') return null;
    return (body as { preview?: ApproverPreviewDto }).preview ?? null;
}

/** Whether every step has the people it needs. */
export function isComplete(preview: ApproverPreviewDto, choices: ApproverChoices): boolean {
    return preview.steps.every((step) => (choices[step.step]?.length ?? 0) >= step.missing);
}

/** Drops picks that the steps no longer take, and people the flow now finds by itself. */
export function fittingChoices(preview: ApproverPreviewDto, choices: ApproverChoices): ApproverChoices {
    const kept: ApproverChoices = {};
    for (const step of preview.steps) {
        if (!step.accepts_choice) continue;
        const found = new Set(step.approvers.map(({ user }) => user.id));
        const users = (choices[step.step] ?? []).filter((user) => !found.has(user.id));
        if (users.length > 0) kept[step.step] = users;
    }
    return kept;
}

/** The people the sender picked for an earlier request, where the flow still leaves the choice open. */
export function choicesFrom(
    sent: ApprovalStepDto[],
    preview: ApproverPreviewDto,
    currentUserId: number | null,
): ApproverChoices {
    // Steps the sender added come before those of the flow.
    const added = sent.length - preview.steps.length;
    const choices: ApproverChoices = {};
    for (const step of preview.steps) {
        choices[step.step] = (sent[added + step.step - 1]?.reviewers ?? [])
            .filter((row) => row.picked_by === 'submitter' && row.origin === 'assigned')
            .filter((row) => row.decision !== 'removed' && row.decision !== 'handed_over')
            .filter((row) => !step.required_by_flow || row.user_id !== currentUserId)
            .flatMap((row) => (row.user ? [row.user] : []));
    }
    return fittingChoices(preview, choices);
}

/** People picked before a flow applied, put where that flow leaves the choice to the sender. */
export function choicesOf(
    users: ReviewerOption[],
    preview: ApproverPreviewDto,
    currentUserId: number | null,
): ApproverChoices {
    const choices: ApproverChoices = {};
    for (const step of preview.steps) {
        if (step.choice_reason !== 'submitter_choice') continue;
        choices[step.step] = users.filter((user) => !step.required_by_flow || user.id !== currentUserId);
    }
    return fittingChoices(preview, choices);
}

/** Who will be asked if an item is sent now, and who the sender picks where that is left open. */
export function useApproverPreview(entityType: string, entityId: number | null) {
    const { t } = useTranslation();
    const [preview, setPreview] = useState<ApproverPreviewDto | null>(null);
    const [choices, setChoices] = useState<ApproverChoices>({});
    const [error, setError] = useState<string | null>(null);
    const latest = useRef(0);

    const show = useCallback((next: ApproverPreviewDto) => {
        latest.current += 1;
        setPreview(next);
        setChoices((picked) => fittingChoices(next, picked));
        setError(null);
    }, []);

    const load = useCallback(async () => {
        latest.current += 1;
        const mine = latest.current;
        setError(null);
        if (entityId === null) return;
        const res = await apiRequest<ApproverPreviewDto>('/approvals/preview', {
            method: 'POST',
            body: { entity_type: entityType, entity_id: entityId },
            fallbackError: t('errors.serverErrorTitle'),
        });
        if (mine !== latest.current) return;
        if (res.ok && res.data) show(res.data);
        else setError(res.error && refusalText(res.error, t));
    }, [entityType, entityId, show, t]);

    useEffect(() => {
        setPreview(null);
        // Another item keeps the picks, as far as its own preview still takes them.
        if (entityId === null) setChoices({});
        void load();
    }, [load, entityId]);

    const body = useMemo(
        () =>
            preview?.configured
                ? {
                      approver_choices: Object.fromEntries(
                          Object.entries(choices).map(([step, users]) => [step, users.map((user) => user.id)]),
                      ),
                      preview_token: preview.preview_token,
                  }
                : { preview_token: preview?.preview_token },
        [preview, choices],
    );

    return {
        preview,
        choices,
        setChoices,
        error,
        reload: load,
        show,
        /** What to add to the request being sent. */
        body,
        ready: preview !== null && (!preview.configured || isComplete(preview, choices)),
    };
}
