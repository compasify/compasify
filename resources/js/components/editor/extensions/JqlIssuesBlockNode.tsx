import { Link } from '@inertiajs/react';
import { echoIsConfigured, useEcho } from '@laravel/echo-react';
import { mergeAttributes, Node, type NodeViewProps, NodeViewWrapper, ReactNodeViewRenderer } from '@tiptap/react';
import {
    AlertTriangle,
    ArrowDown,
    ArrowUp,
    ArrowUpDown,
    Filter,
    KanbanSquare,
    ListFilter,
    RefreshCw,
    Settings2,
    Table2,
    Trash2,
} from 'lucide-react';
import { type ReactNode, useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { IssueTypeIcon, PriorityIcon } from '@/components/icons/JiraIcons';
import { Avatar, AvatarFallback, AvatarImage } from '@/components/ui/avatar';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Checkbox } from '@/components/ui/checkbox';
import { Input } from '@/components/ui/input';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Skeleton } from '@/components/ui/skeleton';
import { type TranslationKey, useTranslation } from '@/i18n';
import { docsRequest } from '@/lib/docsApi';
import type { StatusCategory } from '@/types/issue';
import { getInitials } from '@/lib/utils';

export type JqlIssuesViewMode = 'table' | 'board';

export type JqlIssueColumn = 'key' | 'summary' | 'status' | 'priority' | 'assignee' | 'story_points' | 'due_date';

export const ALLOWED_JQL_COLUMNS: JqlIssueColumn[] = [
    'key',
    'summary',
    'status',
    'priority',
    'assignee',
    'story_points',
    'due_date',
];

export const DEFAULT_JQL_COLUMNS: JqlIssueColumn[] = ['key', 'summary', 'status', 'priority', 'assignee'];
const MAX_JQL_LEN = 1000;
const MAX_SAVED_FILTER_NAME_LEN = 120;

export interface JqlIssuesMacroItem {
    id: number;
    key: string;
    summary: string;
    url: string;
    project_id: number;
    status: {
        id: number;
        name: string;
        slug: string;
        color: string;
        category: StatusCategory;
    };
    priority: {
        id: number;
        name: string;
        slug?: string;
        color: string;
        icon: string;
    };
    assignee: {
        id: number;
        name: string;
        avatar_url: string | null;
    } | null;
    story_points: number | null;
    due_date: string | null;
    issue_type: {
        name: string;
        slug: string;
        color: string;
    };
}

export interface JqlSavedFilterOption {
    id: number;
    name: string;
    jql: string;
    columns: JqlIssueColumn[];
}

export interface JqlIssuesMacroResponse {
    issues: JqlIssuesMacroItem[];
    total: number;
    jql: string;
    saved_filter_id: number | null;
    columns: JqlIssueColumn[];
    project_ids: number[];
    jql_error?: string;
}

export function sanitizeJqlViewMode(raw: unknown): JqlIssuesViewMode {
    return raw === 'board' ? 'board' : 'table';
}

export function sanitizeJqlLimit(raw: unknown): number {
    const n = Number(raw ?? 20);
    if (!Number.isFinite(n)) return 20;
    return Math.min(50, Math.max(1, Math.round(n)));
}

export function sanitizeJqlColumns(raw: unknown): JqlIssueColumn[] {
    if (!Array.isArray(raw)) return [...DEFAULT_JQL_COLUMNS];
    const seen = new Set<JqlIssueColumn>();
    const out: JqlIssueColumn[] = [];
    for (const item of raw) {
        if (typeof item === 'string') {
            const col = item.trim().toLowerCase() as JqlIssueColumn;
            if (ALLOWED_JQL_COLUMNS.includes(col) && !seen.has(col)) {
                seen.add(col);
                out.push(col);
            }
        }
    }
    return out.length > 0 ? out.slice(0, ALLOWED_JQL_COLUMNS.length) : [...DEFAULT_JQL_COLUMNS];
}

function parseColumnsAttr(raw: string | null): JqlIssueColumn[] {
    if (!raw) return [...DEFAULT_JQL_COLUMNS];
    try {
        return sanitizeJqlColumns(JSON.parse(raw) as unknown);
    } catch {
        return sanitizeJqlColumns(raw.split(','));
    }
}

function statusBadgeVariant(category: StatusCategory): 'default' | 'primary' | 'success' {
    if (category === 'done') return 'success';
    if (category === 'in_progress') return 'primary';
    return 'default';
}

