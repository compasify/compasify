import { Link } from '@inertiajs/react';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { useTranslation } from '@/i18n';

export interface WeeklyActivityPoint {
    date: string;
    created: number;
    resolved: number;
    updated?: number;
}

export function WeeklyActivity({
    points,
    reportUrl,
    dueSoon,
}: {
    points: WeeklyActivityPoint[];
    reportUrl?: string;
    dueSoon?: number;
}) {
    const { t } = useTranslation();
    const columns: ('created' | 'resolved' | 'updated')[] = ['created', 'resolved'];
    if (points.some((point) => point.updated !== undefined)) columns.push('updated');
    const labels = {
        created: t('agile.reports.createdSeries'),
        resolved: t('agile.reports.resolvedSeries'),
        updated: t('projectWidgets.updated'),
    };

    return (
        <Card>
            <CardHeader className="flex flex-row items-center justify-between gap-3 pb-2">
                <CardTitle className="text-sm font-semibold">{t('projectWidgets.weekly')}</CardTitle>
                {reportUrl && (
                    <Link href={reportUrl} className="text-xs text-[var(--accent-fg)] hover:underline">
                        {t('agile.reports.createdResolvedTitle')}
                    </Link>
                )}
            </CardHeader>
            <CardContent>
                {points.some((point) => columns.some((column) => point[column])) ? (
                    <table className="w-full text-left text-sm tabular-nums">
                        <thead className="text-xs text-[var(--text-muted)]">
                            <tr>
                                <th scope="col">{t('projectWidgets.utcDate')}</th>
                                {columns.map((column) => (
                                    <th key={column} scope="col" className="p-1 text-right">
                                        {labels[column]}
                                    </th>
                                ))}
                            </tr>
                        </thead>
                        <tbody>
                            {points.map((point) => (
                                <tr key={point.date} className="border-t border-[var(--border-subtle)]">
                                    <th scope="row" className="py-1 font-normal">
                                        <time dateTime={point.date}>{point.date}</time>
                                    </th>
                                    {columns.map((column) => (
                                        <td key={column} className="p-1 text-right">
                                            {point[column]}
                                        </td>
                                    ))}
                                </tr>
                            ))}
                        </tbody>
                        <tfoot className="border-t border-[var(--border-default)] font-semibold">
                            <tr>
                                <th scope="row" className="py-1">
                                    {t('projectWidgets.totals')}
                                </th>
                                {columns.map((column) => (
                                    <td key={column} className="p-1 text-right">
                                        {points.reduce((sum, point) => sum + (point[column] ?? 0), 0)}
                                    </td>
                                ))}
                            </tr>
                        </tfoot>
                    </table>
                ) : (
                    <p className="py-6 text-center text-xs text-[var(--text-muted)]">
                        {t('projects.summaryPage.noData')}
                    </p>
                )}
                {dueSoon !== undefined && (
                    <p className="mt-3 border-t border-[var(--border-subtle)] pt-3 text-sm">
                        {t('projectWidgets.dueSoon', { count: dueSoon })}
                    </p>
                )}
            </CardContent>
        </Card>
    );
}
