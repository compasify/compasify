import { TriangleAlert } from 'lucide-react';
import { useTranslation } from '@/i18n';

/** What the server recorded about a project item when it was sent, and whether it has moved on since. */
export function ApprovalSentFacts({
    entityType,
    meta,
    changed,
}: {
    entityType: string;
    meta: Record<string, unknown>;
    changed: boolean;
}) {
    const { t, locale } = useTranslation();
    const language = locale === 'vi' ? 'vi-VN' : 'en-US';

    const text = (key: string) => {
        const value = meta[key];
        return typeof value === 'string' || typeof value === 'number' ? String(value) : '';
    };
    const date = (key: string) =>
        text(key) && new Date(`${text(key)}T00:00:00`).toLocaleDateString(language, { dateStyle: 'medium' });
    const money = (key: string) => {
        const cents = meta[key];
        if (typeof cents !== 'number') return '';
        const amount = (cents / 100).toLocaleString(language, { minimumFractionDigits: 2 });
        return `${text('currency_code')} ${amount}`.trim();
    };

    const rows: [string, string][] =
        {
            issue: [
                [t('governanceHub.sentSummary'), text('summary')],
                [t('governanceHub.sentDescriptionRevision'), text('description_version')],
            ],
            attachment: [
                [t('governanceHub.sentFile'), text('filename')],
                [t('governanceHub.sentFileVersion'), text('version_number')],
            ],
            phase_gate: [
                [t('governanceHub.sentName'), text('name')],
                [t('governanceHub.sentStartDate'), date('start_date')],
                [t('governanceHub.sentEndDate'), date('end_date')],
            ],
            budget: [
                [t('governanceHub.sentName'), text('name')],
                [t('governanceHub.sentBudgetType'), text('budget_type')],
                [t('governanceHub.sentFiscalYear'), text('fiscal_year')],
                [t('governanceHub.sentLaborPlan'), money('planned_labor_cents')],
                [t('governanceHub.sentOtherPlan'), money('planned_non_labor_cents')],
            ],
        }[entityType]?.filter((row): row is [string, string] => row[1] !== '') ?? [];

    return (
        <>
            {rows.length > 0 && (
                <div className="space-y-1" data-testid="approval-sent-facts">
                    <p className="text-xs font-medium text-[var(--text-secondary)]">{t('governanceHub.sentFacts')}</p>
                    <dl className="grid grid-cols-[auto_minmax(0,1fr)] gap-x-3 gap-y-0.5 text-xs">
                        {rows.map(([label, value]) => (
                            <div key={label} className="contents">
                                <dt className="text-[var(--text-muted)]">{label}</dt>
                                <dd className="wrap-anywhere text-[var(--text-primary)]">{value}</dd>
                            </div>
                        ))}
                    </dl>
                </div>
            )}
            {changed && (
                <p className="flex items-start gap-1.5 text-xs text-[var(--warning-fg)]" role="status">
                    <TriangleAlert className="mt-0.5 h-3.5 w-3.5 shrink-0" />
                    {t('governanceHub.changedSinceSent')}
                </p>
            )}
        </>
    );
}