const COLUMN_LABEL_KEYS: Record<JqlIssueColumn, TranslationKey> = {
    key: 'docs.jqlMacro.colKey',
    summary: 'docs.jqlMacro.colSummary',
    status: 'docs.jqlMacro.colStatus',
    priority: 'docs.jqlMacro.colPriority',
    assignee: 'docs.jqlMacro.colAssignee',
    story_points: 'docs.jqlMacro.colStoryPoints',
    due_date: 'docs.jqlMacro.colDueDate',
};

const BOARD_CATEGORY_KEYS: { category: StatusCategory; labelKey: TranslationKey }[] = [
    { category: 'to_do', labelKey: 'docs.jqlMacro.categoryToDo' },
    { category: 'in_progress', labelKey: 'docs.jqlMacro.categoryInProgress' },
    { category: 'done', labelKey: 'docs.jqlMacro.categoryDone' },
];

function JqlIssueEchoSubscriber({ id, onEvent }: { id: number; onEvent: () => void }) {
    useEcho(`issues.${id}`, 'IssueUpdated', onEvent, [onEvent]);
    return null;
}

function JqlBoardEchoSubscriber({ projectId, onEvent }: { projectId: number; onEvent: () => void }) {
    useEcho(`projects.${projectId}.board`, ['BoardCardMoved', 'SprintUpdated'], onEvent, [onEvent]);
    return null;
}

type SortState = {
    column: JqlIssueColumn;
    direction: 'asc' | 'desc';
} | null;

function compareIssueRows(a: JqlIssuesMacroItem, b: JqlIssuesMacroItem, col: JqlIssueColumn): number {
    switch (col) {
        case 'key':
            return a.key.localeCompare(b.key, undefined, { numeric: true });
        case 'summary':
            return a.summary.localeCompare(b.summary);
        case 'status':
            return a.status.name.localeCompare(b.status.name);
        case 'priority':
            return a.priority.name.localeCompare(b.priority.name);
        case 'assignee':
            return (a.assignee?.name ?? '').localeCompare(b.assignee?.name ?? '');
        case 'story_points':
            return (a.story_points ?? -1) - (b.story_points ?? -1);
        case 'due_date':
            return (a.due_date ?? '9999-12-31').localeCompare(b.due_date ?? '9999-12-31');
    }
}

