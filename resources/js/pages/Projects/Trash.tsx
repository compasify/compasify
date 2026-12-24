import { Head, router } from '@inertiajs/react';
import { Layers, Paperclip, RotateCcw, Search, Trash2 } from 'lucide-react';
import { useEffect, useMemo, useState } from 'react';
import { toast } from 'sonner';
import { EmptyState } from '@/components/empty/EmptyState';
import { IssueTypeIcon, PriorityIcon, StatusBadge } from '@/components/icons/JiraIcons';
import {
    AlertDialog,
    AlertDialogAction,
    AlertDialogCancel,
    AlertDialogContent,
    AlertDialogDescription,
    AlertDialogFooter,
    AlertDialogHeader,
    AlertDialogTitle,
} from '@/components/ui/alert-dialog';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { useTranslation } from '@/i18n';
import { ProjectSearch, useProjectSearch } from '@/components/shell/ProjectSearch';
import { ProjectLayout } from '@/layouts/ProjectLayout';
import { buildJsonHeaders } from '@/lib/http';
import type { TrashAttachmentDto, TrashDocDto, TrashIssueDto } from '@/types/issue';
import type { Project } from '@/types/org';
import { DocPageIcon, DocsLineIcon } from '@/components/icons/DocsIcons';

type TrashTab = 'all' | 'issues' | 'docs' | 'attachments';
type TrashKind = 'issue' | 'doc' | 'attachment';

interface TrashCounts {
    all: number;
    issues: number;
    docs: number;
    attachments: number;
}

interface UnifiedTrashRow {
    key: string;
    kind: TrashKind;
    id: number;
    displayName: string;
    subtitle: string | null;
    deletedAt: string | null;
    deletedByName: string | null;
    canRestore: boolean;
    canPurge: boolean;
    issue?: TrashIssueDto;
    doc?: TrashDocDto;
    attachment?: TrashAttachmentDto;
}

