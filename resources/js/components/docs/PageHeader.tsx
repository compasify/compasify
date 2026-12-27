import { Link } from '@inertiajs/react';
import {
    Archive,
    ArchiveRestore,
    Bell,
    BellOff,
    Check,
    ChevronDown,
    ChevronLeft,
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
    History,
    LayoutTemplate,
    Lock,
    type LucideIcon,
    LockOpen,
    Maximize2,
    MessageSquare,
    MessageSquareDiff,
    Minimize2,
    MoreHorizontal,
    PanelRight,
    Pencil,
    Share2,
    ShieldCheck,
    Sparkles,
    Star,
    Trash2,
    NotebookPen,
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
import { docsProjectName, docsSpaceUrl, isUntitled } from '@/lib/docsApi';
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
import { FLOATING_BAR } from '@/components/whiteboard/WhiteboardPalette';
import { cn, getInitials } from '@/lib/utils';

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
                    className={`h-8 w-8 ${active ? 'bg-[var(--accent-subtle)] text-[var(--accent-fg)]' : ''}`}
                >
                    {children}
                </Button>
            </TooltipTrigger>
            <TooltipContent>{label}</TooltipContent>
        </Tooltip>
    );
}

/** An entry of the page menu for the file behind a spreadsheet or a presentation. */
export interface PageFileAction {
    key: string;
    label: string;
    icon: LucideIcon;
    disabled?: boolean;
    /** Needs the right to export the page. */
    isExport?: boolean;
    onSelect: () => void;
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
    fileActions = [],
    onOpenSideBySide,
    onMeetingNotes,
    onIssueDrafts,
    onToggleFullWidth,
    onCopyLink,
    onCopyMarkdown,
    onOpenApprovals,
    onOpenChangeRequests,
    onOpenAiAssistant,
    publishBusy = false,
    publishNeedsApproval = false,
    isEditing = true,
    canSuggest = false,
    onEnterEdit,
    onEditorModeChange,
    onPublishUpdate,
    onOpenNamedVersion,
    collabStatus,
    editorMode,
    pendingSuggestionsCount = 0,
    changeRequestCount = 0,
    isGuest = false,
    floating = false,
    onTitleChange,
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
    onExport?: () => void;
    fileActions?: PageFileAction[];
    onOpenSideBySide?: () => void;
    onMeetingNotes?: () => void;
    onIssueDrafts?: () => void;
    /** Left out where the content always takes the whole width. */
    onToggleFullWidth?: () => void;
    onCopyLink: () => void;
    onCopyMarkdown?: () => void;
    onOpenApprovals?: () => void;
    onOpenChangeRequests?: () => void;
    onOpenAiAssistant?: () => void;
    publishBusy?: boolean;
    /** Publishing starts with sending the page for approval. */
    publishNeedsApproval?: boolean;
    isEditing?: boolean;
    canSuggest?: boolean;
    onEnterEdit?: () => void;
    onEditorModeChange?: (mode: EditorCollabMode) => void;
    onPublishUpdate?: (notifyWatchers: boolean) => void;
    onOpenNamedVersion?: () => void;
    collabStatus?: CollabConnectionStatus;
    editorMode?: EditorCollabMode;
    pendingSuggestionsCount?: number;
    changeRequestCount?: number;
    isGuest?: boolean;
    /** Two bars that lie on a whiteboard, instead of a row above the page. */
    floating?: boolean;
    /** Makes the title a field, where the page shows no title of its own. */
    onTitleChange?: (title: string) => void;
}) {
    const { t } = useTranslation();
    const ancestors = ancestorsOf(tree, page.id);
    const isDesign = page.content_type === 'design' || page.content_type === 'interface';
    const rootLabel = isDesign ? t('design.library.title') : docsProjectName(space, t);
    const rootHref = isDesign
        ? space.project
            ? `/projects/${space.project.id}/designs`
            : '/designs'
        : docsSpaceUrl(space);
    const archived = Boolean(page.archived_at);
    const canExport = permissions.canExport !== false;

    return (
        <div
            className={
                floating
                    ? 'pointer-events-none flex min-w-0 flex-1 items-start justify-between gap-2 *:pointer-events-auto'
                    : 'flex h-12 shrink-0 items-center gap-2 border-b border-[var(--border-default)] bg-[var(--bg-elevated)]/95 px-4 backdrop-blur-xs sm:px-6 max-sm:h-14 max-sm:gap-1 max-sm:px-2 max-sm:[&_button]:min-h-11 max-sm:[&_button]:min-w-11'
            }
            data-testid="page-header"
            data-print-hidden
        >
            <nav
                aria-label={t('docs.header.breadcrumbs')}
                className={cn(
                    'flex min-w-0 items-center gap-1 text-[13px]',
                    floating ? cn(FLOATING_BAR, 'h-[42px] px-3 max-sm:pl-0') : 'flex-1',
                )}
            >
                <Link
                    href={ancestors.at(-1)?.url ?? rootHref}
                    aria-label={t('docs.header.back')}
                    className="flex h-11 w-9 shrink-0 items-center justify-center text-[var(--text-secondary)] sm:hidden"
                    data-testid="page-header-back"
                >
                    <ChevronLeft className="h-5 w-5" />
                </Link>
                <Link
                    href={rootHref}
                    className={cn(
                        'max-sm:hidden shrink-0 truncate text-[var(--text-secondary)] hover:text-[var(--text-primary)] hover:underline',
                        floating && '@max-[960px]:hidden',
                    )}
                >
                    {rootLabel}
                </Link>
                {ancestors.map((a) => (
                    <span
                        key={a.id}
                        className={cn(
                            'flex min-w-0 items-center gap-1 max-sm:hidden',
                            floating && '@max-[960px]:hidden',
                        )}
                    >
                        <ChevronRight className="h-3.5 w-3.5 shrink-0 text-[var(--text-muted)]" />
                        <Link
                            href={a.url}
                            className="max-w-[10rem] truncate text-[var(--text-secondary)] hover:text-[var(--text-primary)] hover:underline"
                        >
                            {a.icon_emoji ? `${a.icon_emoji} ` : ''}
                            {isUntitled(a.title) ? t('docs.untitled') : a.title}
                        </Link>
                    </span>
                ))}
                {page.content_type === 'blog_post' && (
                    <span className="flex shrink-0 items-center gap-1 max-sm:hidden">
                        <ChevronRight className="h-3.5 w-3.5 shrink-0 text-[var(--text-muted)]" />
                        <Link
                            href={`${docsSpaceUrl(space)}${docsSpaceUrl(space).includes('?') ? '&' : '?'}tab=blog`}
                            className="text-[var(--text-secondary)] hover:text-[var(--text-primary)] hover:underline"
                        >
                            {t('docs.projects.blogTab')}
                        </Link>
                    </span>
                )}
                <ChevronRight
                    className={cn(
                        'h-3.5 w-3.5 shrink-0 text-[var(--text-muted)] max-sm:hidden',
                        floating && '@max-[960px]:hidden',
                    )}
                />
                {onTitleChange ? (
                    <input
                        value={isUntitled(title) ? '' : title}
                        placeholder={t('docs.untitled')}
                        aria-label={t('docs.banner.titleLabel')}
                        maxLength={500}
                        onChange={(event) => onTitleChange(event.target.value)}
                        onKeyDown={(event) => event.key === 'Enter' && event.currentTarget.blur()}
                        className="field-sizing-content max-w-72 min-w-16 truncate rounded px-1 py-0.5 text-sm font-semibold text-[var(--text-primary)] outline-none hover:bg-[var(--bg-hover)] focus:bg-[var(--bg-hover)]"
                        data-testid="page-title-input"
                    />
                ) : (
                    <span className="min-w-0 truncate font-medium text-[var(--text-primary)]">
                        {page.icon_emoji ? `${page.icon_emoji} ` : ''}
                        {isUntitled(title) ? t('docs.untitled') : title}
                    </span>
                )}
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

            <div className={floating ? cn(FLOATING_BAR, 'shrink-0 gap-1') : 'contents'}>
                {onOpenApprovals &&
                    !isGuest &&
                    ((page.approval_status && page.approval_status !== 'draft') || page.edited_after_approval) && (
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

                {onOpenChangeRequests && changeRequestCount > 0 && (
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
                        <span className="rounded-full bg-[var(--accent-subtle)] px-1.5 py-0.5 text-[10px] font-semibold text-[var(--accent-fg)] tabular-nums">
                            {changeRequestCount}
                        </span>
                    </Button>
                )}

                <PresenceSyncBar
                    pageId={page.id}
                    status={syncStatus}
                    currentUserId={currentUserId}
                    collabStatus={collabStatus}
                    editorMode={editorMode}
                    pendingSuggestionsCount={pendingSuggestionsCount}
                    quiet={floating}
                />

                {!floating && (
                    <div className="hidden h-4 w-px shrink-0 bg-[var(--border-default)] sm:block" aria-hidden="true" />
                )}
                <div className="flex shrink-0 items-center gap-1">
                    {(() => {
                        const isUnlockedPage = !page.is_locked && !archived && page.content_type !== 'folder';
                        const canToggleEdit = permissions.canEdit && isUnlockedPage;
                        const canSuggestUnlocked = canSuggest && isUnlockedPage;
                        const showEditSplit = canToggleEdit && !isEditing && Boolean(onEnterEdit || onEditorModeChange);
                        const showSuggestOnlyEntry =
                            !canToggleEdit && canSuggestUnlocked && !isEditing && Boolean(onEditorModeChange);
                        const showPublishSplit = canToggleEdit && isEditing && Boolean(onPublishUpdate);
                        const showModeDropdown =
                            isEditing && Boolean(onEditorModeChange) && (canToggleEdit || canSuggestUnlocked);
                        const currentMode: EditorCollabMode = editorMode ?? (isEditing ? 'editing' : 'viewing');
                        return (
                            <>
                                {showEditSplit && (
                                    <div className="flex shrink-0 items-center" data-testid="page-enter-edit-group">
                                        <Tooltip>
                                            <TooltipTrigger asChild>
                                                <Button
                                                    type="button"
                                                    size="sm"
                                                    onClick={() =>
                                                        onEditorModeChange
                                                            ? onEditorModeChange('editing')
                                                            : onEnterEdit?.()
                                                    }
                                                    data-testid="page-enter-edit"
                                                    className={`h-8 gap-1.5 px-3 text-xs ${
                                                        canSuggestUnlocked && onEditorModeChange ? 'rounded-r-none' : ''
                                                    }`}
                                                >
                                                    <Pencil className="h-3.5 w-3.5" />
                                                    <span>{t('docs.header.editPage')}</span>
                                                </Button>
                                            </TooltipTrigger>
                                            <TooltipContent>{t('docs.header.editPageTooltip')}</TooltipContent>
                                        </Tooltip>
                                        {canSuggestUnlocked && onEditorModeChange && (
                                            <DropdownMenu>
                                                <DropdownMenuTrigger asChild>
                                                    <Button
                                                        type="button"
                                                        size="icon"
                                                        aria-label={t('docs.suggestions.modeGroup')}
                                                        data-testid="page-mode-menu"
                                                        className="h-8 w-7 rounded-l-none border-l border-white/25"
                                                    >
                                                        <ChevronDown className="h-3.5 w-3.5" />
                                                    </Button>
                                                </DropdownMenuTrigger>
                                                <DropdownMenuContent align="end" className="w-52">
                                                    <DropdownMenuItem
                                                        onSelect={() => onEditorModeChange('editing')}
                                                        data-testid="doc-mode-editing"
                                                    >
                                                        <Pencil className="h-3.5 w-3.5" />
                                                        <span className="flex-1">
                                                            {t('docs.suggestions.mode.editing')}
                                                        </span>
                                                        {currentMode === 'editing' && (
                                                            <Check className="h-3.5 w-3.5 text-[var(--accent-fg)]" />
                                                        )}
                                                    </DropdownMenuItem>
                                                    <DropdownMenuItem
                                                        onSelect={() => onEditorModeChange('suggesting')}
                                                        data-testid="doc-mode-suggesting"
                                                    >
                                                        <MessageSquareDiff className="h-3.5 w-3.5" />
                                                        <span className="flex-1">
                                                            {t('docs.suggestions.mode.suggesting')}
                                                        </span>
                                                        {currentMode === 'suggesting' && (
                                                            <Check className="h-3.5 w-3.5 text-[var(--accent-fg)]" />
                                                        )}
                                                    </DropdownMenuItem>
                                                    <DropdownMenuItem
                                                        onSelect={() => onEditorModeChange('viewing')}
                                                        data-testid="doc-mode-viewing"
                                                    >
                                                        <Eye className="h-3.5 w-3.5" />
                                                        <span className="flex-1">
                                                            {t('docs.suggestions.mode.viewing')}
                                                        </span>
                                                        {currentMode === 'viewing' && (
                                                            <Check className="h-3.5 w-3.5 text-[var(--accent-fg)]" />
                                                        )}
                                                    </DropdownMenuItem>
                                                </DropdownMenuContent>
                                            </DropdownMenu>
                                        )}
                                    </div>
                                )}
                                {showSuggestOnlyEntry && onEditorModeChange && (
                                    <Button
                                        type="button"
                                        size="sm"
                                        onClick={() => onEditorModeChange('suggesting')}
                                        data-testid="page-enter-suggest"
                                        className="h-8 gap-1.5 px-3 text-xs"
                                    >
                                        <MessageSquareDiff className="h-3.5 w-3.5" />
                                        <span>{t('docs.suggestions.mode.suggesting')}</span>
                                    </Button>
                                )}
                                {showPublishSplit && onPublishUpdate && (
                                    <div className="flex shrink-0 items-center" data-testid="page-publish-split">
                                        <Tooltip>
                                            <TooltipTrigger asChild>
                                                <Button
                                                    type="button"
                                                    size="sm"
                                                    disabled={publishBusy}
                                                    onClick={() => onPublishUpdate(true)}
                                                    data-testid="page-publish-update"
                                                    className={`h-8 px-3 text-xs ${onOpenNamedVersion ? 'rounded-r-none' : ''}`}
                                                >
                                                    {publishBusy
                                                        ? t('docs.publish.updating')
                                                        : publishNeedsApproval
                                                          ? t('docs.publish.sendForApproval')
                                                          : t('docs.publish.update')}
                                                </Button>
                                            </TooltipTrigger>
                                            <TooltipContent>
                                                {publishNeedsApproval
                                                    ? t('docs.publish.sendForApprovalTooltip')
                                                    : t('docs.publish.updateTooltip')}
                                            </TooltipContent>
                                        </Tooltip>
                                        <DropdownMenu>
                                            <DropdownMenuTrigger asChild>
                                                <Button
                                                    type="button"
                                                    size="icon"
                                                    disabled={publishBusy}
                                                    aria-label={t('docs.header.more')}
                                                    data-testid="page-publish-menu"
                                                    className="h-8 w-7 rounded-l-none border-l border-white/25"
                                                >
                                                    <ChevronDown className="h-3.5 w-3.5" />
                                                </Button>
                                            </DropdownMenuTrigger>
                                            <DropdownMenuContent align="end" className="w-60">
                                                <DropdownMenuItem
                                                    onSelect={() => onPublishUpdate(false)}
                                                    data-testid="page-publish-silent"
                                                >
                                                    <BellOff className="h-3.5 w-3.5" />
                                                    {publishNeedsApproval
                                                        ? t('docs.publish.sendWithoutNotifying')
                                                        : t('docs.publish.updateWithoutNotifying')}
                                                </DropdownMenuItem>
                                                {onOpenNamedVersion && (
                                                    <DropdownMenuItem
                                                        onSelect={onOpenNamedVersion}
                                                        data-testid="page-publish-named"
                                                    >
                                                        <History className="h-3.5 w-3.5" />
                                                        {t('docs.publish.saveNamedVersion')}
                                                    </DropdownMenuItem>
                                                )}
                                            </DropdownMenuContent>
                                        </DropdownMenu>
                                    </div>
                                )}
                                {showModeDropdown && onEditorModeChange && (
                                    <DropdownMenu>
                                        <DropdownMenuTrigger asChild>
                                            <Button
                                                type="button"
                                                size="sm"
                                                variant="outline"
                                                disabled={publishBusy}
                                                aria-label={t('docs.suggestions.modeGroup')}
                                                data-testid="doc-editor-mode-toggle"
                                                className="h-8 gap-1.5 px-2.5 text-xs"
                                            >
                                                {currentMode === 'suggesting' ? (
                                                    <MessageSquareDiff className="h-3.5 w-3.5 text-[var(--accent-fg)]" />
                                                ) : (
                                                    <Pencil className="h-3.5 w-3.5" />
                                                )}
                                                <span className="hidden sm:inline">
                                                    {currentMode === 'suggesting'
                                                        ? t('docs.suggestions.mode.suggesting')
                                                        : t('docs.suggestions.mode.editing')}
                                                </span>
                                                <ChevronDown className="h-3 w-3 text-[var(--text-muted)]" />
                                            </Button>
                                        </DropdownMenuTrigger>
                                        <DropdownMenuContent align="end" className="w-52">
                                            {canToggleEdit && (
                                                <DropdownMenuItem
                                                    onSelect={() => onEditorModeChange('editing')}
                                                    data-testid="doc-mode-editing"
                                                >
                                                    <Pencil className="h-3.5 w-3.5" />
                                                    <span className="flex-1">{t('docs.suggestions.mode.editing')}</span>
                                                    {currentMode === 'editing' && (
                                                        <Check className="h-3.5 w-3.5 text-[var(--accent-fg)]" />
                                                    )}
                                                </DropdownMenuItem>
                                            )}
                                            {canSuggestUnlocked && (
                                                <DropdownMenuItem
                                                    onSelect={() => onEditorModeChange('suggesting')}
                                                    data-testid="doc-mode-suggesting"
                                                >
                                                    <MessageSquareDiff className="h-3.5 w-3.5" />
                                                    <span className="flex-1">
                                                        {t('docs.suggestions.mode.suggesting')}
                                                    </span>
                                                    {currentMode === 'suggesting' && (
                                                        <Check className="h-3.5 w-3.5 text-[var(--accent-fg)]" />
                                                    )}
                                                </DropdownMenuItem>
                                            )}
                                            <DropdownMenuSeparator />
                                            <DropdownMenuItem
                                                onSelect={() => onEditorModeChange('viewing')}
                                                data-testid="doc-mode-viewing"
                                            >
                                                <Eye className="h-3.5 w-3.5" />
                                                <span className="flex-1">{t('docs.suggestions.mode.viewing')}</span>
                                            </DropdownMenuItem>
                                        </DropdownMenuContent>
                                    </DropdownMenu>
                                )}
                                <div className="contents max-sm:hidden">
                                    <IconAction label={t('docs.header.share')} onClick={onShare} testId="page-share">
                                        <Share2 className="h-4 w-4" />
                                    </IconAction>
                                </div>
                            </>
                        );
                    })()}
                    <div className="contents max-sm:hidden">
                        <IconAction
                            label={page.is_favorite ? t('docs.header.unfavorite') : t('docs.header.favorite')}
                            onClick={onToggleFavorite}
                            active={page.is_favorite}
                            testId="page-favorite-toggle"
                        >
                            <Star className={`h-4 w-4 ${page.is_favorite ? 'fill-amber-400 text-amber-400' : ''}`} />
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
                                                aria-label={
                                                    isWatching ? t('docs.header.watching') : t('docs.header.watch')
                                                }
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
                                                    <Bell
                                                        className={`h-4 w-4 ${isWatching ? 'fill-current/15' : ''}`}
                                                    />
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
                                <PopoverContent
                                    align="end"
                                    className="w-72 space-y-3 p-3"
                                    data-testid="page-watch-popover"
                                >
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
                                                    onCheckedChange={(checked) =>
                                                        onWatchChange(checked, watchIncludeSubpages)
                                                    }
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
                                                    <li
                                                        key={w.id}
                                                        className="flex items-center justify-between gap-2 text-xs"
                                                    >
                                                        <div className="flex min-w-0 items-center gap-1.5">
                                                            <Avatar className="h-5 w-5">
                                                                {w.user.avatar_url && (
                                                                    <AvatarImage
                                                                        src={w.user.avatar_url}
                                                                        alt={w.user.name}
                                                                    />
                                                                )}
                                                                <AvatarFallback className="bg-[var(--accent-primary)] text-[9px] font-semibold text-white">
                                                                    {getInitials(w.user.name)}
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
                    </div>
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
                        <DropdownMenuContent align="end" className="w-60">
                            <DropdownMenuItem
                                onSelect={onOpenComments}
                                className={cn(!floating && 'sm:hidden')}
                                data-testid="page-open-comments-mobile"
                            >
                                <MessageSquare className="h-3.5 w-3.5" />
                                <span className="flex-1">{t('docs.comments.title')}</span>
                                {commentCount > 0 && <span className="text-xs tabular-nums">{commentCount}</span>}
                            </DropdownMenuItem>
                            <DropdownMenuItem
                                onSelect={onTogglePane}
                                className={cn(!floating && 'sm:hidden')}
                                data-testid="page-pane-toggle-mobile"
                            >
                                <PanelRight className="h-3.5 w-3.5" />
                                <span>{paneOpen ? t('docs.pane.close') : t('docs.pane.open')}</span>
                            </DropdownMenuItem>
                            <DropdownMenuItem onSelect={onShare} className="sm:hidden" data-testid="page-share-mobile">
                                <Share2 className="h-3.5 w-3.5" />
                                <span>{t('docs.header.share')}</span>
                            </DropdownMenuItem>
                            <DropdownMenuItem onSelect={onToggleFavorite} className="sm:hidden">
                                <Star className="h-3.5 w-3.5" />
                                <span>
                                    {page.is_favorite ? t('docs.header.unfavorite') : t('docs.header.favorite')}
                                </span>
                            </DropdownMenuItem>
                            {onWatchChange && (
                                <DropdownMenuItem
                                    onSelect={() => onWatchChange(!isWatching, watchIncludeSubpages)}
                                    className="sm:hidden"
                                >
                                    <Bell className="h-3.5 w-3.5" />
                                    <span>{isWatching ? t('docs.header.watching') : t('docs.header.watch')}</span>
                                </DropdownMenuItem>
                            )}
                            <DropdownMenuSeparator className={cn(!floating && 'sm:hidden')} />
                            {onViewModeChange && (
                                <>
                                    <DropdownMenuItem
                                        onSelect={() => onViewModeChange('rich')}
                                        data-testid="view-mode-rich"
                                    >
                                        <Eye className="h-3.5 w-3.5" />
                                        <span>{t('docs.header.modeRich')}</span>
                                        {viewMode === 'rich' && (
                                            <Check className="ml-auto h-3.5 w-3.5 text-[var(--accent-fg)]" />
                                        )}
                                    </DropdownMenuItem>
                                    <DropdownMenuItem
                                        onSelect={() => onViewModeChange('source')}
                                        data-testid="view-mode-source"
                                    >
                                        <Code2 className="h-3.5 w-3.5" />
                                        <span>{t('docs.header.modeSource')}</span>
                                        {viewMode === 'source' && (
                                            <Check className="ml-auto h-3.5 w-3.5 text-[var(--accent-fg)]" />
                                        )}
                                    </DropdownMenuItem>
                                    <DropdownMenuItem
                                        onSelect={() => onViewModeChange('split')}
                                        data-testid="view-mode-split"
                                    >
                                        <Columns2 className="h-3.5 w-3.5" />
                                        <span>{t('docs.header.modeSplit')}</span>
                                        {viewMode === 'split' && (
                                            <Check className="ml-auto h-3.5 w-3.5 text-[var(--accent-fg)]" />
                                        )}
                                    </DropdownMenuItem>
                                    <DropdownMenuSeparator />
                                </>
                            )}
                            {onToggleFocusMode && (
                                <DropdownMenuItem onSelect={onToggleFocusMode} data-testid="page-menu-focus-mode">
                                    <Focus className="h-3.5 w-3.5" />
                                    {focusMode ? t('docs.header.exitFocusMode') : t('docs.header.focusMode')}
                                </DropdownMenuItem>
                            )}
                            {onToggleFullWidth && permissions.canEdit && (
                                <DropdownMenuItem onSelect={onToggleFullWidth} data-testid="page-toggle-full-width">
                                    {fullWidth ? (
                                        <Minimize2 className="h-3.5 w-3.5" />
                                    ) : (
                                        <Maximize2 className="h-3.5 w-3.5" />
                                    )}
                                    {fullWidth ? t('docs.header.standardWidth') : t('docs.header.fullWidth')}
                                </DropdownMenuItem>
                            )}
                            {((onOpenAiAssistant && !isGuest) ||
                                (onOpenApprovals && !isGuest) ||
                                onOpenChangeRequests) && (
                                <>
                                    <DropdownMenuSeparator />
                                    {onOpenAiAssistant && !isGuest && (
                                        <DropdownMenuItem
                                            onSelect={onOpenAiAssistant}
                                            data-testid="page-ai-assistant-trigger"
                                        >
                                            <Sparkles className="h-3.5 w-3.5 text-[var(--accent-fg)]" />
                                            {t('docs.ai.openButton')}
                                        </DropdownMenuItem>
                                    )}
                                    {onOpenApprovals && !isGuest && (
                                        <DropdownMenuItem onSelect={onOpenApprovals} data-testid="page-menu-approvals">
                                            <ShieldCheck className="h-3.5 w-3.5" />
                                            {t('docs.approvals.buttonLabel')}
                                        </DropdownMenuItem>
                                    )}
                                    {onOpenChangeRequests && (
                                        <DropdownMenuItem
                                            onSelect={onOpenChangeRequests}
                                            data-testid="page-menu-change-requests"
                                        >
                                            <GitPullRequest className="h-3.5 w-3.5" />
                                            <span>{t('docs.changeRequests.headerButton')}</span>
                                            {changeRequestCount > 0 && (
                                                <span className="ml-auto rounded-full bg-[var(--accent-subtle)] px-1.5 py-0.5 text-[10px] font-semibold text-[var(--accent-fg)] tabular-nums">
                                                    {changeRequestCount}
                                                </span>
                                            )}
                                        </DropdownMenuItem>
                                    )}
                                </>
                            )}
                            <DropdownMenuSeparator />
                            {onOpenSideBySide && (
                                <DropdownMenuItem onSelect={onOpenSideBySide} data-testid="page-side-by-side">
                                    <Columns2 className="h-3.5 w-3.5" />
                                    {t('docs.sidePane.action')}
                                </DropdownMenuItem>
                            )}
                            {onMeetingNotes && (
                                <DropdownMenuItem onSelect={onMeetingNotes} data-testid="page-meeting-notes">
                                    <NotebookPen className="h-3.5 w-3.5" />
                                    {t('docs.meeting.action')}
                                </DropdownMenuItem>
                            )}
                            {onIssueDrafts && (
                                <DropdownMenuItem onSelect={onIssueDrafts} data-testid="page-issue-drafts-open">
                                    <NotebookPen className="h-3.5 w-3.5" />
                                    {t('docs.issueDrafts.action')}
                                </DropdownMenuItem>
                            )}
                            <DropdownMenuItem onSelect={onCopyLink}>
                                <Copy className="h-3.5 w-3.5" />
                                {t('docs.share.copyLink')}
                            </DropdownMenuItem>
                            {onCopyMarkdown && (
                                <DropdownMenuItem onSelect={onCopyMarkdown} data-testid="page-copy-markdown">
                                    <FileCode2 className="h-3.5 w-3.5" />
                                    {t('docs.header.copyMarkdown')}
                                </DropdownMenuItem>
                            )}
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
                            {fileActions.length > 0 && <DropdownMenuSeparator />}
                            {fileActions
                                .filter((action) => canExport || !action.isExport)
                                .map(({ key, label, icon: Icon, disabled, onSelect }) => (
                                    <DropdownMenuItem
                                        key={key}
                                        disabled={disabled}
                                        onSelect={onSelect}
                                        data-testid={`page-file-${key}`}
                                    >
                                        <Icon className="h-3.5 w-3.5" />
                                        {label}
                                    </DropdownMenuItem>
                                ))}
                            {canExport && onExport && (
                                <DropdownMenuItem onSelect={onExport} data-testid="page-export">
                                    <Download className="h-3.5 w-3.5" />
                                    {t('docs.export.title')}
                                </DropdownMenuItem>
                            )}
                            {permissions.canManage && (
                                <>
                                    <DropdownMenuSeparator />
                                    <DropdownMenuItem onSelect={onToggleLock} data-testid="page-lock-toggle">
                                        {page.is_locked ? (
                                            <LockOpen className="h-3.5 w-3.5" />
                                        ) : (
                                            <Lock className="h-3.5 w-3.5" />
                                        )}
                                        {page.is_locked ? t('docs.header.unlock') : t('docs.header.lock')}
                                    </DropdownMenuItem>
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
        </div>
    );
}
