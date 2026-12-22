import { BadgeCheck } from 'lucide-react';
import { useTranslation } from '@/i18n';

export interface DocsAiCitation {
    page_id: number;
    title: string;
    heading_anchor?: string | null;
    heading_path: string;
    url: string;
    verification_status: string;
    verified_at?: string | null;
    snippet: string;
}

export interface DocsAiAskResponse {
    answer: string;
    /** Pages the answer actually cites. */
    citations: DocsAiCitation[];
    /** Pages that matched the question but were not cited. */
    related: DocsAiCitation[];
    grounded: boolean;
    model?: string | null;
    hits_count: number;
}

/** An AI answer with the sources it used kept apart from pages that merely matched. */
export function AskAnswer({
    result,
    onOpen,
}: {
    result: DocsAiAskResponse;
    onOpen: (citation: DocsAiCitation) => void;
}) {
    const { t } = useTranslation();
    const found = result.hits_count > 0;

    const list = (items: DocsAiCitation[], title: string, testId: string) =>
        items.length > 0 && (
            <div className="space-y-1.5" data-testid={testId}>
                <p className="text-[11px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">{title}</p>
                {items.map((c, index) => (
                    <button
                        key={`${c.page_id}-${c.heading_anchor ?? index}`}
                        type="button"
                        onClick={() => onOpen(c)}
                        data-testid={`docs-ai-citation-${c.page_id}`}
                        className="flex w-full cursor-pointer flex-col gap-0.5 rounded-md border border-[var(--border-default)] bg-[var(--bg-elevated)] px-3 py-2 text-left hover:border-[var(--accent-primary)] hover:bg-[var(--bg-hover)]"
                    >
                        <span className="flex items-center gap-1.5 text-xs font-medium text-[var(--text-primary)]">
                            <span className="truncate">{c.title}</span>
                            {c.verification_status === 'verified' && (
                                <BadgeCheck
                                    className="h-3.5 w-3.5 shrink-0 text-[var(--status-done-fg)]"
                                    aria-label={t('docs.ai.verifiedOfficial')}
                                    data-testid={`docs-ai-verified-badge-${c.page_id}`}
                                />
                            )}
                        </span>
                        {c.heading_path && (
                            <span className="truncate text-[11px] text-[var(--text-secondary)]">{c.heading_path}</span>
                        )}
                        <span className="line-clamp-2 text-xs text-[var(--text-muted)]">{c.snippet}</span>
                    </button>
                ))}
            </div>
        );

    return (
        <div className="space-y-3" data-testid="docs-ai-ask-result">
            <div className="rounded-lg border border-[var(--border-default)] bg-[var(--bg-surface)] p-3 text-sm leading-relaxed text-[var(--text-primary)]">
                <p className="whitespace-pre-wrap">{found ? result.answer : t('docs.ai.noGroundedResults')}</p>
            </div>
            {found && !result.grounded && (
                <p className="text-xs text-[var(--warning-fg)]" data-testid="docs-ai-uncited">
                    {t('docs.ai.noSourceCited')}
                </p>
            )}
            {list(result.citations, t('docs.ai.citationsTitle'), 'docs-ai-sources')}
            {list(result.related ?? [], t('docs.ai.relatedTitle'), 'docs-ai-related')}
        </div>
    );
}
