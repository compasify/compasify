import { Link } from '@inertiajs/react';
import {
    Archive,
    ArchiveRestore,
    ChevronRight,
    Code2,
    Columns2,
    Copy,
    Download,
    Eye,
    FileCode2,
    Focus,
    FolderInput,
    LayoutTemplate,
    Lock,
    LockOpen,
    Maximize2,
    MessageSquare,
    Minimize2,
    MoreHorizontal,
    PanelRight,
    Share2,
    Star,
    Trash2,
} from 'lucide-react';
import { Button } from '@/components/ui/button';
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuSeparator,
    DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip';
import { useTranslation } from '@/i18n';
import { docsIndexUrl } from '@/lib/docsApi';
import type { DocEditorViewMode, DocsPermissions, DocsSpace, PageDto, PageTreeItem } from '@/types/docs';
import { ancestorsOf } from './PageTreeSidebar';
import { PresenceSyncBar, type SyncStatus } from './PresenceSyncBar';

function IconAction({
    label,
    onClick,
    active,
    children,
    testId,
}: {
    label: string;
    onClick: () => void;
    active?: boolean;
    children: React.ReactNode;
    testId?: string;
}) {
    return (
        <Tooltip>
            <TooltipTrigger asChild>
                <Button
                    type="button"
                    variant="ghost"
                    size="icon"
                    aria-label={label}
                    aria-pressed={active}
                    onClick={onClick}
                    data-testid={testId}
                    className={`h-8 w-8 ${active ? 'text-[var(--accent-fg)]' : ''}`}
                >
                    {children}
                </Button>
            </TooltipTrigger>
            <TooltipContent>{label}</TooltipContent>
        </Tooltip>
    );
}