export function JqlIssuesBlockCard({
    jql,
    savedFilterId = null,
    savedFilterName = null,
    viewMode = 'table',
    columns = DEFAULT_JQL_COLUMNS,
    limit = 20,
    headerActions,
    onViewModeChange,
}: {
    jql: string;
    savedFilterId?: number | null;
    savedFilterName?: string | null;
    viewMode?: JqlIssuesViewMode;
    columns?: JqlIssueColumn[];
    limit?: number;
    headerActions?: ReactNode;
    onViewModeChange?: (mode: JqlIssuesViewMode) => void;
}) {
    const { t } = useTranslation();
    const [localViewMode, setLocalViewMode] = useState<JqlIssuesViewMode>(viewMode);
    const [loading, setLoading] = useState(false);
    const [issues, setIssues] = useState<JqlIssuesMacroItem[]>([]);
    const [projectIds, setProjectIds] = useState<number[]>([]);
    const [total, setTotal] = useState<number>(0);
    const [jqlError, setJqlError] = useState<string | null>(null);
    const [revision, setRevision] = useState(0);
    const [sortState, setSortState] = useState<SortState>(null);

    const refreshDebounceRef = useRef<number | null>(null);

    useEffect(() => {
        setLocalViewMode(viewMode);
    }, [viewMode]);

    const activeViewMode = onViewModeChange ? viewMode : localViewMode;
    const handleViewModeSwitch = (mode: JqlIssuesViewMode) => {
        if (onViewModeChange) {
            onViewModeChange(mode);
        } else {
            setLocalViewMode(mode);
        }
    };

    const scheduleRefresh = useCallback(() => {
        if (typeof window === 'undefined') return;
        if (refreshDebounceRef.current !== null) {
            window.clearTimeout(refreshDebounceRef.current);
        }
        refreshDebounceRef.current = window.setTimeout(() => {
            refreshDebounceRef.current = null;
            setRevision((r) => r + 1);
        }, 250);
    }, []);

    useEffect(() => {
        return () => {
            if (refreshDebounceRef.current !== null) {
                window.clearTimeout(refreshDebounceRef.current);
            }
        };
    }, []);

    const hasQuery = Boolean(savedFilterId && savedFilterId > 0) || jql.trim().length > 0;
    const columnsCsv = columns.join(',');

    const fetchIssues = useCallback(async () => {
        if (!hasQuery) {
            setIssues([]);
            setProjectIds([]);
            setTotal(0);
            setJqlError(null);
            setLoading(false);
            return;
        }
        setLoading(true);
        const qs = new URLSearchParams();
        if (savedFilterId && savedFilterId > 0) {
            qs.set('saved_filter_id', String(savedFilterId));
        } else {
            qs.set('jql', jql.trim());
        }
        if (columnsCsv) {
            qs.set('columns', columnsCsv);
        }
        qs.set('limit', String(limit));

        const res = await docsRequest<JqlIssuesMacroResponse>('GET', `/docs/macros/jql-issues?${qs.toString()}`);
        setLoading(false);

        if (res.ok && res.data) {
            setIssues(Array.isArray(res.data.issues) ? res.data.issues : []);
            setProjectIds(Array.isArray(res.data.project_ids) ? res.data.project_ids : []);
            setTotal(typeof res.data.total === 'number' ? res.data.total : 0);
            setJqlError(null);
        } else if (res.status === 422 && res.data?.jql_error) {
            setIssues([]);
            setProjectIds([]);
            setTotal(0);
            setJqlError(res.data.jql_error);
        } else {
            setIssues([]);
            setProjectIds([]);
            setTotal(0);
            setJqlError(res.message || t('docs.jqlMacro.loadError'));
        }
    }, [hasQuery, savedFilterId, jql, columnsCsv, limit, t]);

    useEffect(() => {
        void fetchIssues();
    }, [fetchIssues, revision]);

    useEffect(() => {
        if (!hasQuery || typeof window === 'undefined') return;
        const timer = window.setInterval(() => {
            if (!document.hidden) scheduleRefresh();
        }, 30_000);
        const onFocus = () => scheduleRefresh();
        window.addEventListener('focus', onFocus);
        return () => {
            window.clearInterval(timer);
            window.removeEventListener('focus', onFocus);
        };
    }, [hasQuery, scheduleRefresh]);

    const sortedIssues = useMemo(() => {
        if (!sortState) return issues;
        const copy = [...issues];
        copy.sort((a, b) => {
            const cmp = compareIssueRows(a, b, sortState.column);
            return sortState.direction === 'asc' ? cmp : -cmp;
        });
        return copy;
    }, [issues, sortState]);

    const toggleSort = (col: JqlIssueColumn) => {
        setSortState((prev) => {
            if (!prev || prev.column !== col) return { column: col, direction: 'asc' };
            if (prev.direction === 'asc') return { column: col, direction: 'desc' };
            return null;
        });
    };

    const echoReady = typeof window !== 'undefined' && echoIsConfigured();

    return (
        <div
            data-testid="doc-jql-issues-block"
            className="my-3 overflow-hidden rounded-lg border border-[var(--border-default)] bg-[var(--bg-surface)]"
        >
            {echoReady &&
                issues.map((issue) => (
                    <JqlIssueEchoSubscriber key={`iss-${issue.id}`} id={issue.id} onEvent={scheduleRefresh} />
                ))}
            {echoReady &&
                projectIds.map((pid) => (
                    <JqlBoardEchoSubscriber key={`proj-${pid}`} projectId={pid} onEvent={scheduleRefresh} />
                ))}

            <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-3 py-2">
                <div className="flex min-w-0 flex-wrap items-center gap-2 text-xs">
                    <ListFilter className="h-3.5 w-3.5 shrink-0 text-[var(--accent-fg)]" />
                    <span className="font-semibold text-[var(--text-primary)]">{t('docs.jqlMacro.title')}</span>
                    {savedFilterId && savedFilterName ? (
                        <Badge variant="primary" className="max-w-[14rem] truncate text-[10px]">
                            <Filter className="h-2.5 w-2.5" />
                            <span className="truncate">{savedFilterName}</span>
                        </Badge>
                    ) : jql.trim() ? (
                        <code className="max-w-[20rem] truncate rounded bg-[var(--bg-subtle)] px-1.5 py-0.5 font-mono text-[11px] text-[var(--text-secondary)]">
                            {jql.trim()}
                        </code>
                    ) : null}
                    {hasQuery && !jqlError && (
                        <Badge variant="outline" className="text-[10px]">
                            {t('docs.jqlMacro.issueCount', { count: total })}
                        </Badge>
                    )}
                </div>

                <div className="flex items-center gap-1">
                    <div
                        className="inline-flex items-center rounded-md border border-[var(--border-default)] bg-[var(--bg-canvas)] p-0.5"
                        role="group"
                        aria-label={t('docs.jqlMacro.viewModeLabel')}
                    >
                        <button
                            type="button"
                            onClick={() => handleViewModeSwitch('table')}
                            data-testid="jql-view-table"
                            className={`inline-flex cursor-pointer items-center gap-1 rounded px-2 py-0.5 text-[11px] font-medium transition-colors ${
                                activeViewMode === 'table'
                                    ? 'bg-[var(--bg-subtle)] text-[var(--text-primary)]'
                                    : 'text-[var(--text-muted)] hover:text-[var(--text-primary)]'
                            }`}
                        >
                            <Table2 className="h-3 w-3" />
                            <span className="hidden sm:inline">{t('docs.jqlMacro.viewTable')}</span>
                        </button>
                        <button
                            type="button"
                            onClick={() => handleViewModeSwitch('board')}
                            data-testid="jql-view-board"
                            className={`inline-flex cursor-pointer items-center gap-1 rounded px-2 py-0.5 text-[11px] font-medium transition-colors ${
                                activeViewMode === 'board'
                                    ? 'bg-[var(--bg-subtle)] text-[var(--text-primary)]'
                                    : 'text-[var(--text-muted)] hover:text-[var(--text-primary)]'
                            }`}
                        >
                            <KanbanSquare className="h-3 w-3" />
                            <span className="hidden sm:inline">{t('docs.jqlMacro.viewBoard')}</span>
                        </button>
                    </div>

                    <Button
                        type="button"
                        variant="ghost"
                        size="icon"
                        className="h-6 w-6 text-[var(--text-muted)]"
                        onClick={() => setRevision((r) => r + 1)}
                        aria-label={t('docs.jqlMacro.refresh')}
                        disabled={!hasQuery}
                    >
                        <RefreshCw className={`h-3 w-3 ${loading ? 'animate-spin' : ''}`} />
                    </Button>
                    {headerActions}
                </div>
            </div>

            {!hasQuery ? (
                <div className="px-3.5 py-4 text-xs text-[var(--text-muted)]" data-testid="jql-macro-empty-config">
                    {t('docs.jqlMacro.emptyConfig')}
                </div>
            ) : jqlError ? (
                <div
                    className="flex items-start gap-2 bg-[var(--danger-bg)]/40 px-3.5 py-3 text-xs text-[var(--danger-fg)]"
                    data-testid="jql-macro-error"
                >
                    <AlertTriangle className="mt-0.5 h-3.5 w-3.5 shrink-0" />
                    <span>{jqlError}</span>
                </div>
            ) : loading && issues.length === 0 ? (
                <div className="space-y-2 px-3.5 py-3" data-testid="jql-macro-loading">
                    <Skeleton className="h-6 w-full" />
                    <Skeleton className="h-6 w-full" />
                    <Skeleton className="h-6 w-3/4" />
                </div>
            ) : issues.length === 0 ? (
                <div className="px-3.5 py-4 text-xs text-[var(--text-muted)]" data-testid="jql-macro-no-results">
                    {t('docs.jqlMacro.noResults')}
                </div>
            ) : activeViewMode === 'board' ? (
                <div className="grid gap-2.5 p-3 md:grid-cols-3" data-testid="jql-macro-board">
                    {BOARD_CATEGORY_KEYS.map(({ category, labelKey }) => {
                        const laneIssues = issues.filter((i) => i.status.category === category);
                        return (
                            <div
                                key={category}
                                className="flex flex-col gap-2 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-subtle)]/45 p-2"
                                data-testid={`jql-board-lane-${category}`}
                            >
                                <div className="flex items-center justify-between px-1 py-0.5">
                                    <span className="text-[11px] font-semibold uppercase tracking-wide text-[var(--text-secondary)]">
                                        {t(labelKey)}
                                    </span>
                                    <Badge variant={statusBadgeVariant(category)} className="text-[10px]">
                                        {laneIssues.length}
                                    </Badge>
                                </div>
                                <div className="space-y-1.5">
                                    {laneIssues.map((issue) => (
                                        <div
                                            key={issue.id}
                                            className="rounded-md border border-[var(--border-default)] bg-[var(--bg-canvas)] p-2 text-xs shadow-xs transition-colors hover:border-[var(--border-strong)]"
                                        >
                                            <div className="flex items-center justify-between gap-1.5">
                                                <Link
                                                    href={issue.url}
                                                    className="inline-flex items-center gap-1.5 font-mono text-[11px] font-semibold text-[var(--accent-fg)] hover:underline"
                                                >
                                                    <IssueTypeIcon
                                                        slug={issue.issue_type.slug}
                                                        color={issue.issue_type.color}
                                                        size={13}
                                                    />
                                                    <span>{issue.key}</span>
                                                </Link>
                                                <PriorityIcon
                                                    slug={issue.priority.slug ?? issue.priority.icon}
                                                    color={issue.priority.color}
                                                    size={13}
                                                    title={issue.priority.name}
                                                />
                                            </div>
                                            <Link
                                                href={issue.url}
                                                className="mt-1 line-clamp-2 block text-xs font-medium text-[var(--text-primary)] hover:text-[var(--accent-fg)]"
                                            >
                                                {issue.summary}
                                            </Link>
                                            <div className="mt-2 flex items-center justify-between gap-1.5">
                                                <div className="flex items-center gap-1">
                                                    <Badge
                                                        variant={statusBadgeVariant(issue.status.category)}
                                                        className="px-1.5 py-0 text-[10px]"
                                                    >
                                                        {issue.status.name}
                                                    </Badge>
                                                    {issue.story_points !== null && (
                                                        <Badge variant="outline" className="px-1.5 py-0 text-[10px]">
                                                            {issue.story_points}
                                                        </Badge>
                                                    )}
                                                </div>
                                                {issue.assignee && (
                                                    <Avatar className="h-5 w-5" title={issue.assignee.name}>
                                                        {issue.assignee.avatar_url && (
                                                            <AvatarImage
                                                                src={issue.assignee.avatar_url}
                                                                alt={issue.assignee.name}
                                                            />
                                                        )}
                                                        <AvatarFallback className="text-[9px]">
                                                            {getInitials(issue.assignee.name)}
                                                        </AvatarFallback>
                                                    </Avatar>
                                                )}
                                            </div>
                                        </div>
                                    ))}
                                </div>
                            </div>
                        );
                    })}
                </div>
            ) : (
                <div className="overflow-x-auto" data-testid="jql-macro-table">
                    <table className="w-full border-collapse text-xs">
                        <thead>
                            <tr className="border-b border-[var(--border-subtle)] bg-[var(--bg-subtle)]/50 text-left text-[11px] font-semibold text-[var(--text-secondary)]">
                                {columns.map((col) => {
                                    const activeSort = sortState?.column === col ? sortState.direction : null;
                                    return (
                                        <th key={col} className="px-3 py-2 whitespace-nowrap">
                                            <button
                                                type="button"
                                                onClick={() => toggleSort(col)}
                                                className="inline-flex cursor-pointer items-center gap-1 hover:text-[var(--text-primary)]"
                                            >
                                                <span>{t(COLUMN_LABEL_KEYS[col])}</span>
                                                {activeSort === 'asc' ? (
                                                    <ArrowUp className="h-3 w-3" />
                                                ) : activeSort === 'desc' ? (
                                                    <ArrowDown className="h-3 w-3" />
                                                ) : (
                                                    <ArrowUpDown className="h-3 w-3 opacity-40" />
                                                )}
                                            </button>
                                        </th>
                                    );
                                })}
                            </tr>
                        </thead>
                        <tbody className="divide-y divide-[var(--border-subtle)]">
                            {sortedIssues.map((issue) => (
                                <tr key={issue.id} className="transition-colors hover:bg-[var(--bg-hover)]/45">
                                    {columns.map((col) => {
                                        switch (col) {
                                            case 'key':
                                                return (
                                                    <td key={col} className="px-3 py-2 whitespace-nowrap">
                                                        <Link
                                                            href={issue.url}
                                                            className="inline-flex items-center gap-1.5 font-mono font-semibold text-[var(--accent-fg)] hover:underline"
                                                        >
                                                            <IssueTypeIcon
                                                                slug={issue.issue_type.slug}
                                                                color={issue.issue_type.color}
                                                                size={14}
                                                            />
                                                            <span>{issue.key}</span>
                                                        </Link>
                                                    </td>
                                                );
                                            case 'summary':
                                                return (
                                                    <td
                                                        key={col}
                                                        className="max-w-[24rem] px-3 py-2 font-medium text-[var(--text-primary)]"
                                                    >
                                                        <Link
                                                            href={issue.url}
                                                            className="line-clamp-1 hover:text-[var(--accent-fg)] hover:underline"
                                                        >
                                                            {issue.summary}
                                                        </Link>
                                                    </td>
                                                );
                                            case 'status':
                                                return (
                                                    <td key={col} className="px-3 py-2 whitespace-nowrap">
                                                        <Badge
                                                            variant={statusBadgeVariant(issue.status.category)}
                                                            className="text-[11px]"
                                                        >
                                                            {issue.status.name}
                                                        </Badge>
                                                    </td>
                                                );
                                            case 'priority':
                                                return (
                                                    <td key={col} className="px-3 py-2 whitespace-nowrap">
                                                        <span className="inline-flex items-center gap-1.5 text-[var(--text-secondary)]">
                                                            <PriorityIcon
                                                                slug={issue.priority.slug ?? issue.priority.icon}
                                                                color={issue.priority.color}
                                                                size={14}
                                                            />
                                                            <span>{issue.priority.name}</span>
                                                        </span>
                                                    </td>
                                                );
                                            case 'assignee':
                                                return (
                                                    <td key={col} className="px-3 py-2 whitespace-nowrap">
                                                        {issue.assignee ? (
                                                            <span className="inline-flex items-center gap-1.5 text-[var(--text-secondary)]">
                                                                <Avatar className="h-5 w-5">
                                                                    {issue.assignee.avatar_url && (
                                                                        <AvatarImage
                                                                            src={issue.assignee.avatar_url}
                                                                            alt={issue.assignee.name}
                                                                        />
                                                                    )}
                                                                    <AvatarFallback className="text-[9px]">
                                                                        {getInitials(issue.assignee.name)}
                                                                    </AvatarFallback>
                                                                </Avatar>
                                                                <span className="max-w-[10rem] truncate">
                                                                    {issue.assignee.name}
                                                                </span>
                                                            </span>
                                                        ) : (
                                                            <span className="text-[var(--text-muted)]">—</span>
                                                        )}
                                                    </td>
                                                );
                                            case 'story_points':
                                                return (
                                                    <td key={col} className="px-3 py-2 whitespace-nowrap">
                                                        {issue.story_points !== null ? (
                                                            <Badge variant="outline" className="text-[11px]">
                                                                {issue.story_points}
                                                            </Badge>
                                                        ) : (
                                                            <span className="text-[var(--text-muted)]">—</span>
                                                        )}
                                                    </td>
                                                );
                                            case 'due_date':
                                                return (
                                                    <td
                                                        key={col}
                                                        className="px-3 py-2 whitespace-nowrap text-[var(--text-secondary)]"
                                                    >
                                                        {issue.due_date || '—'}
                                                    </td>
                                                );
                                        }
                                    })}
                                </tr>
                            ))}
                        </tbody>
                    </table>
                </div>
            )}
        </div>
    );
}

