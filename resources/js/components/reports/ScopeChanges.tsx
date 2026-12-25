import { type TranslationKey, useTranslation } from '@/i18n';
import { formatNumber } from './reportData';
import { IssueLink, ReportCard, ReportTable } from './ReportPage';

export interface ScopeChange {
    date: string;
    occurred_at: string;
    issue_id: number;
    issue_key: string;
    event_type: 'added' | 'removed' | 'points_changed' | 'completed';
    delta_points: number;
}

const EVENTS = {
    added: 'agile.reports.scopeAdded',
    removed: 'agile.reports.scopeRemoved',
    points_changed: 'agile.reports.scopeReestimated',
    completed: 'agile.reports.completed',
} as const satisfies Record<ScopeChange['event_type'], TranslationKey>;

export function ScopeChanges({ changes }: { changes: ScopeChange[] }) {
    const { t, locale } = useTranslation();
    if (!changes.length) return null;
    return (
        <ReportCard title={t('agile.reports.scopeCreepTitle')} flush>
            <ReportTable
                rows={changes}
                rowKey={(change, index) => `${change.issue_id}-${index}`}
                columns={[
                    { title: t('ui.colDate'), cell: (change) => change.date },
                    { title: t('ui.colIssue'), cell: (change) => <IssueLink issueKey={change.issue_key} /> },
                    { title: t('ui.colEvent'), cell: (change) => t(EVENTS[change.event_type]) },
                    {
                        title: t('ui.colDelta'),
                        align: 'right',
                        cell: (change) =>
                            `${change.delta_points > 0 ? '+' : ''}${formatNumber(change.delta_points, locale)}`,
                    },
                ]}
            />
        </ReportCard>
    );
}

export function netScopeChange(changes: ScopeChange[]): string {
    const net = changes.reduce((sum, change) => sum + change.delta_points, 0);
    return `${net > 0 ? '+' : ''}${Math.round(net * 100) / 100}`;
}
