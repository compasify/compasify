import { Link } from '@inertiajs/react';
import { RefreshCw } from 'lucide-react';
import { useCallback, useEffect, useState } from 'react';
import { Badge } from '@/components/ui/badge';

interface EmbeddedJqlIssue {
    id: number;
    key: string;
    summary: string;
    url: string;
    status: { name: string; color: string };
    priority: { name: string; color: string };
    assignee: { name: string } | null;
    story_points: number | null;
    due_date: string | null;
    sprint?: { name: string } | null;
    labels?: { id: number; name: string }[];
    custom_fields?: Record<string, unknown>;
}

export function EmbeddedJqlTable({
    jql,
    savedFilterId,
    savedFilterName,
    columns,
    limit = 25,
}: {
    jql?: string;
    savedFilterId?: number | null;
    savedFilterName?: string;
    columns?: string[];
    limit?: number;
}) {
    const [issues, setIssues] = useState<EmbeddedJqlIssue[]>([]);
    const [total, setTotal] = useState(0);
    const [activeCols, setActiveCols] = useState<string[]>(
        columns && columns.length > 0 ? columns : ['key', 'summary', 'status', 'priority', 'assignee'],
    );
    const [loading, setLoading] = useState(false);
    const [error, setError] = useState<string | null>(null);

    const load = useCallback(async () => {
        if (!jql && !savedFilterId) return;
        setLoading(true);
        setError(null);
        try {
            const params = new URLSearchParams();
            if (jql) params.set('jql', jql);
            if (savedFilterId) params.set('saved_filter_id', String(savedFilterId));
            if (columns && columns.length > 0) params.set('columns', columns.join(','));
            params.set('limit', String(limit));
            const res = await fetch(`/docs/macros/jql?${params.toString()}`, {
                headers: { Accept: 'application/json' },
            });
            if (!res.ok) {
                setError('Could not evaluate embedded JQL query.');
                return;
            }
            const data = (await res.json()) as {
                issues?: EmbeddedJqlIssue[];
                total?: number;
                columns?: string[];
            };
            setIssues(data.issues ?? []);
            setTotal(data.total ?? 0);
            if (data.columns && data.columns.length > 0) setActiveCols(data.columns);
        } catch {
            setError('Could not load embedded JQL results.');
        } finally {
            setLoading(false);
        }
    }, [jql, savedFilterId, columns, limit]);

    useEffect(() => {
        void load();
    }, [load]);

    const title = savedFilterName || jql || 'JQL Issues';

    return (
        <div
            data-testid="doc-jql-issues-block"
            className="macro-jql-issues-block my-3 rounded-lg border border-[var(--border-default)] bg-[var(--bg-surface)] overflow-hidden"
        >
            <div className="flex items-center justify-between border-b border-[var(--border-subtle)] px-3 py-2 text-xs">
                <div className="flex items-center gap-2 min-w-0">
                    <span className="font-mono text-[11px] font-medium truncate text-[var(--text-primary)]">
                        {title}
                    </span>
                    <Badge variant="outline" className="text-[10px]">
                        {total}
                    </Badge>
                </div>
                <button
                    type="button"
                    onClick={() => void load()}
                    className="rounded p-1 text-[var(--text-muted)] hover:bg-[var(--bg-hover)] cursor-pointer"
                    aria-label="Refresh JQL block"
                >
                    <RefreshCw className={`h-3 w-3 ${loading ? 'animate-spin' : ''}`} />
                </button>
            </div>

            {error ? (
                <p className="px-3 py-2 text-xs text-[var(--danger-fg)]">{error}</p>
            ) : issues.length === 0 ? (
                <p className="px-3 py-3 text-xs text-[var(--text-muted)]">
                    {loading ? 'Loading issues…' : 'No matching issues.'}
                </p>
            ) : (
                <div className="overflow-x-auto">
                    <table className="w-full text-left text-xs">
                        <thead>
                            <tr className="border-b border-[var(--border-subtle)] bg-[var(--bg-subtle)] text-[10px] uppercase tracking-wider text-[var(--text-muted)]">
                                {activeCols.map((col) => (
                                    <th key={col} className="px-3 py-1.5 font-semibold">
                                        {col.replace(/_/g, ' ')}
                                    </th>
                                ))}
                            </tr>
                        </thead>
                        <tbody>
                            {issues.map((issue) => (
                                <tr
                                    key={issue.id}
                                    className="border-b border-[var(--border-subtle)] last:border-0 hover:bg-[var(--bg-hover)]"
                                >
                                    {activeCols.map((col) => (
                                        <td key={col} className="px-3 py-1.5">
                                            {col === 'key' ? (
                                                <Link
                                                    href={issue.url}
                                                    className="font-mono font-semibold text-[var(--accent-primary)] hover:underline"
                                                >
                                                    {issue.key}
                                                </Link>
                                            ) : col === 'summary' ? (
                                                <Link href={issue.url} className="hover:underline">
                                                    {issue.summary}
                                                </Link>
                                            ) : col === 'status' ? (
                                                <span
                                                    className="inline-flex rounded px-1.5 py-0.5 text-[10px] font-medium text-white"
                                                    style={{ backgroundColor: issue.status.color }}
                                                >
                                                    {issue.status.name}
                                                </span>
                                            ) : col === 'priority' ? (
                                                <span style={{ color: issue.priority.color }}>
                                                    {issue.priority.name}
                                                </span>
                                            ) : col === 'assignee' ? (
                                                <span>{issue.assignee?.name ?? '—'}</span>
                                            ) : col === 'story_points' ? (
                                                <span>{issue.story_points ?? '—'}</span>
                                            ) : col === 'due_date' ? (
                                                <span className="font-mono">{issue.due_date ?? '—'}</span>
                                            ) : col === 'sprint' ? (
                                                <span>{issue.sprint?.name ?? '—'}</span>
                                            ) : col === 'labels' ? (
                                                <span>{(issue.labels ?? []).map((l) => l.name).join(', ') || '—'}</span>
                                            ) : col.startsWith('cf_') ? (
                                                <span>
                                                    {(() => {
                                                        const v = issue.custom_fields?.[col];
                                                        if (v === undefined || v === null) return '—';
                                                        return typeof v === 'object'
                                                            ? JSON.stringify(v)
                                                            : String(v as string | number | boolean);
                                                    })()}
                                                </span>
                                            ) : (
                                                <span>—</span>
                                            )}
                                        </td>
                                    ))}
                                </tr>
                            ))}
                        </tbody>
                    </table>
                </div>
            )}
        </div>
    );
}
