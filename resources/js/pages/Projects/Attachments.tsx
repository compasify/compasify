import { Head, Link, router } from '@inertiajs/react';
import { Download, Eye, FileText, Image as ImageIcon, Paperclip, Search, Trash2, X } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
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
import { Dialog, DialogContent, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { useTranslation } from '@/i18n';
import { ProjectLayout } from '@/layouts/ProjectLayout';
import type { UserSummary } from '@/types/auth';
import type { Project } from '@/types/org';

type FileTypeFilter = 'all' | 'image' | 'document' | 'other';

interface ProjectAttachmentItem {
    id: number;
    issue_id: number;
    issue_key: string;
    issue_summary: string;
    filename: string;
    mime_type: string;
    category: 'image' | 'document' | 'other';
    size_bytes: number;
    uploader: UserSummary;
    url: string;
    download_url: string;
    can_delete: boolean;
    created_at: string;
}

function formatBytes(bytes: number): string {
    if (bytes < 1024) return `${bytes} B`;
    if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
    return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

export default function ProjectAttachments({
    project,
    attachments = [],
    searchQuery = '',
    fileType = 'all',
}: {
    project: Project;
    attachments?: ProjectAttachmentItem[];
    searchQuery?: string;
    fileType?: FileTypeFilter;
}) {
    const { t, locale } = useTranslation();
    const [q, setQ] = useState(searchQuery);
    const debounceRef = useRef<ReturnType<typeof setTimeout> | null>(null);
    const [preview, setPreview] = useState<ProjectAttachmentItem | null>(null);
    const [deleteTarget, setDeleteTarget] = useState<ProjectAttachmentItem | null>(null);

    useEffect(() => {
        setQ(searchQuery);
    }, [searchQuery]);

    useEffect(() => {
        return () => {
            if (debounceRef.current) clearTimeout(debounceRef.current);
        };
    }, []);

    const navigateFilter = (nextType: FileTypeFilter, nextQuery: string) => {
        if (debounceRef.current) {
            clearTimeout(debounceRef.current);
            debounceRef.current = null;
        }
        const params: Record<string, string> = {};
        if (nextType !== 'all') params.type = nextType;
        if (nextQuery.trim()) params.q = nextQuery.trim();
        router.get(`/projects/${project.id}/attachments`, params, { preserveState: true, replace: true });
    };

    const handleSearchChange = (value: string) => {
        setQ(value);
        if (debounceRef.current) clearTimeout(debounceRef.current);
        debounceRef.current = setTimeout(() => {
            navigateFilter(fileType, value);
        }, 300);
    };

    const submitSearch = (e: React.FormEvent) => {
        e.preventDefault();
        navigateFilter(fileType, q);
    };

    const clearFilters = () => {
        setQ('');
        navigateFilter('all', '');
    };

    const confirmDelete = () => {
        if (!deleteTarget) return;
        router.delete(`/attachments/${deleteTarget.id}`, {
            preserveScroll: true,
            onSuccess: () => toast.success(t('projects.attachmentsPage.deleted')),
            onFinish: () => setDeleteTarget(null),
        });
    };

    const filters: Array<{ key: FileTypeFilter; label: string }> = [
        { key: 'all', label: t('projects.attachmentsPage.filterAll') },
        { key: 'image', label: t('projects.attachmentsPage.filterImages') },
        { key: 'document', label: t('projects.attachmentsPage.filterDocuments') },
        { key: 'other', label: t('projects.attachmentsPage.filterOther') },
    ];

    const hasActiveFilter = Boolean(searchQuery.trim() || fileType !== 'all');
    const showToolbar = attachments.length > 0 || hasActiveFilter;

    return (
        <ProjectLayout project={project} activeTab="attachments" tabs>
            <Head title={`${project.key} · ${t('projects.attachmentsPage.title')}`} />
            <div className="mx-auto max-w-6xl space-y-4" data-testid="project-attachments-page">
                {showToolbar && (
                    <div className="flex flex-wrap items-center gap-2" data-testid="attachments-toolbar">
                        <form onSubmit={submitSearch} className="relative w-60 max-w-full">
                            <Search className="pointer-events-none absolute top-1/2 left-2.5 h-3.5 w-3.5 -translate-y-1/2 text-[var(--text-muted)]" />
                            <input
                                value={q}
                                onChange={(e) => handleSearchChange(e.target.value)}
                                placeholder={t('projects.attachmentsPage.searchPlaceholder')}
                                aria-label={t('projects.attachmentsPage.searchPlaceholder')}
                                data-testid="attachments-search-input"
                                className="h-8 w-full rounded-md border border-[var(--border-default)] bg-[var(--bg-canvas)] pr-7 pl-7 text-[13px] text-[var(--text-primary)] placeholder:text-[var(--text-muted)] hover:border-[var(--border-strong)] focus:border-[var(--focus-ring)] focus:outline-none focus:ring-1 focus:ring-[var(--focus-ring)]"
                            />
                            {q && (
                                <button
                                    type="button"
                                    aria-label={t('common.close')}
                                    onClick={() => {
                                        setQ('');
                                        navigateFilter(fileType, '');
                                    }}
                                    className="absolute top-1/2 right-1.5 flex h-5 w-5 -translate-y-1/2 cursor-pointer items-center justify-center rounded text-[var(--text-muted)] hover:bg-[var(--bg-hover)]"
                                >
                                    <X className="h-3 w-3" />
                                </button>
                            )}
                        </form>
                        <div
                            role="tablist"
                            aria-label={t('projects.attachmentsPage.title')}
                            className="inline-flex max-w-full flex-wrap items-center gap-0.5 rounded-md border border-[var(--border-default)] bg-[var(--bg-subtle)] p-0.5"
                        >
                            {filters.map((f) => {
                                const active = fileType === f.key;
                                return (
                                    <button
                                        key={f.key}
                                        type="button"
                                        role="tab"
                                        aria-selected={active}
                                        onClick={() => navigateFilter(f.key, q)}
                                        data-testid={`attachments-filter-${f.key}`}
                                        className={`inline-flex h-7 cursor-pointer items-center rounded-[5px] px-2.5 text-xs font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)] ${
                                            active
                                                ? 'bg-[var(--bg-elevated)] text-[var(--text-primary)] shadow-2xs'
                                                : 'text-[var(--text-secondary)] hover:text-[var(--text-primary)]'
                                        }`}
                                    >
                                        {f.label}
                                    </button>
                                );
                            })}
                        </div>
                        {(hasActiveFilter || q.trim()) && (
                            <Button
                                type="button"
                                variant="ghost"
                                size="sm"
                                onClick={clearFilters}
                                data-testid="attachments-clear-filters"
                                className="h-8 text-xs"
                            >
                                {t('agile.board.clearFilters')}
                            </Button>
                        )}
                    </div>
                )}

                {attachments.length === 0 && hasActiveFilter ? (
                    <EmptyState
                        variant="filters"
                        title={t('common.noResults')}
                        description={t('projects.attachmentsPage.noMatchesDesc')}
                        actionLabel={t('agile.board.clearFilters')}
                        onAction={clearFilters}
                    />
                ) : attachments.length === 0 ? (
                    <EmptyState
                        variant="generic"
                        title={t('projects.attachmentsPage.emptyTitle')}
                        description={t('projects.attachmentsPage.emptyDesc')}
                    />
                ) : (
                    <Card className="overflow-hidden">
                        <div className="overflow-x-auto">
                            <table className="w-full text-left text-sm">
                                <thead className="border-b border-[var(--border-default)] bg-[var(--bg-surface)] text-xs font-semibold uppercase text-[var(--text-muted)]">
                                    <tr>
                                        <th className="px-4 py-2.5">{t('common.name')}</th>
                                        <th className="px-4 py-2.5">{t('projects.attachmentsPage.issueKey')}</th>
                                        <th className="px-4 py-2.5">{t('projects.attachmentsPage.uploader')}</th>
                                        <th className="px-4 py-2.5">{t('projects.attachmentsPage.fileSize')}</th>
                                        <th className="px-4 py-2.5">{t('projects.attachmentsPage.uploadedAt')}</th>
                                        <th className="px-4 py-2.5 text-right">{t('common.actions')}</th>
                                    </tr>
                                </thead>
                                <tbody className="divide-y divide-[var(--border-subtle)]">
                                    {attachments.map((att) => (
                                        <tr
                                            key={att.id}
                                            data-testid={`project-attachment-row-${att.id}`}
                                            className="hover:bg-[var(--bg-surface)]"
                                        >
                                            <td className="px-4 py-2.5">
                                                <button
                                                    type="button"
                                                    onClick={() => setPreview(att)}
                                                    className="inline-flex items-center gap-2 text-left font-medium text-[var(--text-primary)] hover:text-[var(--accent-fg)] hover:underline cursor-pointer"
                                                >
                                                    {att.mime_type.startsWith('image/') ? (
                                                        <ImageIcon className="h-4 w-4 shrink-0 text-[var(--accent-fg)]" />
                                                    ) : (
                                                        <Paperclip className="h-4 w-4 shrink-0 text-[var(--text-muted)]" />
                                                    )}
                                                    <span className="truncate max-w-xs">{att.filename}</span>
                                                </button>
                                            </td>
                                            <td className="px-4 py-2.5 text-xs">
                                                <Link
                                                    href={`/browse/${att.issue_key}`}
                                                    className="inline-flex items-center gap-1.5 hover:underline"
                                                >
                                                    <Badge variant="outline" className="font-mono text-[10px]">
                                                        {att.issue_key}
                                                    </Badge>
                                                    <span className="truncate max-w-[200px] text-[var(--text-secondary)]">
                                                        {att.issue_summary}
                                                    </span>
                                                </Link>
                                            </td>
                                            <td className="px-4 py-2.5 text-xs text-[var(--text-secondary)]">
                                                {att.uploader.name}
                                            </td>
                                            <td className="px-4 py-2.5 font-mono text-xs text-[var(--text-muted)]">
                                                {formatBytes(att.size_bytes)}
                                            </td>
                                            <td className="px-4 py-2.5 text-xs text-[var(--text-muted)]">
                                                {new Date(att.created_at).toLocaleString(locale)}
                                            </td>
                                            <td className="px-4 py-2.5 text-right">
                                                <div className="inline-flex items-center gap-1">
                                                    <Button
                                                        type="button"
                                                        size="icon"
                                                        variant="ghost"
                                                        onClick={() => setPreview(att)}
                                                        aria-label={t('projects.attachmentsPage.preview')}
                                                        className="h-7 w-7"
                                                    >
                                                        <Eye className="h-3.5 w-3.5" />
                                                    </Button>
                                                    <Button
                                                        asChild
                                                        size="icon"
                                                        variant="ghost"
                                                        aria-label={t('common.download')}
                                                        className="h-7 w-7"
                                                    >
                                                        <a href={att.download_url}>
                                                            <Download className="h-3.5 w-3.5" />
                                                        </a>
                                                    </Button>
                                                    {att.can_delete && (
                                                        <Button
                                                            type="button"
                                                            size="icon"
                                                            variant="ghost"
                                                            onClick={() => setDeleteTarget(att)}
                                                            data-testid={`delete-attachment-${att.id}`}
                                                            aria-label={t('common.delete')}
                                                            className="h-7 w-7 text-[var(--danger-fg)]"
                                                        >
                                                            <Trash2 className="h-3.5 w-3.5" />
                                                        </Button>
                                                    )}
                                                </div>
                                            </td>
                                        </tr>
                                    ))}
                                </tbody>
                            </table>
                        </div>
                    </Card>
                )}
            </div>

            <Dialog open={Boolean(preview)} onOpenChange={(o) => !o && setPreview(null)}>
                <DialogContent className="max-w-3xl" data-testid="project-attachment-lightbox">
                    {preview && (
                        <>
                            <DialogHeader>
                                <DialogTitle className="flex items-center justify-between gap-3 pr-6">
                                    <span className="truncate text-sm">{preview.filename}</span>
                                    <Button asChild size="sm" variant="outline" className="h-7 gap-1 text-xs shrink-0">
                                        <a href={preview.download_url}>
                                            <Download className="h-3.5 w-3.5" />
                                            <span>{t('common.download')}</span>
                                        </a>
                                    </Button>
                                </DialogTitle>
                            </DialogHeader>
                            <div className="flex max-h-[70vh] items-center justify-center overflow-auto rounded-md bg-[var(--bg-subtle)] p-2">
                                {preview.mime_type.startsWith('image/') ? (
                                    <img
                                        src={preview.url}
                                        alt={preview.filename}
                                        className="max-h-[65vh] object-contain"
                                    />
                                ) : preview.mime_type === 'application/pdf' ? (
                                    <iframe
                                        src={preview.url}
                                        title={preview.filename}
                                        className="h-[65vh] w-full rounded"
                                    />
                                ) : (
                                    <div className="space-y-3 py-12 text-center">
                                        <FileText className="mx-auto h-12 w-12 text-[var(--text-muted)]" />
                                        <p className="text-sm text-[var(--text-secondary)]">
                                            {preview.filename} ({formatBytes(preview.size_bytes)})
                                        </p>
                                        <Button asChild size="sm">
                                            <a href={preview.download_url}>{t('common.download')}</a>
                                        </Button>
                                    </div>
                                )}
                            </div>
                        </>
                    )}
                </DialogContent>
            </Dialog>

            <AlertDialog open={Boolean(deleteTarget)} onOpenChange={(o) => !o && setDeleteTarget(null)}>
                <AlertDialogContent data-testid="delete-attachment-dialog">
                    <AlertDialogHeader>
                        <AlertDialogTitle>
                            {deleteTarget
                                ? t('projects.attachmentsPage.deleteTitle', { name: deleteTarget.filename })
                                : t('common.confirmDeleteTitle')}
                        </AlertDialogTitle>
                        <AlertDialogDescription>
                            {deleteTarget
                                ? t('projects.attachmentsPage.deleteDesc', { key: deleteTarget.issue_key })
                                : t('common.confirmDeleteDesc')}
                        </AlertDialogDescription>
                    </AlertDialogHeader>
                    <AlertDialogFooter>
                        <AlertDialogCancel>{t('common.cancel')}</AlertDialogCancel>
                        <AlertDialogAction onClick={confirmDelete} data-testid="confirm-delete-attachment-btn">
                            {t('common.delete')}
                        </AlertDialogAction>
                    </AlertDialogFooter>
                </AlertDialogContent>
            </AlertDialog>
        </ProjectLayout>
    );
}
