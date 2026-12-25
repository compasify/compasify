import { router } from '@inertiajs/react';
import type { BoardFilters } from '@/components/boards/boardView';
import { useTranslation } from '@/i18n';
import type { ReportSlug } from './reportCatalog';
import { OptionSelect, PeriodSelect } from './ReportPage';

export interface WorkFilterValues {
    days: number;
    issue_type_id: number | null;
    /** A user id, or `none` for work nobody is assigned to. */
    assignee: string | null;
}

interface FilterOption {
    id: number;
    name: string;
}

/** What the analysis reports send back about the filters in use. */
export interface AnalysisFilters extends WorkFilterValues {
    issue_types: FilterOption[];
    assignees: FilterOption[];
    open_status_ids: number[];
}

export function filterParams({ days, issue_type_id, assignee }: WorkFilterValues) {
    return {
        days,
        ...(issue_type_id ? { issue_type_id } : {}),
        ...(assignee ? { assignee } : {}),
    };
}

/** The same filters for the project list, so a number opens the items behind it. */
export function listFilters({ issue_type_id, assignee }: WorkFilterValues): Partial<BoardFilters> {
    return {
        typeIds: issue_type_id ? [issue_type_id] : [],
        assigneeIds: assignee ? [assignee === 'none' ? 'none' : Number(assignee)] : [],
    };
}

export function openReport(projectId: number, slug: ReportSlug, params: Record<string, string | number>) {
    router.get(`/projects/${projectId}/reports/${slug}`, params, {
        preserveState: true,
        preserveScroll: true,
        replace: true,
    });
}

export function WorkFilters({
    filters,
    issueTypes,
    assignees,
    period = true,
    onChange,
}: {
    filters: WorkFilterValues;
    issueTypes: FilterOption[];
    assignees: FilterOption[];
    period?: boolean;
    onChange: (change: Partial<WorkFilterValues>) => void;
}) {
    const { t } = useTranslation();
    const option = ({ id, name }: FilterOption) => ({ value: String(id), label: name });
    return (
        <>
            {period && <PeriodSelect days={filters.days} onChange={(days) => onChange({ days })} />}
            <OptionSelect
                label={t('agile.reports.filterType')}
                value={filters.issue_type_id ? String(filters.issue_type_id) : 'all'}
                onChange={(value) => onChange({ issue_type_id: value === 'all' ? null : Number(value) })}
                options={[{ value: 'all', label: t('agile.reports.allTypes') }, ...issueTypes.map(option)]}
                testId="report-filter-type"
            />
            <OptionSelect
                label={t('agile.reports.filterAssignee')}
                value={filters.assignee || 'all'}
                onChange={(value) => onChange({ assignee: value === 'all' ? null : value })}
                options={[
                    { value: 'all', label: t('agile.reports.allAssignees') },
                    { value: 'none', label: t('agile.reports.noAssignee') },
                    ...assignees.map(option),
                ]}
                className="w-48"
                testId="report-filter-assignee"
            />
        </>
    );
}
