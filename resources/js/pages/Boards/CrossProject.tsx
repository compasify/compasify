import { Head, Link } from '@inertiajs/react';
import { Columns3 } from 'lucide-react';
import { Badge } from '@/components/ui/badge';
import { useTranslation } from '@/i18n';
import { AppShell } from '@/layouts/AppShell';
import type { BoardColumnDto, BoardDto } from '@/types/board';

interface CrossProjectIssue {
    id: number;
    key: string;
    summary: string;
    status_id: number;
    priority?: { name: string; color: string };
    assignee?: { id: number; name: string } | null;
}

interface Props {
    boardData: {
        board: BoardDto;
        columns: BoardColumnDto[];
        issues: CrossProjectIssue[];
        jql: string;
    };
}

export default function CrossProjectBoard({ boardData }: Props) {
    const { t } = useTranslation();
    const { board, columns, issues, jql } = boardData;

    return (
        <AppShell>
            <Head title={board.name} />
            <div className="space-y-4 p-4">
                <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border-default)] pb-3">
                    <div className="flex items-center gap-2">
                        <Columns3 className="h-5 w-5 text-[var(--accent-fg)]" />
                        <h1 className="text-lg font-semibold text-[var(--text-primary)]">{board.name}</h1>
                        <Badge variant="outline" className="text-xs">
                            {t('planning.crossProjectBoard')}
                        </Badge>
                    </div>
                    {jql && <code className="rounded bg-[var(--bg-surface)] px-2 py-1 text-xs">{jql}</code>}
                </div>

                <div className="grid gap-3 md:grid-cols-3 lg:grid-cols-4">
                    {columns.map((col) => {
                        const statusSet = new Set(col.status_ids);
                        const colIssues = issues.filter((i) => statusSet.has(i.status_id));
                        return (
                            <div
                                key={col.id}
                                className="flex flex-col gap-2 rounded-lg border border-[var(--border-default)] bg-[var(--bg-surface)] p-3"
                            >
                                <div className="flex items-center justify-between text-xs font-semibold uppercase tracking-wide text-[var(--text-muted)]">
                                    <span>{col.name}</span>
                                    <Badge variant="outline" className="text-[10px]">
                                        {colIssues.length}
                                    </Badge>
                                </div>
                                <div className="space-y-2">
                                    {colIssues.map((iss) => (
                                        <Link
                                            key={iss.id}
                                            href={`/browse/${iss.key}`}
                                            className="block rounded-md border border-[var(--border-subtle)] bg-[var(--bg-canvas)] p-2.5 text-xs transition hover:border-[var(--accent-primary)]"
                                        >
                                            <div className="flex items-center justify-between gap-2">
                                                <span className="font-mono font-semibold text-[var(--accent-fg)]">
                                                    {iss.key}
                                                </span>
                                                {iss.priority && (
                                                    <span className="text-[10px] text-[var(--text-muted)]">
                                                        {iss.priority.name}
                                                    </span>
                                                )}
                                            </div>
                                            <p className="mt-1 line-clamp-2 text-[var(--text-primary)]">
                                                {iss.summary}
                                            </p>
                                            {iss.assignee && (
                                                <p className="mt-1 text-[10px] text-[var(--text-muted)]">
                                                    {iss.assignee.name}
                                                </p>
                                            )}
                                        </Link>
                                    ))}
                                </div>
                            </div>
                        );
                    })}
                </div>
            </div>
        </AppShell>
    );
}
