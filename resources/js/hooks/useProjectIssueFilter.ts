import { useCallback, useEffect, useMemo, useState } from 'react';
import { usePage } from '@inertiajs/react';
import type { SharedPageProps } from '@/types/auth';
import { EMPTY_FILTERS, hasAnyFilter, matchesFilters } from '@/components/boards/boardView';
import { buildJsonHeaders } from '@/lib/http';
import { useInitialSharedFilters } from './useSharedFilters';
import type { TableDataResponse, TableIssueRowDto } from '@/types/views';

function unique<T extends { id: number }>(items: T[]) {
    return [...new Map(items.map((item) => [item.id, item])).values()];
}

// Only expose complete results: a partial page would give misleading dashboard totals.
export function useProjectIssueFilter(projectId: number, enabled = true) {
    const shared = useInitialSharedFilters(projectId);
    const { projectContext } = usePage<SharedPageProps>().props;
    const [filters, setFilters] = useState({ ...EMPTY_FILTERS, ...shared });
    const [loaded, setLoaded] = useState<{ projectId: number; rows: TableIssueRowDto[]; failed: boolean }>();
    const [revision, setRevision] = useState(0);
    const refresh = useCallback(() => setRevision((n) => n + 1), []);
    useEffect(() => {
        if (!enabled) return;
        const controller = new AbortController();
        async function load() {
            const rows: TableIssueRowDto[] = [];
            for (;;) {
                const response = await fetch(
                    `/projects/${projectId}/issues/table-data?offset=${rows.length}&limit=15000`,
                    { signal: controller.signal, headers: buildJsonHeaders() },
                );
                if (!response.ok) throw new Error('Issue data unavailable');
                const page: TableDataResponse = await response.json();
                if (page.has_more && !page.rows.length) throw new Error('Incomplete issue data');
                rows.push(...page.rows);
                if (!page.has_more) break;
            }
            if (!controller.signal.aborted) setLoaded({ projectId, rows: unique(rows), failed: false });
        }
        void load().catch(() => {
            if (!controller.signal.aborted) setLoaded({ projectId, rows: [], failed: true });
        });
        return () => controller.abort();
    }, [projectId, enabled, projectContext, revision]);
    const data = enabled && loaded?.projectId === projectId ? loaded : null;
    const catalog = useMemo(() => {
        const issues = data?.rows ?? [];
        const byId = new Map(issues.map((row) => [row.id, row]));
        const parents = new Set(issues.map((row) => row.parent_id));
        const metadata = {
            users: unique(issues.flatMap((r) => (r.assignee ? [r.assignee] : []))),
            statuses: unique(issues.map((r) => r.status)),
            priorities: unique(issues.map((r) => r.priority)),
            issueTypes: unique(issues.map((r) => r.issue_type)),
            labels: unique(issues.flatMap((r) => r.labels)),
            teams: unique(issues.flatMap((r) => (r.team ? [r.team] : []))),
            epics: issues.filter((r) => r.issue_type.slug === 'epic'),
        };
        return { issues, byId, metadata, parents };
    }, [data]);
    const active = !!data && !data.failed && hasAnyFilter(filters);
    const matches = useMemo(() => {
        if (!active) return catalog.issues;
        const fields = { ...filters, text: '' };
        const term = filters.text.trim().toLowerCase();
        return catalog.issues.filter(
            (row) =>
                matchesFilters(
                    filters.subtasks === 'has_subtasks'
                        ? { ...row, subtask_count: catalog.parents.has(row.id) ? 1 : 0 }
                        : row,
                    fields,
                ) &&
                (!term ||
                    [row.key, row.summary, row.assignee?.name, row.team?.name].some((s) =>
                        s?.toLowerCase().includes(term),
                    )),
        );
    }, [catalog, active, filters]);
    return {
        ...catalog,
        active,
        matches,
        ready: !!data,
        failed: data?.failed,
        /** Load the rows again after an issue changed, keeping the current ones until then. */
        refresh,
        toolbar: {
            projectId,
            issues: catalog.issues,
            metadata: catalog.metadata,
            filters,
            onFiltersChange: setFilters,
            onClearAll: () => setFilters(EMPTY_FILTERS),
        },
    };
}