export function PageHeader({
    space,
    page,
    tree,
    title,
    syncStatus,
    currentUserId,
    permissions,
    commentCount,
    paneOpen,
    fullWidth,
    viewMode = 'rich',
    focusMode = false,
    onViewModeChange,
    onToggleFocusMode,
    onTogglePane,
    onToggleFavorite,
    onToggleLock,
    onShare,
    onOpenComments,
    onMove,
    onToggleArchive,
    onDelete,
    onSaveTemplate,
    onExport,
    onToggleFullWidth,
    onCopyLink,
    onCopyMarkdown,
}: {
    space: DocsSpace;
    page: PageDto;
    tree: PageTreeItem[];
    title: string;
    syncStatus: SyncStatus;
    currentUserId: number | null;
    permissions: DocsPermissions;
    commentCount: number;
    paneOpen: boolean;
    fullWidth: boolean;
    viewMode?: DocEditorViewMode;
    focusMode?: boolean;
    onViewModeChange?: (mode: DocEditorViewMode) => void;
    onToggleFocusMode?: () => void;
    onTogglePane: () => void;
    onToggleFavorite: () => void;
    onToggleLock: () => void;
    onShare: () => void;
    onOpenComments: () => void;
    onMove: () => void;
    onToggleArchive: () => void;
    onDelete: () => void;
    onSaveTemplate: () => void;
    onExport: () => void;
    onToggleFullWidth: () => void;
    onCopyLink: () => void;
    onCopyMarkdown?: () => void;
}) {
    const { t } = useTranslation();
    const ancestors = ancestorsOf(tree, page.id);
    const rootLabel = space.scope === 'project' && space.project ? space.project.name : t('docs.workspaceDocs');
    const archived = Boolean(page.archived_at);

    return (
        <div
            className="sticky top-14 z-20 flex h-13 items-center gap-2 border-b border-[var(--border-subtle)] bg-[var(--bg-canvas)]/95 px-4 backdrop-blur-xs sm:px-6"
            data-testid="page-header"
            data-print-hidden
        >
            <nav
                aria-label={t('docs.header.breadcrumbs')}
                className="flex min-w-0 flex-1 items-center gap-1 text-[13px]"
            >
                <Link
                    href={docsIndexUrl(space.scope, space.project?.id ?? null)}
                    className="shrink-0 truncate text-[var(--text-secondary)] hover:text-[var(--text-primary)] hover:underline"
                >
                    {rootLabel}
                </Link>
                {ancestors.map((a) => (
                    <span key={a.id} className="flex min-w-0 items-center gap-1">
                        <ChevronRight className="h-3.5 w-3.5 shrink-0 text-[var(--text-muted)]" />
                        <Link
                            href={a.url}
                            className="max-w-[10rem] truncate text-[var(--text-secondary)] hover:text-[var(--text-primary)] hover:underline"
                        >
                            {a.icon_emoji ? `${a.icon_emoji} ` : ''}
                            {a.title || t('docs.untitled')}
                        </Link>
                    </span>
                ))}
                <ChevronRight className="h-3.5 w-3.5 shrink-0 text-[var(--text-muted)]" />
                <span className="min-w-0 truncate font-medium text-[var(--text-primary)]">
                    {page.icon_emoji ? `${page.icon_emoji} ` : ''}
                    {title || t('docs.untitled')}
                </span>
                {page.is_locked && (
                    <span className="ml-1 inline-flex shrink-0 items-center gap-1 rounded bg-[var(--bg-subtle)] px-1.5 py-0.5 text-[10px] font-semibold text-[var(--text-secondary)]">
                        <Lock className="h-3 w-3" />
                        {t('docs.header.locked')}
                    </span>
                )}
                {archived && (
                    <span className="ml-1 inline-flex shrink-0 items-center gap-1 rounded bg-[var(--warning-bg)] px-1.5 py-0.5 text-[10px] font-semibold text-[var(--warning-fg)]">
                        <Archive className="h-3 w-3" />
                        {t('docs.header.archived')}
                    </span>
                )}
            </nav>

            <PresenceSyncBar pageId={page.id} status={syncStatus} currentUserId={currentUserId} />

            {onViewModeChange && (
                <div
                    role="group"
                    aria-label={t('docs.header.viewMode')}
                    data-testid="doc-view-mode-switcher"
                    className="hidden items-center rounded-md border border-[var(--border-default)] bg-[var(--bg-surface)] p-0.5 sm:inline-flex"
                >
                    <button
                        type="button"
                        onClick={() => onViewModeChange('rich')}
                        data-testid="view-mode-rich"
                        aria-pressed={viewMode === 'rich'}
                        className={`inline-flex cursor-pointer items-center gap-1 rounded px-2 py-1 text-[11px] font-medium transition-colors ${
                            viewMode === 'rich'
                                ? 'bg-[var(--bg-elevated)] text-[var(--text-primary)] shadow-2xs'
                                : 'text-[var(--text-muted)] hover:text-[var(--text-primary)]'
                        }`}
                    >
                        <Eye className="h-3 w-3" />
                        <span>{t('docs.header.modeRich')}</span>
                    </button>
                    <button
                        type="button"
                        onClick={() => onViewModeChange('source')}
                        data-testid="view-mode-source"
                        aria-pressed={viewMode === 'source'}
                        className={`inline-flex cursor-pointer items-center gap-1 rounded px-2 py-1 text-[11px] font-medium transition-colors ${
                            viewMode === 'source'
                                ? 'bg-[var(--bg-elevated)] text-[var(--text-primary)] shadow-2xs'
                                : 'text-[var(--text-muted)] hover:text-[var(--text-primary)]'
                        }`}
                    >
                        <Code2 className="h-3 w-3" />
                        <span>{t('docs.header.modeSource')}</span>
                    </button>
                    <button
                        type="button"
                        onClick={() => onViewModeChange('split')}
                        data-testid="view-mode-split"
                        aria-pressed={viewMode === 'split'}
                        className={`inline-flex cursor-pointer items-center gap-1 rounded px-2 py-1 text-[11px] font-medium transition-colors ${
                            viewMode === 'split'
                                ? 'bg-[var(--bg-elevated)] text-[var(--text-primary)] shadow-2xs'
                                : 'text-[var(--text-muted)] hover:text-[var(--text-primary)]'
                        }`}
                    >
                        <Columns2 className="h-3 w-3" />
                        <span>{t('docs.header.modeSplit')}</span>
                    </button>
                </div>
            )}

            <div className="flex shrink-0 items-center gap-0.5">
                {onToggleFocusMode && (
                    <IconAction
                        label={focusMode ? t('docs.header.exitFocusMode') : t('docs.header.focusMode')}
                        onClick={onToggleFocusMode}
                        active={focusMode}
                        testId="page-focus-mode-toggle"
                    >
                        <Focus className="h-4 w-4" />
                    </IconAction>
                )}
                <IconAction
                    label={page.is_favorite ? t('docs.header.unfavorite') : t('docs.header.favorite')}
                    onClick={onToggleFavorite}
                    active={page.is_favorite}
                    testId="page-favorite-toggle"
                >
                    <Star className={`h-4 w-4 ${page.is_favorite ? 'fill-[#E2B203] text-[#E2B203]' : ''}`} />
                </IconAction>
                {permissions.canManage && (
                    <IconAction
                        label={page.is_locked ? t('docs.header.unlock') : t('docs.header.lock')}
                        onClick={onToggleLock}
                        active={page.is_locked}
                        testId="page-lock-toggle"
                    >
                        {page.is_locked ? <Lock className="h-4 w-4" /> : <LockOpen className="h-4 w-4" />}
                    </IconAction>
                )}
                <IconAction label={t('docs.header.share')} onClick={onShare} testId="page-share">
                    <Share2 className="h-4 w-4" />
                </IconAction>
                <Tooltip>
                    <TooltipTrigger asChild>
                        <Button
                            type="button"
                            variant="ghost"
                            size="sm"
                            onClick={onOpenComments}
                            aria-label={t('docs.comments.title')}
                            data-testid="page-open-comments"
                            className="h-8 gap-1 px-2"
                        >
                            <MessageSquare className="h-4 w-4" />
                            {commentCount > 0 && <span className="text-xs">{commentCount}</span>}
                        </Button>
                    </TooltipTrigger>
                    <TooltipContent>{t('docs.comments.title')}</TooltipContent>
                </Tooltip>
                <IconAction
                    label={paneOpen ? t('docs.pane.close') : t('docs.pane.open')}
                    onClick={onTogglePane}
                    active={paneOpen}
                    testId="page-pane-toggle"
                >
                    <PanelRight className="h-4 w-4" />
                </IconAction>
                <DropdownMenu>
                    <DropdownMenuTrigger asChild>
                        <Button
                            type="button"
                            variant="ghost"
                            size="icon"
                            className="h-8 w-8"
                            aria-label={t('docs.header.more')}
                            data-testid="page-more-menu"
                        >
                            <MoreHorizontal className="h-4 w-4" />
                        </Button>
                    </DropdownMenuTrigger>
                    <DropdownMenuContent align="end" className="w-56">
                        {onViewModeChange && (
                            <div className="sm:hidden">
                                <DropdownMenuItem onSelect={() => onViewModeChange('rich')}>
                                    <Eye className="h-3.5 w-3.5" />
                                    {t('docs.header.modeRich')}
                                </DropdownMenuItem>
                                <DropdownMenuItem onSelect={() => onViewModeChange('source')}>
                                    <Code2 className="h-3.5 w-3.5" />
                                    {t('docs.header.modeSource')}
                                </DropdownMenuItem>
                                <DropdownMenuItem onSelect={() => onViewModeChange('split')}>
                                    <Columns2 className="h-3.5 w-3.5" />
                                    {t('docs.header.modeSplit')}
                                </DropdownMenuItem>
                                <DropdownMenuSeparator />
                            </div>
                        )}
                        {onToggleFocusMode && (
                            <DropdownMenuItem onSelect={onToggleFocusMode} data-testid="page-menu-focus-mode">
                                <Focus className="h-3.5 w-3.5" />
                                {focusMode ? t('docs.header.exitFocusMode') : t('docs.header.focusMode')}
                            </DropdownMenuItem>
                        )}
                        {permissions.canEdit && (
                            <DropdownMenuItem onSelect={onToggleFullWidth} data-testid="page-toggle-full-width">
                                {fullWidth ? (
                                    <Minimize2 className="h-3.5 w-3.5" />
                                ) : (
                                    <Maximize2 className="h-3.5 w-3.5" />
                                )}
                                {fullWidth ? t('docs.header.standardWidth') : t('docs.header.fullWidth')}
                            </DropdownMenuItem>
                        )}
                        {onCopyMarkdown && (
                            <DropdownMenuItem onSelect={onCopyMarkdown} data-testid="page-copy-markdown">
                                <FileCode2 className="h-3.5 w-3.5" />
                                {t('docs.header.copyMarkdown')}
                            </DropdownMenuItem>
                        )}
                        <DropdownMenuItem onSelect={onCopyLink}>
                            <Copy className="h-3.5 w-3.5" />
                            {t('docs.share.copyLink')}
                        </DropdownMenuItem>
                        {permissions.canManage && (
                            <DropdownMenuItem onSelect={onMove} data-testid="page-move">
                                <FolderInput className="h-3.5 w-3.5" />
                                {t('docs.move.title')}
                            </DropdownMenuItem>
                        )}
                        {permissions.canSaveTemplate && (
                            <DropdownMenuItem onSelect={onSaveTemplate} data-testid="page-save-template">
                                <LayoutTemplate className="h-3.5 w-3.5" />
                                {t('docs.templates.saveAs')}
                            </DropdownMenuItem>
                        )}
                        <DropdownMenuItem onSelect={onExport} data-testid="page-export">
                            <Download className="h-3.5 w-3.5" />
                            {t('docs.export.title')}
                        </DropdownMenuItem>
                        {permissions.canManage && (
                            <>
                                <DropdownMenuSeparator />
                                <DropdownMenuItem onSelect={onToggleArchive} data-testid="page-archive-toggle">
                                    {archived ? (
                                        <ArchiveRestore className="h-3.5 w-3.5" />
                                    ) : (
                                        <Archive className="h-3.5 w-3.5" />
                                    )}
                                    {archived ? t('docs.header.restore') : t('docs.header.archive')}
                                </DropdownMenuItem>
                                <DropdownMenuItem
                                    onSelect={onDelete}
                                    className="text-[var(--danger-fg)]"
                                    data-testid="page-delete"
                                >
                                    <Trash2 className="h-3.5 w-3.5" />
                                    {t('common.delete')}
                                </DropdownMenuItem>
                            </>
                        )}
                    </DropdownMenuContent>
                </DropdownMenu>
            </div>
        </div>
    );
}
