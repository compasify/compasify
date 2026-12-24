import { Head, Link, router } from '@inertiajs/react';
import { ArrowLeft, CornerDownRight, Lock, RotateCcw, Search, Trash2 } from 'lucide-react';
import { useEffect, useMemo, useState } from 'react';
import { toast } from 'sonner';
import { EmptyState } from '@/components/empty/EmptyState';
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
import { AppShell } from '@/layouts/AppShell';
import { docsRequest } from '@/lib/docsApi';
import type { WorkspaceTrashDocItem } from '@/types/docs';
import { DocPageIcon } from '@/components/icons/DocsIcons';

type WorkspaceTrashRow = WorkspaceTrashDocItem & {
    parent_title?: string | null;
};

function formatDeletedAt(iso: string | null, locale: string): string {
    if (!iso) return '—';
    try {
        const d = new Date(iso);
        if (Number.isNaN(d.getTime())) return iso;
        return d.toLocaleString(locale === 'vi' ? 'vi-VN' : 'en-US', {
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

export default function WorkspaceDocsTrash({
    docs = [],
    canPurge = false,
    searchQuery = '',
}: {
    docs?: WorkspaceTrashRow[];
    canPurge?: boolean;
    searchQuery?: string;
}) {
    const { t, locale } = useTranslation();
    const [q, setQ] = useState(searchQuery);
    const [rows, setRows] = useState<WorkspaceTrashRow[]>(docs);
    const [busyId, setBusyId] = useState<number | null>(null);
    const [purgeTarget, setPurgeTarget] = useState<WorkspaceTrashRow | null>(null);

    useEffect(() => {
        setQ(searchQuery);
    }, [searchQuery]);

    useEffect(() => {
        setRows(docs);
    }, [docs]);

    const visibleRows = useMemo(() => {
        const needle = q.trim().toLowerCase();
        if (!needle) return rows;
        return rows.filter(
            (r) =>
                r.title.toLowerCase().includes(needle) ||
                (r.parent_title && r.parent_title.toLowerCase().includes(needle)) ||
                (r.deleted_by_user?.name && r.deleted_by_user.name.toLowerCase().includes(needle)),
        );
    }, [rows, q]);

    const submitSearch = (e: React.FormEvent) => {
        e.preventDefault();
        const params: Record<string, string> = {};
        if (q.trim()) params.q = q.trim();
        router.get('/docs/trash', params, {
            preserveState: true,
            preserveScroll: true,
            replace: true,
        });
    };

    const handleRestore = async (doc: WorkspaceTrashRow) => {
        setBusyId(doc.id);
        try {
            const res = await docsRequest<{ restored: boolean; id: number }>('POST', '/docs/trash/restore', {
                id: doc.id,
            });
            if (!res.ok) {
                toast.error(res.message ?? t('trash.actionFailed'));
                return;
            }
            setRows((prev) => prev.filter((item) => item.id !== doc.id));
            toast.success(t('docs.trash.restoreSuccess', { name: doc.title || t('docs.untitled') }));
        } finally {
            setBusyId(null);
        }
    };

    const confirmPurge = async () => {
        if (!purgeTarget) return;
        const target = purgeTarget;
        setBusyId(target.id);
        try {
            const res = await docsRequest<{ purged: boolean; id: number }>(
                'DELETE',
                `/docs/trash/purge?id=${target.id}`,
                { id: target.id },
            );
            if (!res.ok) {
                toast.error(res.message ?? t('trash.actionFailed'));
                return;
            }
            setRows((prev) => prev.filter((item) => item.id !== target.id));
            toast.success(t('docs.trash.purgeSuccess', { name: target.title || t('docs.untitled') }));
        } finally {
            setBusyId(null);
            setPurgeTarget(null);
        }
    };

    return (
        <AppShell>
            <Head title={t('docs.trash.title')} />
            <div
                className="mx-auto w-full max-w-5xl space-y-5 px-4 py-6 sm:px-6"
                data-testid="workspace-docs-trash-page"
            >
                <div className="flex flex-wrap items-start justify-between gap-3">
                    <div className="space-y-1">
                        <Link
                            href="/docs"
                            className="inline-flex items-center gap-1.5 text-xs font-medium text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                            data-testid="workspace-trash-back-link"
                        >
                            <ArrowLeft className="h-3.5 w-3.5" />
                            <span>{t('docs.trash.backToDocs')}</span>
                        </Link>
                        <h1
                            className="flex items-center gap-2 text-2xl font-bold tracking-tight text-[var(--text-primary)]"
                            data-testid="workspace-trash-title"
                        >
                            <Trash2 className="h-5 w-5 text-[var(--text-muted)]" />
                            <span>{t('docs.trash.title')}</span>
                        </h1>
                        <p className="text-sm text-[var(--text-secondary)]">{t('docs.trash.subtitle')}</p>
                    </div>

                    <form onSubmit={submitSearch} className="flex items-center gap-2">
                        <div className="relative">
                            <Search className="pointer-events-none absolute top-1/2 left-2.5 h-3.5 w-3.5 -translate-y-1/2 text-[var(--text-muted)]" />
                            <Input
                                value={q}
                                onChange={(e) => setQ(e.target.value)}
                                placeholder={t('docs.trash.searchPlaceholder')}
                                className="h-8 w-64 pl-8 text-xs"
                                data-testid="workspace-trash-search-input"
                            />
                        </div>
                        <Button type="submit" size="sm" variant="outline" className="h-8 text-xs">
                            {t('common.search')}
                        </Button>
                    </form>
                </div>

                {!canPurge && rows.length > 0 && (
                    <p className="text-xs text-[var(--text-muted)]">{t('docs.trash.adminOnlyPurgeHint')}</p>
                )}

                {visibleRows.length === 0 ? (
                    <EmptyState
                        variant="issues"
                        title={t('docs.trash.emptyTitle')}
                        description={t('docs.trash.emptyDesc')}
                    />
                ) : (
                    <Card className="overflow-hidden">
                        <div className="overflow-x-auto">
                            <table className="w-full text-left text-sm">
                                <thead className="border-b border-[var(--border-default)] bg-[var(--bg-surface)] text-xs font-semibold uppercase text-[var(--text-muted)]">
                                    <tr>
                                        <th className="px-4 py-2.5">{t('trash.colItem')}</th>
                                        <th className="px-4 py-2.5">{t('trash.colDeleted')}</th>
                                        <th className="px-4 py-2.5 text-right">{t('trash.colActions')}</th>
                                    </tr>
                                </thead>
                                <tbody className="divide-y divide-[var(--border-subtle)]">
                                    {visibleRows.map((doc) => {
                                        const isBusy = busyId === doc.id;
                                        const displayTitle = doc.title || t('docs.untitled');
                                        return (
                                            <tr
                                                key={doc.id}
                                                data-testid={`workspace-trash-row-${doc.id}`}
                                                className="hover:bg-[var(--bg-hover)]/50"
                                            >
                                                <td className="px-4 py-3">
                                                    <div className="flex flex-wrap items-center gap-2">
                                                        <span className="text-base leading-none">
                                                            {doc.icon_emoji || <DocPageIcon className="size-4" />}
                                                        </span>
                                                        <span className="font-medium text-[var(--text-primary)]">
                                                            {displayTitle}
                                                        </span>
                                                        {doc.access === 'private' && (
                                                            <Badge variant="outline" className="gap-1 text-[10px]">
                                                                <Lock className="h-2.5 w-2.5" />
                                                                {t('docs.trash.privateBadge')}
                                                            </Badge>
                                                        )}
                                                    </div>
                                                    {doc.parent_title && (
                                                        <div className="mt-0.5 flex items-center gap-1 text-xs text-[var(--text-muted)]">
                                                            <CornerDownRight className="h-3 w-3" />
                                                            <span>{doc.parent_title}</span>
                                                        </div>
                                                    )}
                                                </td>

                                                <td className="px-4 py-3 text-xs text-[var(--text-secondary)]">
                                                    <div>{formatDeletedAt(doc.deleted_at, locale)}</div>
                                                    {doc.deleted_by_user?.name && (
                                                        <div className="text-[11px] text-[var(--text-muted)]">
                                                            {t('docs.trash.deletedBy', {
                                                                name: doc.deleted_by_user.name,
                                                            })}
                                                        </div>
                                                    )}
                                                </td>

                                                <td className="px-4 py-3 text-right">
                                                    <div className="inline-flex items-center gap-1.5">
                                                        {doc.can_restore && (
                                                            <Button
                                                                type="button"
                                                                variant="outline"
                                                                size="sm"
                                                                disabled={isBusy}
                                                                onClick={() => void handleRestore(doc)}
                                                                data-testid={`workspace-trash-restore-${doc.id}`}
                                                                className="h-7 gap-1 text-xs"
                                                            >
                                                                <RotateCcw className="h-3 w-3" />
                                                                <span>{t('docs.trash.restore')}</span>
                                                            </Button>
                                                        )}
                                                        {doc.can_purge && (
                                                            <Button
                                                                type="button"
                                                                variant="ghost"
                                                                size="sm"
                                                                disabled={isBusy}
                                                                onClick={() => setPurgeTarget(doc)}
                                                                data-testid={`workspace-trash-purge-${doc.id}`}
                                                                className="h-7 gap-1 text-xs text-[var(--danger-fg)] hover:bg-[var(--danger-bg)] hover:text-[var(--danger-fg)]"
                                                            >
                                                                <Trash2 className="h-3 w-3" />
                                                                <span>{t('docs.trash.purge')}</span>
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
                <AlertDialogContent data-testid="workspace-trash-purge-confirm-dialog">
                    <AlertDialogHeader>
                        <AlertDialogTitle>{t('docs.trash.purgeConfirmTitle')}</AlertDialogTitle>
                        <AlertDialogDescription>
                            {t('docs.trash.purgeConfirmDesc', {
                                name: purgeTarget?.title || t('docs.untitled'),
                            })}
                        </AlertDialogDescription>
                    </AlertDialogHeader>
                    <AlertDialogFooter>
                        <AlertDialogCancel>{t('common.cancel')}</AlertDialogCancel>
                        <AlertDialogAction
                            onClick={() => void confirmPurge()}
                            data-testid="workspace-trash-purge-confirm-btn"
                            className="bg-[var(--danger-fg)] text-white hover:bg-[var(--danger-fg)]/90"
                        >
                            {t('docs.trash.purge')}
                        </AlertDialogAction>
                    </AlertDialogFooter>
                </AlertDialogContent>
            </AlertDialog>
        </AppShell>
    );
}
