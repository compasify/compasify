import type { CustomFieldDto } from '../../types/search';
import type { DueDateBucket, FormulaEvalResult, FormulaValue, TableIssueRowDto } from '../../types/views';

export interface TableGroupHeaderItem {
    kind: 'group';
    groupKey: string;
    label: string;
    count: number;
    sumPoints: number;
    donePercent: number;
    collapsed: boolean;
}

export interface TableRowItem {
    kind: 'row';
    issue: TableIssueRowDto;
    groupKey: string;
}

export type FlatTableItem = TableGroupHeaderItem | TableRowItem;

export interface GroupingLabels {
    unassigned?: string;
    noDueDate?: string;
    overdue?: string;
    today?: string;
    thisWeek?: string;
    later?: string;
    unlabeled?: string;
    empty?: string;
}

export interface GroupTableIssuesParams {
    issues: TableIssueRowDto[];
    groupBy: string | null | undefined;
    collapsedGroups?: Set<string>;
    formulaResultsByIssue?: Map<number, Record<string, FormulaEvalResult>>;
    rollupValuesByIssue?: Map<number, Record<string, FormulaValue>>;
    epicsById?: Map<number, { id: number; key: string; summary: string }>;
    customFields?: CustomFieldDto[];
    todayIso?: string;
    labels?: GroupingLabels;
}

function resolveTodayIso(todayIso?: string): string {
    if (todayIso) return todayIso;
    const now = new Date();
    const y = now.getUTCFullYear();
    const m = String(now.getUTCMonth() + 1).padStart(2, '0');
    const d = String(now.getUTCDate()).padStart(2, '0');
    return `${y}-${m}-${d}`;
}

function addDaysIso(isoDate: string, days: number): string {
    const [y, m, d] = isoDate.slice(0, 10).split('-').map(Number);
    const dt = new Date(Date.UTC(y, m - 1, d + days));
    const yy = dt.getUTCFullYear();
    const mm = String(dt.getUTCMonth() + 1).padStart(2, '0');
    const dd = String(dt.getUTCDate()).padStart(2, '0');
    return `${yy}-${mm}-${dd}`;
}

export function getDueDateBucket(
    dueDate: string | null | undefined,
    statusCategory: string | undefined,
    todayIso?: string,
): DueDateBucket {
    if (!dueDate) return 'no_due_date';
    const day = dueDate.slice(0, 10);
    const today = resolveTodayIso(todayIso);
    if (day < today && statusCategory !== 'done') return 'overdue';
    if (day === today) return 'today';
    const weekEnd = addDaysIso(today, 7);
    if (day > today && day <= weekEnd) return 'this_week';
    if (day < today) return 'later';
    return 'later';
}

const DUE_BUCKET_ORDER: Record<DueDateBucket, number> = {
    overdue: 0,
    today: 1,
    this_week: 2,
    later: 3,
    no_due_date: 4,
};

function formatGroupRawValue(val: unknown, emptyLabel: string): string {
    if (val === null || val === undefined || val === '') return emptyLabel;
    if (Array.isArray(val)) return val.length === 0 ? emptyLabel : val.map(String).join(', ');
    if (typeof val === 'boolean') return val ? 'true' : 'false';
    if (typeof val === 'string' || typeof val === 'number') return String(val);
    return JSON.stringify(val);
}