function JqlIssuesBlockView({ node, updateAttributes, editor, deleteNode }: NodeViewProps) {
    const { t } = useTranslation();
    const jql = String(node.attrs.jql ?? '').slice(0, MAX_JQL_LEN);
    const savedFilterId =
        typeof node.attrs.saved_filter_id === 'number' && node.attrs.saved_filter_id > 0
            ? node.attrs.saved_filter_id
            : null;
    const savedFilterName =
        typeof node.attrs.saved_filter_name === 'string'
            ? node.attrs.saved_filter_name.slice(0, MAX_SAVED_FILTER_NAME_LEN)
            : null;
    const viewMode = sanitizeJqlViewMode(node.attrs.view_mode);
    const columns = sanitizeJqlColumns(node.attrs.columns);
    const limit = sanitizeJqlLimit(node.attrs.limit);

    const [configOpen, setConfigOpen] = useState(false);
    const [sourceMode, setSourceMode] = useState<'jql' | 'filter'>(savedFilterId ? 'filter' : 'jql');
    const [jqlDraft, setJqlDraft] = useState(jql);
    const [savedFilters, setSavedFilters] = useState<JqlSavedFilterOption[]>([]);
    const [loadingFilters, setLoadingFilters] = useState(false);

    useEffect(() => {
        setJqlDraft(jql);
    }, [jql]);

    useEffect(() => {
        if (!configOpen || !editor.isEditable) return;
        let active = true;
        setLoadingFilters(true);
        void docsRequest<{ filters?: JqlSavedFilterOption[] }>('GET', '/docs/macros/saved-filters').then((res) => {
            if (!active) return;
            setLoadingFilters(false);
            if (res.ok && res.data && Array.isArray(res.data.filters)) {
                setSavedFilters(res.data.filters);
            }
        });
        return () => {
            active = false;
        };
    }, [configOpen, editor.isEditable]);

    const applyJqlDraft = () => {
        updateAttributes({
            jql: jqlDraft.trim().slice(0, MAX_JQL_LEN),
            saved_filter_id: null,
            saved_filter_name: null,
        });
    };

    const toggleColumn = (col: JqlIssueColumn) => {
        const exists = columns.includes(col);
        if (exists) {
            if (columns.length <= 1) return;
            updateAttributes({ columns: columns.filter((c) => c !== col) });
        } else {
            const next = ALLOWED_JQL_COLUMNS.filter((c) => c === col || columns.includes(c));
            updateAttributes({ columns: next });
        }
    };

    const actions = editor.isEditable ? (
        <div className="flex items-center gap-0.5">
            <Popover open={configOpen} onOpenChange={setConfigOpen}>
                <PopoverTrigger asChild>
                    <Button
                        type="button"
                        variant="ghost"
                        size="icon"
                        className="h-6 w-6 text-[var(--text-secondary)]"
                        aria-label={t('docs.jqlMacro.configure')}
                        data-testid="jql-issues-config"
                    >
                        <Settings2 className="h-3.5 w-3.5" />
                    </Button>
                </PopoverTrigger>
                <PopoverContent align="end" className="w-80 space-y-3 p-3.5">
                    <div className="text-xs font-semibold text-[var(--text-primary)]">
                        {t('docs.jqlMacro.configure')}
                    </div>

                    <div className="grid grid-cols-2 gap-1 rounded-md border border-[var(--border-default)] bg-[var(--bg-canvas)] p-0.5">
                        <button
                            type="button"
                            onClick={() => setSourceMode('jql')}
                            className={`cursor-pointer rounded px-2 py-1 text-xs font-medium transition-colors ${
                                sourceMode === 'jql'
                                    ? 'bg-[var(--bg-subtle)] text-[var(--text-primary)]'
                                    : 'text-[var(--text-muted)] hover:text-[var(--text-primary)]'
                            }`}
                        >
                            {t('docs.jqlMacro.sourceJql')}
                        </button>
                        <button
                            type="button"
                            onClick={() => setSourceMode('filter')}
                            className={`cursor-pointer rounded px-2 py-1 text-xs font-medium transition-colors ${
                                sourceMode === 'filter'
                                    ? 'bg-[var(--bg-subtle)] text-[var(--text-primary)]'
                                    : 'text-[var(--text-muted)] hover:text-[var(--text-primary)]'
                            }`}
                        >
                            {t('docs.jqlMacro.sourceSavedFilter')}
                        </button>
                    </div>

                    {sourceMode === 'jql' ? (
                        <div className="space-y-1.5">
                            <label className="text-[11px] font-semibold text-[var(--text-secondary)]">
                                {t('docs.jqlMacro.jqlLabel')}
                            </label>
                            <div className="flex items-center gap-1.5">
                                <Input
                                    value={jqlDraft}
                                    maxLength={MAX_JQL_LEN}
                                    placeholder={t('docs.jqlMacro.jqlPlaceholder')}
                                    onChange={(e) => setJqlDraft(e.target.value)}
                                    onKeyDown={(e) => {
                                        if (e.key === 'Enter') {
                                            e.preventDefault();
                                            applyJqlDraft();
                                        }
                                    }}
                                    className="h-8 font-mono text-xs"
                                    data-testid="jql-macro-input"
                                />
                                <Button
                                    type="button"
                                    size="sm"
                                    className="h-8 shrink-0 px-2.5 text-xs"
                                    onClick={applyJqlDraft}
                                    data-testid="jql-macro-apply"
                                >
                                    {t('docs.jqlMacro.apply')}
                                </Button>
                            </div>
                        </div>
                    ) : (
                        <div className="space-y-1.5">
                            <label className="text-[11px] font-semibold text-[var(--text-secondary)]">
                                {t('docs.jqlMacro.savedFilterLabel')}
                            </label>
                            <Select
                                value={savedFilterId ? String(savedFilterId) : ''}
                                onValueChange={(value) => {
                                    const picked = savedFilters.find((f) => String(f.id) === value);
                                    if (!picked) return;
                                    updateAttributes({
                                        saved_filter_id: picked.id,
                                        saved_filter_name: picked.name.slice(0, MAX_SAVED_FILTER_NAME_LEN),
                                        jql: picked.jql.slice(0, MAX_JQL_LEN),
                                        ...(Array.isArray(picked.columns) && picked.columns.length > 0
                                            ? { columns: sanitizeJqlColumns(picked.columns) }
                                            : {}),
                                    });
                                }}
                            >
                                <SelectTrigger className="h-8 text-xs" data-testid="jql-macro-filter-select">
                                    <SelectValue
                                        placeholder={
                                            loadingFilters
                                                ? t('common.loading')
                                                : t('docs.jqlMacro.savedFilterPlaceholder')
                                        }
                                    />
                                </SelectTrigger>
                                <SelectContent>
                                    {savedFilters.length === 0 ? (
                                        <div className="px-2.5 py-2 text-xs text-[var(--text-muted)]">
                                            {loadingFilters ? t('common.loading') : t('docs.jqlMacro.noSavedFilters')}
                                        </div>
                                    ) : (
                                        savedFilters.map((f) => (
                                            <SelectItem key={f.id} value={String(f.id)} className="text-xs">
                                                {f.name}
                                            </SelectItem>
                                        ))
                                    )}
                                </SelectContent>
                            </Select>
                        </div>
                    )}

                    <div className="space-y-1.5">
                        <div className="text-[11px] font-semibold text-[var(--text-secondary)]">
                            {t('docs.jqlMacro.columnsLabel')}
                        </div>
                        <div className="grid grid-cols-2 gap-1.5">
                            {ALLOWED_JQL_COLUMNS.map((col) => {
                                const checked = columns.includes(col);
                                return (
                                    <label
                                        key={col}
                                        className="flex cursor-pointer items-center gap-2 rounded px-1.5 py-1 text-xs text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]"
                                    >
                                        <Checkbox checked={checked} onCheckedChange={() => toggleColumn(col)} />
                                        <span>{t(COLUMN_LABEL_KEYS[col])}</span>
                                    </label>
                                );
                            })}
                        </div>
                    </div>

                    <div className="space-y-1">
                        <label className="text-[11px] font-semibold text-[var(--text-secondary)]">
                            {t('docs.editor.macroLimit')}
                        </label>
                        <Input
                            type="number"
                            min={1}
                            max={50}
                            value={limit}
                            onChange={(e) => updateAttributes({ limit: sanitizeJqlLimit(e.target.value) })}
                            className="h-7 text-xs"
                        />
                    </div>
                </PopoverContent>
            </Popover>

            <Button
                type="button"
                variant="ghost"
                size="icon"
                className="h-6 w-6 text-[var(--text-muted)] hover:text-[var(--danger-fg)]"
                onClick={deleteNode}
                aria-label={t('docs.editor.blockMenu.deleteBlock')}
            >
                <Trash2 className="h-3 w-3" />
            </Button>
        </div>
    ) : null;

    return (
        <NodeViewWrapper contentEditable={false}>
            <JqlIssuesBlockCard
                jql={jql}
                savedFilterId={savedFilterId}
                savedFilterName={savedFilterName}
                viewMode={viewMode}
                columns={columns}
                limit={limit}
                headerActions={actions}
                onViewModeChange={editor.isEditable ? (mode) => updateAttributes({ view_mode: mode }) : undefined}
            />
        </NodeViewWrapper>
    );
}

