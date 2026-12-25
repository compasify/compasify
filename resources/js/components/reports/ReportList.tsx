import { Link } from '@inertiajs/react';
import { ProjectSearch, useProjectSearch } from '@/components/shell/ProjectSearch';
import { useTranslation } from '@/i18n';
import { NEEDS_LABEL, REPORT_GROUPS, type ReportNeeds, REPORTS, reportSlugs } from './reportCatalog';

export function ReportList({ projectId, available }: { projectId: number; available: Record<ReportNeeds, boolean> }) {
    const { t } = useTranslation();
    const search = useProjectSearch();
    const visible = reportSlugs()
        .map((slug) => ({ slug, needs: undefined as ReportNeeds | undefined, ...REPORTS[slug] }))
        .filter((report) => search.matches(t(report.title), t(report.desc)));

    return (
        <section className="space-y-4 pt-2">
            <div className="flex flex-wrap items-center justify-between gap-3">
                <h2 className="text-base font-semibold">{t('agile.reports.allReports')}</h2>
                <div>
                    <ProjectSearch {...search.controls} empty={!visible.length} />
                </div>
            </div>
            {REPORT_GROUPS.map((group) => {
                const reports = visible.filter((report) => report.group === group.id);
                if (!reports.length) return null;
                return (
                    <div key={group.id} className="space-y-2">
                        <h3 className="text-xs font-semibold text-[var(--text-muted)]">{t(group.title)}</h3>
                        <div className="grid gap-3 sm:grid-cols-2 lg:grid-cols-3">
                            {reports.map((report) => {
                                const Icon = report.icon;
                                const missing = report.needs && !available[report.needs] ? report.needs : null;
                                return (
                                    <Link
                                        key={report.slug}
                                        href={`/projects/${projectId}/reports/${report.slug}`}
                                        data-testid={`report-card-${report.slug}`}
                                        className="group flex items-start gap-3 rounded-lg border border-[var(--border-default)] bg-[var(--bg-elevated)] p-3.5 shadow-2xs transition-colors hover:border-[var(--accent-primary)]/50 hover:bg-[var(--bg-hover)]/30 focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)] focus-visible:outline-none"
                                    >
                                        <span
                                            className={`flex size-9 shrink-0 items-center justify-center rounded-lg ${
                                                missing
                                                    ? 'bg-[var(--bg-subtle)] text-[var(--text-muted)]'
                                                    : 'bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                            }`}
                                        >
                                            <Icon className="size-4.5" />
                                        </span>
                                        <span className="min-w-0">
                                            <span className="block text-sm font-semibold group-hover:text-[var(--accent-fg)]">
                                                {t(report.title)}
                                            </span>
                                            <span className="mt-0.5 block text-xs leading-relaxed text-[var(--text-muted)]">
                                                {t(report.desc)}
                                            </span>
                                            {missing && (
                                                <span className="mt-1.5 inline-block rounded bg-[var(--bg-subtle)] px-1.5 py-0.5 text-[11px] font-medium text-[var(--text-secondary)]">
                                                    {t(NEEDS_LABEL[missing])}
                                                </span>
                                            )}
                                        </span>
                                    </Link>
                                );
                            })}
                        </div>
                    </div>
                );
            })}
        </section>
    );
}
