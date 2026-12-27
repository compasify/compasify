import { DataTableMenuLabel } from '@/components/docs/DataTableMenuLabel';
import { isUntitled } from '@/lib/docsApi';
import { Link } from '@inertiajs/react';
import {
    Brush,
    Clock,
    Database,
    ExternalLink,
    FileSpreadsheet,
    Folder,
    Link2,
    PenTool,
    Plus,
    Presentation,
} from 'lucide-react';
import { useState } from 'react';
import { toast } from 'sonner';
import { PageTypeIcon } from '@/components/docs/PageTypeIcon';
import { EmptyState } from '@/components/empty/EmptyState';
import { Button } from '@/components/ui/button';
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import { Input } from '@/components/ui/input';
import { useTranslation } from '@/i18n';
import type { PageContentType, PageTreeItem } from '@/types/docs';
import { DocsLineIcon } from '@/components/icons/DocsIcons';

export function FolderView({
    folderId,
    tree,
    canCreate,
    onCreateChild,
}: {
    folderId: number;
    tree: PageTreeItem[];
    canCreate: boolean;
    onCreateChild: (parentId: number, options?: { contentType?: PageContentType }) => void;
}) {
    const { t, locale } = useTranslation();
    const children = tree.filter((item) => item.parent_id === folderId && !item.archived_at);

    const createMenu = canCreate ? (
        <DropdownMenu>
            <DropdownMenuTrigger asChild>
                <Button type="button" size="sm" variant="outline" data-testid="folder-create-inside">
                    <Plus className="h-3.5 w-3.5" />
                    {t('docs.folder.createInside')}
                </Button>
            </DropdownMenuTrigger>
            <DropdownMenuContent align="end" className="w-60">
                <DropdownMenuItem onSelect={() => onCreateChild(folderId, { contentType: 'page' })}>
                    <DocsLineIcon className="h-3.5 w-3.5" />
                    {t('docs.createTypes.page')}
                </DropdownMenuItem>
                <DropdownMenuItem onSelect={() => onCreateChild(folderId, { contentType: 'database' })}>
                    <Database className="h-3.5 w-3.5" />
                    <DataTableMenuLabel />
                </DropdownMenuItem>
                <DropdownMenuItem onSelect={() => onCreateChild(folderId, { contentType: 'spreadsheet' })}>
                    <FileSpreadsheet className="h-3.5 w-3.5" />
                    <DataTableMenuLabel type="spreadsheet" />
                </DropdownMenuItem>
                <DropdownMenuItem onSelect={() => onCreateChild(folderId, { contentType: 'design' })}>
                    <Brush className="h-3.5 w-3.5" />
                    {t('docs.createTypes.design')}
                </DropdownMenuItem>
                <DropdownMenuItem onSelect={() => onCreateChild(folderId, { contentType: 'presentation' })}>
                    <Presentation className="h-3.5 w-3.5" />
                    {t('docs.createTypes.presentation')}
                </DropdownMenuItem>
                <DropdownMenuItem onSelect={() => onCreateChild(folderId, { contentType: 'whiteboard' })}>
                    <PenTool className="h-3.5 w-3.5" />
                    {t('docs.createTypes.whiteboard')}
                </DropdownMenuItem>
                <DropdownMenuItem onSelect={() => onCreateChild(folderId, { contentType: 'folder' })}>
                    <Folder className="h-3.5 w-3.5" />
                    {t('docs.createTypes.folder')}
                </DropdownMenuItem>
            </DropdownMenuContent>
        </DropdownMenu>
    ) : null;

    return (
        <div className="mt-6 space-y-4" data-testid="doc-folder-view">
            <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border-subtle)] pb-2.5">
                <span className="text-xs font-medium text-[var(--text-muted)]">
                    {t('docs.folder.childCount', { count: children.length })}
                </span>
                {createMenu}
            </div>
            {children.length === 0 ? (
                <EmptyState
                    variant="generic"
                    title={t('docs.folder.emptyTitle')}
                    description={t('docs.folder.emptyDesc')}
                    actionLabel={canCreate ? t('docs.createTypes.page') : undefined}
                    onAction={canCreate ? () => onCreateChild(folderId, { contentType: 'page' }) : undefined}
                />
            ) : (
                <div className="grid grid-cols-1 gap-3 sm:grid-cols-2 lg:grid-cols-3">
                    {children.map((item) => (
                        <Link
                            key={item.id}
                            href={item.url}
                            data-testid={`folder-child-${item.id}`}
                            className="flex flex-col gap-2 rounded-lg border border-[var(--border-default)] bg-[var(--bg-elevated)] p-3.5 transition-all hover:border-[var(--border-strong)] hover:shadow-[var(--shadow-sm)]"
                        >
                            <div className="flex items-center gap-2.5">
                                <span className="flex h-8 w-8 shrink-0 items-center justify-center rounded-md bg-[var(--bg-subtle)]">
                                    <PageTypeIcon
                                        iconEmoji={item.icon_emoji}
                                        contentType={item.content_type}
                                        className="h-4 w-4"
                                        emojiClassName="text-base leading-none"
                                    />
                                </span>
                                <span className="min-w-0 flex-1 truncate text-sm font-semibold text-[var(--text-primary)]">
                                    {isUntitled(item.title) ? t('docs.untitled') : item.title}
                                </span>
                            </div>
                            <div className="flex items-center gap-1.5 text-[11px] text-[var(--text-muted)]">
                                <Clock className="h-3 w-3 shrink-0" />
                                <span className="truncate">
                                    {new Date(item.updated_at).toLocaleString(locale === 'vi' ? 'vi-VN' : 'en-US', {
                                        dateStyle: 'medium',
                                        timeStyle: 'short',
                                    })}
                                </span>
                            </div>
                        </Link>
                    ))}
                </div>
            )}
        </div>
    );
}

