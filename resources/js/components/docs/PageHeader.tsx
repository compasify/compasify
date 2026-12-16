import { Link } from '@inertiajs/react';
import {
    Archive,
    ArchiveRestore,
    Bell,
    BellOff,
    ChevronRight,
    Code2,
    Columns2,
    Copy,
    CopyPlus,
    Download,
    Eye,
    FileCode2,
    Focus,
    FolderInput,
    GitPullRequest,
    LayoutTemplate,
    Lock,
    LockOpen,
    Maximize2,
    MessageSquare,
    Minimize2,
    MoreHorizontal,
    PanelRight,
    Share2,
    ShieldCheck,
    Sparkles,
    Star,
    Trash2,
} from 'lucide-react';
import { Avatar, AvatarFallback, AvatarImage } from '@/components/ui/avatar';
import { Button } from '@/components/ui/button';
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuSeparator,
    DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { Switch } from '@/components/ui/switch';
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip';
import { useTranslation } from '@/i18n';
import { docsSpaceUrl } from '@/lib/docsApi';
import type {
    DocEditorViewMode,
    DocsPermissions,
    DocsSpace,
    PageDto,
    PageTreeItem,
    PageWatcherItem,
} from '@/types/docs';
import type { CollabConnectionStatus } from '@/components/editor/collab/yjsBridge';
import type { EditorCollabMode } from '@/components/editor/extensions/SuggestionMarks';
import { ApprovalStatusBadge, VerificationStatusBadge } from './PageApprovalPanel';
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
    watchers = [],
    isWatching = false,
    watchIncludeSubpages = false,
    isMuted = false,
    watchBusy = false,
    onViewModeChange,
    onToggleFocusMode,
    onTogglePane,
    onToggleFavorite,
    onToggleLock,
    onShare,
    onOpenComments,
    onMove,
    onDuplicate,
    onWatchChange,
    onToggleMute,
    onToggleArchive,
    onDelete,
    onSaveTemplate,
    onExport,
    onToggleFullWidth,
    onCopyLink,
    onCopyMarkdown,
    onOpenApprovals,
    onOpenChangeRequests,
    onOpenAiAssistant,
    collabStatus,
    editorMode,
    pendingSuggestionsCount = 0,
    changeRequestCount = 0,
    isGuest = false,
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
    watchers?: PageWatcherItem[];
    isWatching?: boolean;
    watchIncludeSubpages?: boolean;
    isMuted?: boolean;
    watchBusy?: boolean;
    onViewModeChange?: (mode: DocEditorViewMode) => void;
    onToggleFocusMode?: () => void;
    onTogglePane: () => void;
    onToggleFavorite: () => void;
    onToggleLock: () => void;
    onShare: () => void;
    onOpenComments: () => void;
    onMove: () => void;
    onDuplicate?: () => void;
    onWatchChange?: (watching: boolean, includeSubpages: boolean) => void;
    onToggleMute?: () => void;
    onToggleArchive: () => void;
    onDelete: () => void;
    onSaveTemplate: () => void;
    onExport: () => void;
    onToggleFullWidth: () => void;
    onCopyLink: () => void;
    onCopyMarkdown?: () => void;
    onOpenApprovals?: () => void;
    onOpenChangeRequests?: () => void;
    onOpenAiAssistant?: () => void;
    collabStatus?: CollabConnectionStatus;
    editorMode?: EditorCollabMode;
    pendingSuggestionsCount?: number;
    changeRequestCount?: number;
    isGuest?: boolean;
}) {
    const { t } = useTranslation();
    const ancestors = ancestorsOf(tree, page.id);
    const rootLabel =
        space.name ?? (space.scope === 'project' && space.project ? space.project.name : t('docs.workspaceDocs'));
    const archived = Boolean(page.archived_at);
    const canExport = permissions.canExport !== false;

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
                    href={docsSpaceUrl(space)}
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
                {page.content_type === 'blog_post' && (
                    <span className="ml-1 hidden shrink-0 items-center rounded bg-[var(--accent-subtle)] px-1.5 py-0.5 text-[10px] font-semibold text-[var(--accent-fg)] sm:inline-flex">
                        {t('docs.blog.badge')}
                    </span>
                )}
                <span className="hidden shrink-0 items-center gap-1 lg:inline-flex">
                    <VerificationStatusBadge status={page.verification_status} />
                </span>
            </nav>

            {onOpenApprovals && !isGuest && (
                <Button
                    type="button"
                    variant="ghost"
                    size="sm"
                    onClick={onOpenApprovals}
                    className="hidden h-7 gap-1 px-2 text-xs sm:inline-flex"
                    data-testid="page-approvals-trigger"
                >
                    <ShieldCheck className="h-3.5 w-3.5 text-[var(--accent-fg)]" />
                    <ApprovalStatusBadge
                        status={page.approval_status}
                        editedAfterApproval={page.edited_after_approval}
                    />
                </Button>
            )}

            {onOpenChangeRequests && (
                <Button
                    type="button"
                    variant="ghost"
                    size="sm"
                    onClick={onOpenChangeRequests}
                    className="hidden h-7 gap-1 px-2 text-xs sm:inline-flex"
                    data-testid="page-change-requests-trigger"
                >
                    <GitPullRequest className="h-3.5 w-3.5 text-[var(--accent-fg)]" />
                    <span>{t('docs.changeRequests.headerButton')}</span>
                    {changeRequestCount > 0 && (
                        <span className="rounded-full bg-[var(--accent-subtle)] px-1.5 py-0.2 text-[10px] font-semibold text-[var(--accent-fg)] tabular-nums">
                            {changeRequestCount}
                        </span>
                    )}
                </Button>
            )}

            <PresenceSyncBar
                pageId={page.id}
                status={syncStatus}
                currentUserId={currentUserId}
                collabStatus={collabStatus}
                editorMode={editorMode}
                pendingSuggestionsCount={pendingSuggestionsCount}
            />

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
                {(onWatchChange || onToggleMute) && (
                    <Popover>
                        <Tooltip>
                            <TooltipTrigger asChild>
                                <PopoverTrigger asChild>
                                    <Button
                                        type="button"
                                        variant="ghost"
                                        size="icon"
                                        aria-label={isWatching ? t('docs.header.watching') : t('docs.header.watch')}
                                        aria-pressed={isWatching}
                                        data-testid="page-watch-trigger"
                                        className={`relative h-8 w-8 ${
                                            isMuted
                                                ? 'text-[var(--text-muted)]'
                                                : isWatching
                                                  ? 'text-[var(--accent-fg)]'
                                                  : ''
                                        }`}
                                    >
                                        {isMuted ? (
                                            <BellOff className="h-4 w-4" />
                                        ) : (
                                            <Bell className={`h-4 w-4 ${isWatching ? 'fill-current/15' : ''}`} />
                                        )}
                                        {watchers.length > 0 && (
                                            <span className="absolute -top-0.5 -right-0.5 flex h-3.5 min-w-3.5 items-center justify-center rounded-full bg-[var(--accent-primary)] px-1 text-[9px] font-bold text-white">
                                                {watchers.length}
                                            </span>
                                        )}
                                    </Button>
                                </PopoverTrigger>
                            </TooltipTrigger>
                            <TooltipContent>
                                {isMuted
                                    ? t('docs.header.muteNotifications')
                                    : isWatching
                                      ? t('docs.header.watching')
                                      : t('docs.header.watch')}
                            </TooltipContent>
                        </Tooltip>
                        <PopoverContent align="end" className="w-72 space-y-3 p-3" data-testid="page-watch-popover">
                            <div className="flex items-start justify-between gap-2">
                                <div>
                                    <p className="text-xs font-semibold text-[var(--text-primary)]">
                                        {t('docs.watchers.title')}
                                    </p>
                                    <p className="text-[11px] text-[var(--text-muted)]">
                                        {t('docs.watchers.description')}
                                    </p>
                                </div>
                                <span className="shrink-0 rounded-full bg-[var(--bg-subtle)] px-2 py-0.5 text-[10px] font-semibold text-[var(--text-secondary)]">
                                    {t('docs.header.watchersCount', { count: watchers.length })}
                                </span>
                            </div>

                            {onWatchChange && (
                                <div className="space-y-2 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-2.5">
                                    <div className="flex items-center justify-between gap-2">
                                        <span className="text-xs font-medium text-[var(--text-primary)]">
                                            {t('docs.watchers.selfWatch')}
                                        </span>
                                        <Switch
                                            checked={isWatching}
                                            disabled={watchBusy}
                                            onCheckedChange={(checked) => onWatchChange(checked, watchIncludeSubpages)}
                                            aria-label={t('docs.watchers.selfWatch')}
                                            data-testid="page-watch-switch"
                                        />
                                    </div>
                                    <div className="flex items-center justify-between gap-2">
                                        <span className="text-[11px] text-[var(--text-secondary)]">
                                            {t('docs.header.watchSubtree')}
                                        </span>
                                        <Switch
                                            checked={watchIncludeSubpages}
                                            disabled={watchBusy}
                                            onCheckedChange={(checked) => onWatchChange(true, checked)}
                                            aria-label={t('docs.header.watchSubtree')}
                                            data-testid="page-watch-subtree-switch"
                                        />
                                    </div>
                                </div>
                            )}

                            {onToggleMute && (
                                <div className="space-y-1">
                                    <div className="flex items-center justify-between gap-2 rounded-md border border-[var(--border-subtle)] px-2.5 py-2">
                                        <span className="text-xs text-[var(--text-secondary)]">
                                            {t('docs.header.muteNotifications')}
                                        </span>
                                        <Switch
                                            checked={isMuted}
                                            disabled={watchBusy}
                                            onCheckedChange={() => onToggleMute()}
                                            aria-label={t('docs.header.muteNotifications')}
                                            data-testid="page-mute-switch"
                                        />
                                    </div>
                                    {isMuted && (
                                        <p className="text-[11px] text-[var(--text-muted)]">
                                            {t('docs.watchers.mutedNotice')}
                                        </p>
                                    )}
                                </div>
                            )}

                            {watchers.length > 0 && (
                                <div className="space-y-1.5 border-t border-[var(--border-subtle)] pt-2">
                                    <ul className="max-h-32 space-y-1 overflow-y-auto">
                                        {watchers.map((w) => (
                                            <li key={w.id} className="flex items-center justify-between gap-2 text-xs">
                                                <div className="flex min-w-0 items-center gap-1.5">
                                                    <Avatar className="h-5 w-5">
                                                        {w.user.avatar_url && (
                                                            <AvatarImage src={w.user.avatar_url} alt={w.user.name} />
                                                        )}
                                                        <AvatarFallback className="bg-[var(--accent-primary)] text-[9px] font-semibold text-white">
                                                            {w.user.name.slice(0, 2).toUpperCase()}
                                                        </AvatarFallback>
                                                    </Avatar>
                                                    <span className="truncate text-[var(--text-primary)]">
                                                        {w.user.name}
                                                    </span>
                                                </div>
                                                {w.include_subpages && (
                                                    <span className="shrink-0 rounded bg-[var(--bg-subtle)] px-1.5 py-0.5 text-[10px] text-[var(--text-muted)]">
                                                        {t('docs.watchers.includeSubpages')}
                                                    </span>
                                                )}
                                            </li>
                                        ))}
                                    </ul>
                                </div>
                            )}
                        </PopoverContent>
                    </Popover>
                )}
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
                {onOpenAiAssistant && !isGuest && (
                    <IconAction
                        label={t('docs.ai.openButton')}
                        onClick={onOpenAiAssistant}
                        testId="page-ai-assistant-trigger"
                    >
                        <Sparkles className="h-4 w-4" />
                    </IconAction>
                )}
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
                        {permissions.canCreate && onDuplicate && !isGuest && (
                            <DropdownMenuItem onSelect={onDuplicate} data-testid="page-duplicate">
                                <CopyPlus className="h-3.5 w-3.5" />
                                {t('docs.header.duplicatePage')}
                            </DropdownMenuItem>
                        )}
                        {permissions.canManage && !isGuest && (
                            <DropdownMenuItem onSelect={onMove} data-testid="page-move">
                                <FolderInput className="h-3.5 w-3.5" />
                                {t('docs.move.title')}
                            </DropdownMenuItem>
                        )}
                        {permissions.canSaveTemplate && !isGuest && (
                            <DropdownMenuItem onSelect={onSaveTemplate} data-testid="page-save-template">
                                <LayoutTemplate className="h-3.5 w-3.5" />
                                {t('docs.templates.saveAs')}
                            </DropdownMenuItem>
                        )}
                        {onOpenApprovals && !isGuest && (
                            <DropdownMenuItem onSelect={onOpenApprovals} data-testid="page-menu-approvals">
                                <ShieldCheck className="h-3.5 w-3.5" />
                                {t('docs.approvals.buttonLabel')}
                            </DropdownMenuItem>
                        )}
                        {canExport && (
                            <DropdownMenuItem onSelect={onExport} data-testid="page-export">
                                <Download className="h-3.5 w-3.5" />
                                {t('docs.export.title')}
                            </DropdownMenuItem>
                        )}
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