export const JqlIssuesBlockNode = Node.create({
    name: 'jqlIssuesBlock',
    group: 'block',
    atom: true,
    selectable: true,
    draggable: true,

    addAttributes() {
        return {
            jql: {
                default: '',
                parseHTML: (el) => (el.getAttribute('data-jql') ?? '').trim().slice(0, MAX_JQL_LEN),
                renderHTML: (attrs) => ({
                    'data-jql': String(attrs.jql ?? '')
                        .trim()
                        .slice(0, MAX_JQL_LEN),
                }),
            },
            saved_filter_id: {
                default: null,
                parseHTML: (el) => {
                    const n = Number(el.getAttribute('data-saved-filter-id'));
                    return Number.isInteger(n) && n > 0 ? n : null;
                },
                renderHTML: (attrs) =>
                    attrs.saved_filter_id ? { 'data-saved-filter-id': String(attrs.saved_filter_id) } : {},
            },
            saved_filter_name: {
                default: null,
                parseHTML: (el) => {
                    const name = el.getAttribute('data-saved-filter-name');
                    return name ? name.slice(0, MAX_SAVED_FILTER_NAME_LEN) : null;
                },
                renderHTML: (attrs) =>
                    attrs.saved_filter_name
                        ? {
                              'data-saved-filter-name': String(attrs.saved_filter_name).slice(
                                  0,
                                  MAX_SAVED_FILTER_NAME_LEN,
                              ),
                          }
                        : {},
            },
            view_mode: {
                default: 'table',
                parseHTML: (el) => sanitizeJqlViewMode(el.getAttribute('data-view-mode')),
                renderHTML: (attrs) => ({ 'data-view-mode': sanitizeJqlViewMode(attrs.view_mode) }),
            },
            columns: {
                default: [...DEFAULT_JQL_COLUMNS],
                parseHTML: (el) => parseColumnsAttr(el.getAttribute('data-columns')),
                renderHTML: (attrs) => ({
                    'data-columns': JSON.stringify(sanitizeJqlColumns(attrs.columns)),
                }),
            },
            limit: {
                default: 20,
                parseHTML: (el) => sanitizeJqlLimit(el.getAttribute('data-limit')),
                renderHTML: (attrs) => ({ 'data-limit': String(sanitizeJqlLimit(attrs.limit)) }),
            },
        };
    },

    parseHTML() {
        return [{ tag: 'div[data-jql-issues-block]' }];
    },

    renderHTML({ HTMLAttributes }) {
        return [
            'div',
            mergeAttributes({ 'data-jql-issues-block': 'true', class: 'macro-jql-issues-block' }, HTMLAttributes),
        ];
    },

    addNodeView() {
        return ReactNodeViewRenderer(JqlIssuesBlockView);
    },
});