export function SmartLinkView({
    externalUrl,
    editable,
    onSaveUrl,
}: {
    externalUrl: string;
    editable: boolean;
    onSaveUrl: (nextUrl: string) => Promise<void> | void;
}) {
    const { t } = useTranslation();
    const [editing, setEditing] = useState(false);
    const [draftUrl, setDraftUrl] = useState(externalUrl);
    const [showPreview, setShowPreview] = useState(false);
    const [saving, setSaving] = useState(false);

    const safeHref = /^https?:\/\//i.test(externalUrl) ? externalUrl : '';

    const handleSave = async (e: React.FormEvent) => {
        e.preventDefault();
        const trimmed = draftUrl.trim();
        if (!/^https?:\/\//i.test(trimmed)) {
            toast.error(t('docs.createTypes.smartLinkInvalidUrl'));
            return;
        }
        setSaving(true);
        await onSaveUrl(trimmed);
        setSaving(false);
        setEditing(false);
        toast.success(t('docs.smartLink.urlSaved'));
    };

    return (
        <div className="mt-6 space-y-4" data-testid="doc-smart-link-view">
            <div className="rounded-xl border border-[var(--border-default)] bg-[var(--bg-elevated)] p-5 shadow-2xs">
                <div className="flex flex-wrap items-start justify-between gap-3">
                    <div className="flex min-w-0 flex-1 items-center gap-3">
                        <span className="flex h-10 w-10 shrink-0 items-center justify-center rounded-lg bg-[var(--accent-subtle)] text-[var(--accent-fg)]">
                            <Link2 className="h-5 w-5" />
                        </span>
                        <div className="min-w-0 flex-1">
                            <p className="text-xs font-medium text-[var(--text-muted)]">
                                {t('docs.createTypes.smartLink')}
                            </p>
                            {safeHref ? (
                                <a
                                    href={safeHref}
                                    target="_blank"
                                    rel="noopener noreferrer"
                                    className="block truncate text-sm font-medium text-[var(--accent-fg)] hover:underline"
                                >
                                    {safeHref}
                                </a>
                            ) : (
                                <span className="text-sm text-[var(--text-secondary)]">
                                    {t('docs.createTypes.smartLinkInvalidUrl')}
                                </span>
                            )}
                        </div>
                    </div>
                    <div className="flex flex-wrap items-center gap-2">
                        {safeHref && (
                            <Button
                                type="button"
                                size="sm"
                                variant="outline"
                                onClick={() => setShowPreview((prev) => !prev)}
                            >
                                {showPreview ? t('docs.smartLink.hidePreview') : t('docs.smartLink.showPreview')}
                            </Button>
                        )}
                        {editable && !editing && (
                            <Button
                                type="button"
                                size="sm"
                                variant="outline"
                                onClick={() => {
                                    setDraftUrl(externalUrl);
                                    setEditing(true);
                                }}
                            >
                                {t('docs.smartLink.editUrl')}
                            </Button>
                        )}
                        {safeHref && (
                            <Button asChild size="sm">
                                <a href={safeHref} target="_blank" rel="noopener noreferrer">
                                    <ExternalLink className="h-3.5 w-3.5" />
                                    {t('docs.smartLink.openExternal')}
                                </a>
                            </Button>
                        )}
                    </div>
                </div>

                {editing && (
                    <form
                        onSubmit={(e) => void handleSave(e)}
                        className="mt-4 flex flex-wrap items-center gap-2 border-t border-[var(--border-subtle)] pt-4"
                    >
                        <Input
                            type="url"
                            value={draftUrl}
                            onChange={(e) => setDraftUrl(e.target.value)}
                            placeholder={t('docs.createTypes.smartLinkUrlPlaceholder')}
                            className="min-w-60 flex-1"
                        />
                        <Button type="button" variant="ghost" size="sm" onClick={() => setEditing(false)}>
                            {t('common.cancel')}
                        </Button>
                        <Button type="submit" size="sm" disabled={saving}>
                            {t('docs.smartLink.saveUrl')}
                        </Button>
                    </form>
                )}
            </div>

            {showPreview && safeHref && (
                <div className="space-y-2">
                    <div className="overflow-hidden rounded-xl border border-[var(--border-default)] bg-[var(--bg-elevated)]">
                        <iframe
                            title={safeHref}
                            src={safeHref}
                            sandbox="allow-scripts allow-same-origin allow-popups"
                            referrerPolicy="no-referrer"
                            className="h-[60vh] w-full border-0"
                        />
                    </div>
                    <p className="text-xs text-[var(--text-muted)]">{t('docs.smartLink.previewFallback')}</p>
                </div>
            )}
        </div>
    );
}