export function groupTableIssues({
    issues,
    groupBy,
    collapsedGroups,
    formulaResultsByIssue,
    rollupValuesByIssue,
    epicsById,
    todayIso,
    labels,
}: GroupTableIssuesParams): FlatTableItem[] {
    if (!groupBy || groupBy === 'none') {
        return issues.map((issue) => ({ kind: 'row', issue, groupKey: '__all__' }));
    }

    const unassignedLabel = labels?.unassigned ?? 'Unassigned';
    const noDueDateLabel = labels?.noDueDate ?? 'No due date';
    const overdueLabel = labels?.overdue ?? 'Overdue';
    const todayLabel = labels?.today ?? 'Today';
    const thisWeekLabel = labels?.thisWeek ?? 'This week';
    const laterLabel = labels?.later ?? 'Later';
    const unlabeledLabel = labels?.unlabeled ?? 'Unlabeled';
    const emptyLabel = labels?.empty ?? '—';

    const today = resolveTodayIso(todayIso);
    const groupsMap = new Map<string, { label: string; sortRank: number; items: TableIssueRowDto[] }>();

    const pushToGroup = (key: string, label: string, issue: TableIssueRowDto, sortRank = 0) => {
        let entry = groupsMap.get(key);
        if (!entry) {
            entry = { label, sortRank, items: [] };
            groupsMap.set(key, entry);
        }
        entry.items.push(issue);
    };

    for (const issue of issues) {
        if (groupBy === 'status') {
            pushToGroup(`status:${issue.status_id}`, issue.status?.name ?? emptyLabel, issue);
        } else if (groupBy === 'priority') {
            pushToGroup(
                `priority:${issue.priority_id}`,
                issue.priority?.name ?? emptyLabel,
                issue,
                issue.priority?.rank ?? 999,
            );
        } else if (groupBy === 'issue_type') {
            pushToGroup(`issue_type:${issue.issue_type_id}`, issue.issue_type?.name ?? emptyLabel, issue);
        } else if (groupBy === 'assignee') {
            pushToGroup(
                `assignee:${issue.assignee_id ?? 'none'}`,
                issue.assignee?.name ?? unassignedLabel,
                issue,
                issue.assignee_id ? 0 : 1,
            );
        } else if (groupBy === 'team') {
            pushToGroup(
                `team:${issue.team_id ?? 'none'}`,
                issue.team?.name ?? unassignedLabel,
                issue,
                issue.team_id ? 0 : 1,
            );
        } else if (groupBy === 'epic') {
            if (!issue.epic_id) {
                pushToGroup('epic:none', unassignedLabel, issue, 1);
            } else {
                const epicMeta = epicsById?.get(issue.epic_id);
                const label = epicMeta ? `${epicMeta.key} · ${epicMeta.summary}` : `Epic #${issue.epic_id}`;
                pushToGroup(`epic:${issue.epic_id}`, label, issue, 0);
            }
        } else if (groupBy === 'sprint') {
            pushToGroup(
                `sprint:${issue.sprint_id ?? 'none'}`,
                issue.sprint?.name ?? unassignedLabel,
                issue,
                issue.sprint_id ? 0 : 1,
            );
        } else if (groupBy === 'labels') {
            if (!issue.labels || issue.labels.length === 0) {
                pushToGroup('labels:none', unlabeledLabel, issue, 1);
            } else {
                for (const lbl of issue.labels) {
                    pushToGroup(`labels:${lbl.id}`, lbl.name, issue, 0);
                }
            }
        } else if (groupBy === 'due_date') {
            const bucket = getDueDateBucket(issue.due_date, issue.status?.category, today);
            const bucketLabel =
                bucket === 'overdue'
                    ? overdueLabel
                    : bucket === 'today'
                      ? todayLabel
                      : bucket === 'this_week'
                        ? thisWeekLabel
                        : bucket === 'later'
                          ? laterLabel
                          : noDueDateLabel;
            pushToGroup(`due:${bucket}`, bucketLabel, issue, DUE_BUCKET_ORDER[bucket]);
        } else if (groupBy === 'start_date' || groupBy === 'summary' || groupBy === 'key') {
            const value = issue[groupBy];
            pushToGroup(`${groupBy}:${value ?? ''}`, value || emptyLabel, issue, value ? 0 : 1);
        } else if (
            groupBy === 'story_points' ||
            groupBy === 'original_estimate_minutes' ||
            groupBy === 'remaining_estimate_minutes' ||
            groupBy === 'time_spent_minutes'
        ) {
            const value = issue[groupBy];
            const label = value == null ? emptyLabel : `${value}${groupBy === 'story_points' ? '' : 'm'}`;
            pushToGroup(`${groupBy}:${value ?? ''}`, label, issue, value ?? Number.MAX_SAFE_INTEGER);
        } else if (groupBy.startsWith('cf_')) {
            const val = issue.custom_fields?.[groupBy];
            const label = formatGroupRawValue(val, emptyLabel);
            pushToGroup(`${groupBy}:${label}`, label, issue, label === emptyLabel ? 1 : 0);
        } else if (groupBy.startsWith('formula:')) {
            const key = groupBy.slice('formula:'.length);
            const evalRes = formulaResultsByIssue?.get(issue.id)?.[key];
            const label = evalRes
                ? evalRes.ok
                    ? formatGroupRawValue(evalRes.value, emptyLabel)
                    : `#${evalRes.code}`
                : emptyLabel;
            pushToGroup(`formula:${key}:${label}`, label, issue, label === emptyLabel ? 1 : 0);
        } else if (groupBy.startsWith('rollup:')) {
            const key = groupBy.slice('rollup:'.length);
            const val = rollupValuesByIssue?.get(issue.id)?.[key];
            const label = formatGroupRawValue(val, emptyLabel);
            pushToGroup(`rollup:${key}:${label}`, label, issue, label === emptyLabel ? 1 : 0);
        } else {
            pushToGroup('__all__', emptyLabel, issue);
        }
    }

    const entries = Array.from(groupsMap.entries());
    if (groupBy === 'due_date' || groupBy === 'priority') {
        entries.sort((a, b) => a[1].sortRank - b[1].sortRank);
    } else if (
        groupBy === 'start_date' ||
        groupBy === 'story_points' ||
        groupBy.endsWith('_minutes') ||
        groupBy === 'assignee' ||
        groupBy === 'team' ||
        groupBy === 'epic' ||
        groupBy === 'sprint' ||
        groupBy === 'labels'
    ) {
        entries.sort((a, b) => {
            if (a[1].sortRank !== b[1].sortRank) return a[1].sortRank - b[1].sortRank;
            return a[1].label.localeCompare(b[1].label);
        });
    }

    const flat: FlatTableItem[] = [];
    for (const [groupKey, group] of entries) {
        const count = group.items.length;
        let sumPoints = 0;
        let doneCount = 0;
        for (const item of group.items) {
            if (typeof item.story_points === 'number' && Number.isFinite(item.story_points)) {
                sumPoints += item.story_points;
            }
            if (item.status?.category === 'done') {
                doneCount += 1;
            }
        }
        const donePercent = count === 0 ? 0 : Math.round((doneCount / count) * 1000) / 10;
        const collapsed = Boolean(collapsedGroups?.has(groupKey));

        flat.push({
            kind: 'group',
            groupKey,
            label: group.label,
            count,
            sumPoints,
            donePercent,
            collapsed,
        });

        if (!collapsed) {
            for (const issue of group.items) {
                flat.push({
                    kind: 'row',
                    issue,
                    groupKey,
                });
            }
        }
    }

    return flat;
}
