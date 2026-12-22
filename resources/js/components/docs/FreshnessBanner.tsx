import { History, Loader2, WandSparkles } from 'lucide-react';
import { useEffect, useState } from 'react';
import { Button } from '@/components/ui/button';
import { type TranslationKey, useTranslation } from '@/i18n';
import { docsRequest } from '@/lib/docsApi';

export interface FreshnessSignal {
    kind: 'done' | 'released' | 'merged';
    issue_key: string;
    summary: string;
    detail: string | null;
    url: string;
    at: string;
}

/** What changed, as plain lines an AI editor can act on. */
export function describeChanges(signals: FreshnessSignal[]): string {
    return signals
        .map((s) => {
            const what =
                s.kind === 'released'
                    ? `released in ${s.detail}`
                    : s.kind === 'merged'
                      ? `merged: ${s.detail}`
                      : 'done';
            return `- ${s.issue_key} "${s.summary}" is ${what} (${s.at.slice(0, 10)})`;
        })
        .join('\n')
        .slice(0, 4000);
}

/** Warns that work a page talks about has moved on, until someone updates or confirms the page. */
export function FreshnessBanner({
    pageId,
    updatedAt,
    onAiUpdate,
}: {
    pageId: number;
    /** The page is checked again after it is edited. */
    updatedAt: string | null | undefined;
    /** Absent when this reader cannot ask AI to draft an update. */
    onAiUpdate?: (changes: string) => Promise<void>;
}) {
    const { t } = useTranslation();
    const [state, setState] = useState<{ signals: FreshnessSignal[]; canReview: boolean }>({
        signals: [],
        canReview: false,
    });
    const [busy, setBusy] = useState(false);

    useEffect(() => {
        let stale = false;
        void docsRequest<{ signals: FreshnessSignal[]; canReview: boolean }>('GET', `/docs/${pageId}/freshness`).then(
            (res) => {
                if (!stale && res.ok && res.data?.signals) setState(res.data);
            },
        );
        return () => {
            stale = true;
        };
    }, [pageId, updatedAt]);

    const { signals, canReview } = state;
    if (signals.length === 0) return null;

    const confirm = async () => {
        setBusy(true);
        const res = await docsRequest('POST', `/docs/${pageId}/freshness`, {});
        setBusy(false);
        if (res.ok) setState({ signals: [], canReview });
    };

    return (
        <aside
            className="mb-4 rounded-lg border border-[var(--warning-fg)]/35 bg-[var(--warning-bg)] p-3 text-xs print:hidden"
            data-testid="page-freshness-banner"
        >
            <p className="flex items-center gap-1.5 font-semibold text-[var(--warning-fg)]">
                <History className="h-3.5 w-3.5 shrink-0" />
                {t('docs.freshness.title')}
            </p>
            <ul className="mt-1.5 space-y-0.5 text-[var(--text-primary)]">
                {signals.slice(0, 5).map((s) => (
                    <li key={`${s.issue_key}-${s.kind}-${s.at}`}>
                        <a href={s.url} className="font-mono font-semibold text-[var(--accent-fg)] hover:underline">
                            {s.issue_key}
                        </a>{' '}
                        {t(`docs.freshness.${s.kind}` as TranslationKey, { detail: s.detail ?? '' })} — {s.summary}
                    </li>
                ))}
            </ul>
            {canReview && (
                <div className="mt-2 flex flex-wrap gap-2">
                    {onAiUpdate && (
                        <Button
                            type="button"
                            size="sm"
                            className="h-7 gap-1 px-2 text-xs"
                            disabled={busy}
                            data-testid="page-freshness-ai"
                            onClick={() => {
                                setBusy(true);
                                void onAiUpdate(describeChanges(signals)).finally(() => setBusy(false));
                            }}
                        >
                            {busy ? (
                                <Loader2 className="size-3.5 animate-spin" />
                            ) : (
                                <WandSparkles className="size-3.5" />
                            )}
                            {t('docs.freshness.aiUpdate')}
                        </Button>
                    )}
                    <Button
                        type="button"
                        variant="outline"
                        size="sm"
                        className="h-7 px-2 text-xs"
                        disabled={busy}
                        data-testid="page-freshness-confirm"
                        onClick={() => void confirm()}
                    >
                        {t('docs.freshness.stillAccurate')}
                    </Button>
                </div>
            )}
        </aside>
    );
}