function formatBytes(bytes: number): string {
    if (bytes < 1024) return `${bytes} B`;
    if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
    return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

function formatDeletedAt(iso: string | null): string {
    if (!iso) return '—';
    try {
        const d = new Date(iso);
        if (Number.isNaN(d.getTime())) return iso;
        return d.toLocaleString(undefined, {
            month: 'short',
            day: 'numeric',
            year: 'numeric',
            hour: '2-digit',
            minute: '2-digit',
        });
    } catch {
        return iso;
    }
}

export default function ProjectTrash({
    project,
    activeTab = 'all',
    searchQuery = '',
    canPurge = false,
    counts,
    issues = [],
    docs = [],
    attachments = [],
}: {
    project: Project;
    activeTab?: TrashTab;
    searchQuery?: string;
    canPurge?: boolean;
    counts?: TrashCounts;
    issues?: TrashIssueDto[];
    docs?: TrashDocDto[];
    attachments?: TrashAttachmentDto[];
}) {
    const { t } = useTranslation();
    const [q, setQ] = useState(searchQuery);
    const [issueRows, setIssueRows] = useState<TrashIssueDto[]>(issues);
    const [docRows, setDocRows] = useState<TrashDocDto[]>(docs);
    const [attachmentRows, setAttachmentRows] = useState<TrashAttachmentDto[]>(attachments);
    const [tabCounts, setTabCounts] = useState<TrashCounts>(
        counts ?? {
            all: issues.length + docs.length + attachments.length,
            issues: issues.length,
            docs: docs.length,
            attachments: attachments.length,
        },
    );
    const [busyKey, setBusyKey] = useState<string | null>(null);
    const [purgeTarget, setPurgeTarget] = useState<UnifiedTrashRow | null>(null);

    useEffect(() => {
        setQ(searchQuery);
    }, [searchQuery]);

    useEffect(() => {
        setIssueRows(issues);
        setDocRows(docs);
        setAttachmentRows(attachments);
        setTabCounts(
            counts ?? {
                all: issues.length + docs.length + attachments.length,
                issues: issues.length,
                docs: docs.length,
                attachments: attachments.length,
            },
        );
    }, [issues, docs, attachments, counts]);

    const navigateTrash = (nextTab: TrashTab, nextQ: string) => {
        const params: Record<string, string> = {};
        if (nextTab !== 'all') params.tab = nextTab;
        if (nextQ.trim()) params.q = nextQ.trim();
        router.get(`/projects/${project.id}/trash`, params, {
            preserveState: true,
            preserveScroll: true,
            replace: true,
        });
    };

    const submitSearch = (e: React.FormEvent) => {
        e.preventDefault();
        navigateTrash(activeTab, q);
    };

    const search = useProjectSearch();
    const unifiedRows = useMemo<UnifiedTrashRow[]>(() => {
        const rows: UnifiedTrashRow[] = [];
        if (activeTab === 'all' || activeTab === 'issues') {
            for (const item of issueRows) {
                rows.push({
                    key: `issue-${item.id}`,
                    kind: 'issue',
                    id: item.id,
                    displayName: `${item.key} — ${item.summary}`,
                    subtitle: item.issue_type.name,
                    deletedAt: item.deleted_at,
                    deletedByName: item.deleted_by_user?.name ?? null,
                    canRestore: item.can_restore,
                    canPurge: canPurge && item.can_purge,
                    issue: item,
                });
            }
        }
        if (activeTab === 'all' || activeTab === 'docs') {
            for (const doc of docRows) {
                rows.push({
                    key: `doc-${doc.id}`,
                    kind: 'doc',
                    id: doc.id,
                    displayName: doc.title,
                    subtitle: null,
                    deletedAt: doc.deleted_at,
                    deletedByName: doc.deleted_by_user?.name ?? null,
                    canRestore: doc.can_restore,
                    canPurge: canPurge && doc.can_purge,
                    doc,
                });
            }
        }
        if (activeTab === 'all' || activeTab === 'attachments') {
            for (const att of attachmentRows) {
                rows.push({
                    key: `attachment-${att.id}`,
                    kind: 'attachment',
                    id: att.id,
                    displayName: att.filename,
                    subtitle: `${t('trash.attachedTo', { key: att.issue_key })} · ${formatBytes(att.size_bytes)}`,
                    deletedAt: att.deleted_at,
                    deletedByName: att.deleted_by_user?.name ?? null,
                    canRestore: att.can_restore,
                    canPurge: canPurge && att.can_purge,
                    attachment: att,
                });
            }
        }
        return rows.sort((a, b) => (b.deletedAt ?? '').localeCompare(a.deletedAt ?? ''));
    }, [activeTab, issueRows, docRows, attachmentRows, canPurge, t]);
    const visibleRows = unifiedRows.filter((row) => search.matches(row.displayName, row.subtitle, row.deletedByName));

    const removeLocalRow = (kind: TrashKind, id: number) => {
        if (kind === 'issue') setIssueRows((prev) => prev.filter((r) => r.id !== id));
        if (kind === 'doc') setDocRows((prev) => prev.filter((r) => r.id !== id));
        if (kind === 'attachment') setAttachmentRows((prev) => prev.filter((r) => r.id !== id));
        setTabCounts((prev) => ({
            all: Math.max(0, prev.all - 1),
            issues: kind === 'issue' ? Math.max(0, prev.issues - 1) : prev.issues,
            docs: kind === 'doc' ? Math.max(0, prev.docs - 1) : prev.docs,
            attachments: kind === 'attachment' ? Math.max(0, prev.attachments - 1) : prev.attachments,
        }));
    };

    const handleRestore = async (row: UnifiedTrashRow) => {
        setBusyKey(row.key);
        try {
            const res = await fetch(`/projects/${project.id}/trash/restore`, {
                method: 'POST',
                headers: buildJsonHeaders(),
                body: JSON.stringify({ kind: row.kind, id: row.id }),
            });
            if (!res.ok) {
                const body = (await res.json().catch(() => ({}))) as { message?: string; error?: string };
                toast.error(body.message || body.error || t('trash.actionFailed'));
                return;
            }
            removeLocalRow(row.kind, row.id);
            toast.success(t('trash.restoreSuccess', { name: row.displayName }));
        } finally {
            setBusyKey(null);
        }
    };

    const confirmPurge = async () => {
        if (!purgeTarget) return;
        const target = purgeTarget;
        setBusyKey(target.key);
        try {
            const res = await fetch(
                `/projects/${project.id}/trash/purge?kind=${encodeURIComponent(target.kind)}&id=${target.id}`,
                {
                    method: 'DELETE',
                    headers: buildJsonHeaders(),
                    body: JSON.stringify({ kind: target.kind, id: target.id }),
                },
            );
            if (!res.ok) {
                const body = (await res.json().catch(() => ({}))) as { message?: string; error?: string };
                toast.error(body.message || body.error || t('trash.actionFailed'));
                return;
            }
            removeLocalRow(target.kind, target.id);
            toast.success(t('trash.purgeSuccess', { name: target.displayName }));
        } finally {
            setBusyKey(null);
            setPurgeTarget(null);
        }
    };

    const tabs: { key: TrashTab; label: string; count: number; icon: typeof Trash2 }[] = [
        { key: 'all', label: t('trash.tabs.all'), count: tabCounts.all, icon: Trash2 },
        { key: 'issues', label: t('trash.tabs.issues'), count: tabCounts.issues, icon: Layers },
        { key: 'docs', label: t('trash.tabs.docs'), count: tabCounts.docs, icon: DocsLineIcon },
        { key: 'attachments', label: t('trash.tabs.attachments'), count: tabCounts.attachments, icon: Paperclip },
    ];

    const kindLabel = (kind: TrashKind) => {
        if (kind === 'issue') return t('trash.kindIssue');
        if (kind === 'doc') return t('trash.kindDoc');
        return t('trash.kindAttachment');
    };

    return (
        <ProjectLayout project={project}>
            <Head title={`${project.key} · ${t('trash.title')}`} />
            <div className="space-y-5" data-testid="project-trash-page">
                <div className="flex flex-wrap items-start justify-between gap-3">
                    <div>
                        <h1
                            className="flex items-center gap-2 text-2xl font-bold tracking-tight"
                            data-testid="trash-title"
                        >
                            <Trash2 className="h-5 w-5 text-[var(--text-muted)]" />
                            <span>{t('trash.title')}</span>
                        </h1>
                        <p className="mt-0.5 text-sm text-[var(--text-muted)]">{t('trash.subtitle')}</p>
                    </div>

                    <form onSubmit={submitSearch} className="flex items-center gap-2">
                        <div className="relative">
                            <Search className="pointer-events-none absolute top-1/2 left-2.5 h-3.5 w-3.5 -translate-y-1/2 text-[var(--text-muted)]" />
                            <Input
                                value={q}
                                onChange={(e) => setQ(e.target.value)}
                                placeholder={t('trash.searchPlaceholder')}
                                className="h-8 w-64 pl-8 text-xs"
                                data-testid="trash-search-input"
                            />
                        </div>
                        <Button type="submit" size="sm" variant="outline" className="h-8 text-xs">
                            {t('common.search')}
                        </Button>
                    </form>
                </div>

                <div
                    role="tablist"
                    aria-label={t('trash.title')}
                    className="flex flex-wrap items-center gap-1.5 border-b border-[var(--border-default)] pb-2"
                >
                    {tabs.map((tab) => {
                        const Icon = tab.icon;
                        const active = activeTab === tab.key;
                        return (
                            <button
                                key={tab.key}
                                type="button"
                                role="tab"
                                aria-selected={active}
                                data-testid={`trash-tab-${tab.key}`}
                                onClick={() => navigateTrash(tab.key, q)}
                                className={`inline-flex items-center gap-1.5 rounded-md px-3 py-1.5 text-xs font-medium transition-colors cursor-pointer ${
                                    active
                                        ? 'bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                        : 'text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]'
                                }`}
                            >
                                <Icon className="h-3.5 w-3.5" />
                                <span>{tab.label}</span>
                                <span
                                    className={`rounded-full px-1.5 py-0.5 font-mono text-[10px] ${
                                        active
                                            ? 'bg-[var(--accent-primary)]/15 text-[var(--accent-fg)]'
                                            : 'bg-[var(--bg-surface)] text-[var(--text-muted)]'
                                    }`}
                                >
                                    {tab.count}
                                </span>
                            </button>
                        );
                    })}
                </div>

                {unifiedRows.length > 0 && <ProjectSearch {...search.controls} empty={!visibleRows.length} />}
                {!canPurge && unifiedRows.length > 0 && (
                    <p className="text-xs text-[var(--text-muted)]">{t('trash.adminOnlyPurgeHint')}</p>
                )}

                {unifiedRows.length === 0 ? (
                    <EmptyState variant="issues" title={t('trash.emptyTitle')} description={t('trash.emptyDesc')} />
                ) : (
                    <Card className="overflow-hidden">
                        <div className="overflow-x-auto">
                            <table className="w-full text-left text-sm">
                                <thead className="border-b border-[var(--border-default)] bg-[var(--bg-surface)] text-xs font-semibold uppercase text-[var(--text-muted)]">
                                    <tr>
                                        <th className="px-4 py-2.5">{t('trash.colItem')}</th>
                                        <th className="px-4 py-2.5">{t('trash.colType')}</th>
                                        <th className="px-4 py-2.5">{t('trash.colDeleted')}</th>
                                        <th className="px-4 py-2.5 text-right">{t('trash.colActions')}</th>
                                    </tr>
                                </thead>
                                <tbody className="divide-y divide-[var(--border-subtle)]">
                                    {visibleRows.map((row) => {
                                        const isBusy = busyKey === row.key;
                                        return (
                                            <tr
                                                key={row.key}
                                                data-testid={`trash-row-${row.key}`}
                                                className="hover:bg-[var(--bg-hover)]/50"
                                            >
                                                <td className="px-4 py-3">
                                                    {row.issue ? (
                                                        <div className="flex flex-wrap items-center gap-2">
                                                            <IssueTypeIcon
                                                                slug={row.issue.issue_type.slug}
                                                                icon={row.issue.issue_type.icon}
                                                                color={row.issue.issue_type.color}
                                                                size={15}
                                                                title={row.issue.issue_type.name}
                                                            />
                                                            <span className="font-mono text-xs font-semibold text-[var(--text-secondary)]">
                                                                {row.issue.key}
                                                            </span>
                                                            <span className="font-medium text-[var(--text-primary)]">
                                                                {row.issue.summary}
                                                            </span>
                                                            <StatusBadge
                                                                name={row.issue.status.name}
                                                                category={row.issue.status.category}
                                                            />
                                                            <PriorityIcon
                                                                slug={row.issue.priority.slug}
                                                                color={row.issue.priority.color}
                                                                title={row.issue.priority.name}
                                                            />
                                                        </div>
                                                    ) : row.doc ? (
                                                        <div className="flex items-center gap-2">
                                                            <span className="text-base leading-none">
                                                                {row.doc.icon_emoji || (
                                                                    <DocPageIcon className="size-4" />
                                                                )}
                                                            </span>
                                                            <span className="font-medium text-[var(--text-primary)]">
                                                                {row.doc.title}
                                                            </span>
                                                        </div>
                                                    ) : (
                                                        <div className="space-y-0.5">
                                                            <div className="flex items-center gap-1.5">
                                                                <Paperclip className="h-3.5 w-3.5 text-[var(--text-muted)]" />
                                                                <span className="font-medium text-[var(--text-primary)]">
                                                                    {row.displayName}
                                                                </span>
                                                            </div>
                                                            {row.subtitle && (
                                                                <p className="text-xs text-[var(--text-muted)]">
                                                                    {row.subtitle}
                                                                </p>
                                                            )}
                                                        </div>
                                                    )}
                                                </td>

                                                <td className="px-4 py-3">
                                                    <Badge variant="outline" className="text-[11px]">
                                                        {kindLabel(row.kind)}
                                                    </Badge>
                                                </td>

                                                <td className="px-4 py-3 text-xs text-[var(--text-secondary)]">
                                                    <div>{formatDeletedAt(row.deletedAt)}</div>
                                                    {row.deletedByName && (
                                                        <div className="text-[11px] text-[var(--text-muted)]">
                                                            {t('trash.deletedBy', { name: row.deletedByName })}
                                                        </div>
                                                    )}
                                                </td>

                                                <td className="px-4 py-3 text-right">
                                                    <div className="inline-flex items-center gap-1.5">
                                                        {row.canRestore && (
                                                            <Button
                                                                type="button"
                                                                variant="outline"
                                                                size="sm"
                                                                disabled={isBusy}
                                                                onClick={() => void handleRestore(row)}
                                                                data-testid={`trash-restore-${row.key}`}
                                                                className="h-7 gap-1 text-xs"
                                                            >
                                                                <RotateCcw className="h-3 w-3" />
                                                                <span>{t('trash.restore')}</span>
                                                            </Button>
                                                        )}
                                                        {row.canPurge && (
                                                            <Button
                                                                type="button"
                                                                variant="ghost"
                                                                size="sm"
                                                                disabled={isBusy}
                                                                onClick={() => setPurgeTarget(row)}
                                                                data-testid={`trash-purge-${row.key}`}
                                                                className="h-7 gap-1 text-xs text-[var(--danger-fg)] hover:bg-[var(--danger-bg)] hover:text-[var(--danger-fg)]"
                                                            >
                                                                <Trash2 className="h-3 w-3" />
                                                                <span>{t('trash.purge')}</span>
                                                            </Button>
                                                        )}
                                                    </div>
                                                </td>
                                            </tr>
                                        );
                                    })}
                                </tbody>
                            </table>
                        </div>
                    </Card>
                )}
            </div>

            <AlertDialog open={Boolean(purgeTarget)} onOpenChange={(open) => !open && setPurgeTarget(null)}>
                <AlertDialogContent data-testid="trash-purge-confirm-dialog">
                    <AlertDialogHeader>
                        <AlertDialogTitle>{t('trash.purgeConfirmTitle')}</AlertDialogTitle>
                        <AlertDialogDescription>
                            {t('trash.purgeConfirmDesc', { name: purgeTarget?.displayName ?? '' })}
                        </AlertDialogDescription>
                    </AlertDialogHeader>
                    <AlertDialogFooter>
                        <AlertDialogCancel>{t('common.cancel')}</AlertDialogCancel>
                        <AlertDialogAction
                            onClick={() => void confirmPurge()}
                            data-testid="trash-purge-confirm-btn"
                            className="bg-[var(--danger-fg)] text-white hover:bg-[var(--danger-fg)]/90"
                        >
                            {t('trash.purge')}
                        </AlertDialogAction>
                    </AlertDialogFooter>
                </AlertDialogContent>
            </AlertDialog>
        </ProjectLayout>
    );
}
