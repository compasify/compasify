import { Link, router, usePage } from '@inertiajs/react';
import { Check, ChevronDown, ChevronUp, ExternalLink, Maximize2, PanelRight, PanelsTopLeft } from 'lucide-react';
import {
    createContext,
    type MouseEvent,
    type ReactNode,
    useCallback,
    useContext,
    useEffect,
    useRef,
    useState,
} from 'react';
import { type IssueDetailAction, type IssueDetailData, IssueDetailView } from '@/components/issues/IssueDetailView';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogTitle } from '@/components/ui/dialog';
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuLabel,
    DropdownMenuSeparator,
    DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import { DEFAULT_ISSUE_MODE, type IssueOpenMode, useProjectPreferences } from '@/hooks/useProjectPreferences';
import { useTranslation } from '@/i18n';
import type { BoardIssueDto } from '@/types/board';

export interface SelectedIssueRef {
    id: number;
    fullUrl: string;
}

/** An issue opened from the address is known only by its key until its details load. */
export type OpenIssueRef = Omit<SelectedIssueRef, 'id'> & { id?: number };

export interface IssuePreviewRequest extends SelectedIssueRef {
    mode?: 'modal' | 'sidebar';
    action?: IssueDetailAction | null;
}

export function openIssuePreview(request: IssuePreviewRequest) {
    if (typeof window === 'undefined') return;
    window.dispatchEvent(new CustomEvent<IssuePreviewRequest>('compasify:open-issue-preview', { detail: request }));
}

const SELECTED_ISSUE_PARAM = 'selectedIssue';

export function selectedIssueFromUrl(url: string): OpenIssueRef | null {
    const key = new URL(url, 'http://project.local').searchParams.get(SELECTED_ISSUE_PARAM)?.toUpperCase();
    return key && /^[A-Z][A-Z0-9_]*-\d+$/.test(key) ? { fullUrl: `/browse/${key}` } : null;
}

/** Returns the page address with the open issue added or removed, keeping every other part. */
export function urlWithSelectedIssue(href: string, issue: OpenIssueRef | null): string {
    const url = new URL(href, 'http://project.local');
    const key = issue?.fullUrl.match(/\/browse\/([^/?#]+)/)?.[1] ?? null;
    if (url.searchParams.get(SELECTED_ISSUE_PARAM) !== key) {
        if (key) url.searchParams.set(SELECTED_ISSUE_PARAM, key);
        else url.searchParams.delete(SELECTED_ISSUE_PARAM);
    }
    return `${url.pathname}${url.search}${url.hash}`;
}

interface InertiaIssueShowResponse {
    component?: string;
    props?: Partial<IssueDetailData>;
}

function isEditableElement(node: EventTarget | null): boolean {
    if (typeof HTMLElement === 'undefined' || !(node instanceof HTMLElement)) return false;
    if (node.isContentEditable) return true;
    const tag = node.tagName;
    if (tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT') return true;
    return Boolean(node.closest('[contenteditable="true"], [role="textbox"], .ProseMirror'));
}

/**
 * Prevents the outer Issue Preview Dialog from closing on Escape while the user is
 * inside an inline editor, editable input, TipTap suggestion popup, or inline sub-view.
 */
export function shouldPreventIssueDialogEscape(
    event: { defaultPrevented: boolean; target: EventTarget | null },
    dialogRoot: ParentNode | null,
    activeElement: Element | null,
): boolean {
    if (event.defaultPrevented) return true;
    if (isEditableElement(event.target) || isEditableElement(activeElement)) return true;
    if (typeof document !== 'undefined' && document.querySelector('.tippy-box, [data-tippy-root]')) {
        return true;
    }
    if (dialogRoot?.querySelector('[data-inline-editing="true"]')) {
        return true;
    }
    return false;
}

export function extractIssueDetailData(payload: unknown): IssueDetailData | null {
    if (!payload || typeof payload !== 'object') return null;
    const response = payload as InertiaIssueShowResponse;
    if (response.component !== 'Issues/Show') return null;
    const props = response.props;
    if (!props || !props.issue || !props.permissions || !props.metadata) return null;
    return {
        issue: props.issue,
        subtasks: props.subtasks ?? [],
        epicChildren: props.epicChildren ?? [],
        comments: props.comments ?? [],
        activities: props.activities ?? [],
        attachments: props.attachments ?? [],
        links: props.links ?? [],
        webLinks: props.webLinks ?? [],
        worklogs: props.worklogs ?? [],
        watchers: props.watchers ?? [],
        voters: props.voters ?? [],
        devLinks: props.devLinks ?? [],
        confluenceLinks: props.confluenceLinks ?? [],
        confluenceInstances: props.confluenceInstances ?? [],
        gitlabMappings: props.gitlabMappings ?? [],
        devPipelines: props.devPipelines ?? [],
        devDeployments: props.devDeployments ?? [],
        pluginSlots: props.pluginSlots,
        isWatching: Boolean(props.isWatching),
        hasVoted: Boolean(props.hasVoted),
        permissions: props.permissions,
        metadata: props.metadata,
        availableTransitions: props.availableTransitions ?? [],
        linkedDocs: props.linkedDocs ?? [],
        designs: props.designs,
        checklistItems: props.checklistItems,
        aiEnabled: Boolean(props.aiEnabled),
        maxUploadBytes: props.maxUploadBytes,
    };
}

const IssuePreviewListContext = createContext<((items: readonly SelectedIssueRef[] | null) => void) | null>(null);

export function useRegisterIssuePreviewList(items: readonly SelectedIssueRef[]) {
    const register = useContext(IssuePreviewListContext);
    useEffect(() => {
        if (!register) return;
        register(items);
        return () => register(null);
    }, [register, items]);
}

function collectDomPreviewItems(container: HTMLElement | null): SelectedIssueRef[] {
    if (!container) return [];
    const seen = new Set<number>();
    const list: SelectedIssueRef[] = [];
    for (const el of container.querySelectorAll<HTMLAnchorElement>('a[data-issue-preview]')) {
        if (el.dataset.issuePreviewMode === 'modal') continue;
        const id = Number(el.dataset.issuePreview);
        if (!Number.isSafeInteger(id) || id <= 0 || seen.has(id)) continue;
        seen.add(id);
        list.push({ id, fullUrl: el.pathname });
    }
    return list;
}

const MODE_ICONS = {
    sidebar: PanelRight,
    modal: PanelsTopLeft,
    page: Maximize2,
} as const;

export function useIssueSelection(projectId: number) {
    const { preferences } = useProjectPreferences(projectId);
    const persistedMode = preferences.issueMode ?? DEFAULT_ISSUE_MODE;
    const { url } = usePage();
    const [selectedIssue, setSelected] = useState<OpenIssueRef | null>(() => selectedIssueFromUrl(url));
    const [initialAction, setInitialAction] = useState<IssueDetailAction | null>(null);
    const [modeOverride, setModeOverride] = useState<IssueOpenMode | null>(
        selectedIssue && persistedMode === 'page' ? 'modal' : null,
    );

    // Also runs when the page address changes: a reload that finishes after the
    // preview was closed would otherwise bring the old address back.
    useEffect(() => {
        const current = `${window.location.pathname}${window.location.search}${window.location.hash}`;
        const next = urlWithSelectedIssue(current, selectedIssue);
        if (next === current) return;
        router.replace({ url: next, preserveState: true, preserveScroll: true, preserveFlash: true });
    }, [selectedIssue, url]);

    useEffect(() => {
        if (modeOverride && modeOverride === persistedMode) setModeOverride(null);
    }, [modeOverride, persistedMode]);

    const mode = modeOverride ?? persistedMode;

    const setSelectedIssue = useCallback((issue: OpenIssueRef | null, action: IssueDetailAction | null = null) => {
        setInitialAction(action);
        setSelected(issue);
    }, []);

    /** An action needs the details on this page, so it opens a dialog even when issues open as pages. */
    function selectIssue(issue: Pick<BoardIssueDto, 'id' | 'key'>, action: IssueDetailAction | null = null) {
        if (persistedMode === 'page' && !action) router.visit(`/browse/${issue.key}`);
        else {
            setModeOverride(persistedMode === 'page' ? 'modal' : null);
            setSelectedIssue({ id: issue.id, fullUrl: `/browse/${issue.key}` }, action);
        }
    }

    return {
        mode,
        persistedMode,
        selectedIssue,
        initialAction,
        setSelectedIssue,
        selectIssue,
        setModeOverride,
    };
}

export function ProjectIssuePreview({
    projectId,
    className,
    children,
}: {
    projectId: number;
    className?: string;
    children: ReactNode;
}) {
    const { mode, persistedMode, selectedIssue, initialAction, setSelectedIssue, setModeOverride } =
        useIssueSelection(projectId);
    const [registeredItems, setRegisteredItems] = useState<readonly SelectedIssueRef[] | null>(null);
    const [domItems, setDomItems] = useState<readonly SelectedIssueRef[]>([]);
    const containerRef = useRef<HTMLDivElement | null>(null);

    useEffect(() => setDomItems(collectDomPreviewItems(containerRef.current)), []);

    useEffect(() => {
        if (typeof window === 'undefined') return;
        const onOpen = (event: Event) => {
            const detail = (event as CustomEvent<IssuePreviewRequest>).detail;
            if (!detail || !Number.isSafeInteger(detail.id) || detail.id <= 0) return;
            setDomItems(collectDomPreviewItems(containerRef.current));
            setModeOverride(detail.mode ?? (persistedMode === 'page' ? 'modal' : null));
            setSelectedIssue({ id: detail.id, fullUrl: detail.fullUrl }, detail.action);
        };
        window.addEventListener('compasify:open-issue-preview', onOpen);
        return () => window.removeEventListener('compasify:open-issue-preview', onOpen);
    }, [persistedMode, setModeOverride, setSelectedIssue]);

    function openPreview(event: MouseEvent<HTMLDivElement>) {
        if (
            event.defaultPrevented ||
            event.button !== 0 ||
            event.metaKey ||
            event.ctrlKey ||
            event.shiftKey ||
            event.altKey
        )
            return;
        if (!(event.target instanceof Element)) return;
        const link = event.target.closest<HTMLAnchorElement>('a[data-issue-preview]');
        if (!link || link.target || link.hasAttribute('download')) return;
        const forceModal = link.dataset.issuePreviewMode === 'modal';
        if (persistedMode === 'page' && !forceModal) return;
        const id = Number(link.dataset.issuePreview);
        if (!Number.isSafeInteger(id) || id <= 0) return;
        event.preventDefault();
        event.stopPropagation();
        setDomItems(collectDomPreviewItems(containerRef.current));
        setModeOverride(forceModal ? 'modal' : null);
        setSelectedIssue({ id, fullUrl: link.pathname });
    }

    const previewItems = registeredItems ?? domItems;

    return (
        <IssuePreviewListContext.Provider value={setRegisteredItems}>
            <div ref={containerRef} className={className ?? 'w-full'} onClickCapture={openPreview}>
                {children}
                {mode !== 'page' && selectedIssue && (
                    <IssuePreview
                        key={`${selectedIssue.fullUrl}:${initialAction ?? ''}`}
                        projectId={projectId}
                        issueId={selectedIssue.id}
                        fullUrl={selectedIssue.fullUrl}
                        mode={mode}
                        initialAction={initialAction}
                        items={previewItems}
                        onModeChange={(next) => {
                            if (next === 'page') {
                                setModeOverride(null);
                                setSelectedIssue(null);
                            } else {
                                setModeOverride(next);
                            }
                        }}
                        onClose={() => {
                            setModeOverride(null);
                            setSelectedIssue(null);
                        }}
                        onSelectIssue={(next) => setSelectedIssue(next)}
                    />
                )}
            </div>
        </IssuePreviewListContext.Provider>
    );
}

const MODAL_DIALOG_CLASS =
    'flex h-[min(92dvh,880px)] w-[calc(100vw-2rem)] max-w-[min(94vw,1240px)] flex-col overflow-hidden bg-[var(--bg-canvas)] p-0 shadow-2xl';
const SIDEBAR_DIALOG_CLASS =
    'top-0 right-0 left-auto flex h-dvh w-full max-w-none translate-x-0 translate-y-0 flex-col overflow-hidden rounded-none bg-[var(--bg-canvas)] p-0 shadow-2xl sm:w-[min(92vw,720px)]';

export function IssuePreview({
    projectId,
    issueId,
    fullUrl,
    mode,
    initialAction = null,
    items,
    onModeChange,
    onClose,
    onRefresh,
    onSelectIssue,
}: {
    projectId: number;
    issueId?: number;
    fullUrl: string;
    mode: 'sidebar' | 'modal';
    initialAction?: IssueDetailAction | null;
    items?: readonly SelectedIssueRef[];
    onModeChange?: (mode: IssueOpenMode) => void;
    onClose: () => void;
    onRefresh?: () => void;
    onSelectIssue?: (next: SelectedIssueRef) => void;
}) {
    const { t } = useTranslation();
    const { version } = usePage();
    const { preferences, save } = useProjectPreferences(projectId);
    const [pendingMode, setPendingMode] = useState<'sidebar' | 'modal' | null>(null);
    const [savingMode, setSavingMode] = useState(false);
    const [data, setData] = useState<IssueDetailData>();
    const [failed, setFailed] = useState(false);
    const [revision, setRevision] = useState(0);

    useEffect(() => {
        if (pendingMode && pendingMode === mode) setPendingMode(null);
    }, [mode, pendingMode]);

    const effectiveMode = pendingMode ?? mode;
    const savedMode = preferences.issueMode ?? DEFAULT_ISSUE_MODE;

    const handleSwitchMode = async (next: IssueOpenMode) => {
        if (savingMode) return;
        if (next === 'page') {
            onModeChange?.('page');
            onClose();
            if (savedMode !== 'page') void save({ issueMode: 'page' });
            router.visit(fullUrl);
            return;
        }
        const previousMode = effectiveMode;
        setPendingMode(next);
        onModeChange?.(next);
        if (savedMode === next) return;
        setSavingMode(true);
        const ok = await save({ issueMode: next });
        setSavingMode(false);
        if (!ok) {
            setPendingMode(null);
            onModeChange?.(previousMode);
        }
    };

    const currentId = issueId ?? data?.issue.id;
    const currentIndex = items && onSelectIssue ? items.findIndex((item) => item.id === currentId) : -1;
    const showNav = Boolean(items && items.length > 1 && currentIndex !== -1 && onSelectIssue);
    const prevItem = showNav && items && currentIndex > 0 ? items[currentIndex - 1] : null;
    const nextItem = showNav && items && currentIndex < items.length - 1 ? items[currentIndex + 1] : null;
    const navPosition = showNav && items ? ` (${currentIndex + 1}/${items.length})` : '';
    const prevLabel = `${t('issues.previousWorkItem')}${navPosition}`;
    const nextLabel = `${t('issues.nextWorkItem')}${navPosition}`;
    const ActiveModeIcon = MODE_ICONS[effectiveMode];

    const headerControls = (
        <div className="flex shrink-0 items-center gap-0.5" data-testid="issue-preview-controls">
            {showNav && (
                <>
                    <Button
                        type="button"
                        variant="ghost"
                        size="icon"
                        disabled={!prevItem}
                        onClick={() => prevItem && onSelectIssue?.(prevItem)}
                        aria-label={prevLabel}
                        title={prevLabel}
                        data-testid="issue-preview-prev-btn"
                        className="size-8 text-[var(--text-muted)] hover:text-[var(--text-primary)]"
                    >
                        <ChevronUp className="size-4" />
                    </Button>
                    <Button
                        type="button"
                        variant="ghost"
                        size="icon"
                        disabled={!nextItem}
                        onClick={() => nextItem && onSelectIssue?.(nextItem)}
                        aria-label={nextLabel}
                        title={nextLabel}
                        data-testid="issue-preview-next-btn"
                        className="size-8 text-[var(--text-muted)] hover:text-[var(--text-primary)]"
                    >
                        <ChevronDown className="size-4" />
                    </Button>
                </>
            )}
            <DropdownMenu>
                <DropdownMenuTrigger asChild>
                    <Button
                        type="button"
                        variant="ghost"
                        size="icon"
                        disabled={savingMode}
                        aria-label={t('issues.switchView')}
                        title={t('issues.switchView')}
                        data-testid="issue-preview-switch-view-btn"
                        className="size-8 text-[var(--text-muted)] hover:text-[var(--text-primary)]"
                    >
                        <ActiveModeIcon className="size-4" />
                    </Button>
                </DropdownMenuTrigger>
                <DropdownMenuContent align="end" className="w-48 text-xs" data-testid="issue-preview-switch-view-menu">
                    <DropdownMenuLabel className="text-[11px] font-semibold text-[var(--text-muted)]">
                        {t('issues.switchView')}
                    </DropdownMenuLabel>
                    {(['sidebar', 'modal', 'page'] as const).map((option) => {
                        const OptionIcon = MODE_ICONS[option];
                        const isActive = option === effectiveMode;
                        return (
                            <DropdownMenuItem
                                key={option}
                                data-testid={`issue-preview-mode-${option}`}
                                onSelect={() => void handleSwitchMode(option)}
                            >
                                <OptionIcon className="size-3.5 text-[var(--text-muted)]" />
                                <span className="flex-1">{t(`projectUi.${option}`)}</span>
                                {isActive && <Check className="size-3.5 text-[var(--accent-fg)]" />}
                            </DropdownMenuItem>
                        );
                    })}
                    <DropdownMenuSeparator />
                    <DropdownMenuItem asChild>
                        <a href={fullUrl} target="_blank" rel="noreferrer">
                            <ExternalLink className="size-3.5 text-[var(--text-muted)]" />
                            <span>{t('agile.board.openInNewTab')}</span>
                        </a>
                    </DropdownMenuItem>
                </DropdownMenuContent>
            </DropdownMenu>
        </div>
    );

    useEffect(() => {
        const controller = new AbortController();
        const { signal } = controller;
        async function load() {
            try {
                const headers: Record<string, string> = {
                    Accept: 'application/json',
                    'X-Inertia': 'true',
                    'X-Requested-With': 'XMLHttpRequest',
                };
                if (version) {
                    headers['X-Inertia-Version'] = version;
                }
                const response = await fetch(fullUrl, { headers, signal });
                if (!response.ok) {
                    if (!signal.aborted && [401, 403, 404, 410].includes(response.status)) setData(undefined);
                    throw new Error();
                }
                const detail = extractIssueDetailData(await response.json());
                if (!detail) throw new Error();
                if (!signal.aborted) {
                    setData(detail);
                    setFailed(false);
                }
            } catch {
                if (!signal.aborted) setFailed(true);
            }
        }
        void load();
        return () => controller.abort();
    }, [fullUrl, version, revision]);

    const dialogClass = effectiveMode === 'modal' ? MODAL_DIALOG_CLASS : SIDEBAR_DIALOG_CLASS;

    if (!data) {
        return (
            <Dialog open onOpenChange={(next) => !next && onClose()}>
                <DialogContent
                    data-testid="issue-slide-over"
                    data-mode={effectiveMode}
                    aria-describedby={undefined}
                    className={dialogClass}
                >
                    <DialogTitle className="sr-only">
                        {failed ? t('agile.board.requestFailed') : t('common.loading')}
                    </DialogTitle>
                    {failed ? (
                        <div className="flex h-full min-h-0 flex-col">
                            <div className="flex shrink-0 items-center justify-end border-b border-[var(--border-default)] bg-[var(--bg-surface)]/50 py-3 pr-14 pl-6">
                                {headerControls}
                            </div>
                            <div className="flex flex-1 flex-col items-center justify-center gap-3 p-8 text-center">
                                <p role="alert" className="text-sm font-medium text-[var(--text-primary)]">
                                    {t('agile.board.requestFailed')}
                                </p>
                                <Link
                                    href={fullUrl}
                                    onClick={onClose}
                                    className="text-sm text-[var(--accent-fg)] hover:underline"
                                >
                                    {t('search.navigator.openFullIssue')}
                                </Link>
                            </div>
                        </div>
                    ) : (
                        <div className="flex h-full min-h-0 flex-col" role="status" aria-label={t('common.loading')}>
                            <div className="flex shrink-0 items-center justify-between gap-2 border-b border-[var(--border-default)] bg-[var(--bg-surface)]/50 py-3 pr-14 pl-6">
                                <div className="h-4 w-40 animate-pulse rounded bg-[var(--bg-subtle)]" />
                                {headerControls}
                            </div>
                            <div
                                className={
                                    effectiveMode === 'modal'
                                        ? 'grid flex-1 gap-6 p-6 lg:grid-cols-[minmax(0,1.65fr)_minmax(330px,1fr)]'
                                        : 'flex-1 space-y-6 p-5'
                                }
                            >
                                <div className="space-y-4">
                                    <div className="h-7 w-3/4 animate-pulse rounded bg-[var(--bg-subtle)]" />
                                    <div className="h-28 w-full animate-pulse rounded bg-[var(--bg-subtle)]" />
                                    <div className="h-20 w-full animate-pulse rounded bg-[var(--bg-subtle)]" />
                                </div>
                                <div className="space-y-3">
                                    <div className="h-9 w-40 animate-pulse rounded bg-[var(--bg-subtle)]" />
                                    <div className="h-64 w-full animate-pulse rounded bg-[var(--bg-subtle)]" />
                                </div>
                            </div>
                        </div>
                    )}
                </DialogContent>
            </Dialog>
        );
    }

    return (
        <Dialog open onOpenChange={(next) => !next && onClose()}>
            <DialogContent
                data-testid="issue-slide-over"
                data-mode={effectiveMode}
                data-issue-preview-dialog=""
                aria-describedby={undefined}
                className={dialogClass}
                onEscapeKeyDown={(event) => {
                    const dialogRoot = event.currentTarget as HTMLElement | null;
                    const activeEl = typeof document !== 'undefined' ? document.activeElement : null;
                    const wasHandled = event.defaultPrevented;
                    if (shouldPreventIssueDialogEscape(event, dialogRoot, activeEl)) {
                        event.preventDefault();
                        if (!wasHandled && dialogRoot) {
                            const activeInline = dialogRoot.querySelector<HTMLElement>('[data-inline-editing="true"]');
                            const targetNode = event.target instanceof Node ? event.target : null;
                            if (activeInline && (!targetNode || !activeInline.contains(targetNode))) {
                                activeInline.dispatchEvent(
                                    new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true }),
                                );
                            }
                        }
                    }
                }}
            >
                <DialogTitle className="sr-only">
                    {data.issue.key} — {data.issue.summary}
                </DialogTitle>
                <IssueDetailView
                    key={`${data.issue.id}:${initialAction ?? ''}`}
                    {...data}
                    layout={effectiveMode}
                    initialAction={initialAction}
                    headerControls={headerControls}
                    refreshFailed={failed}
                    onClose={onClose}
                    onSelectIssue={onSelectIssue}
                    onMutated={(pageRefreshed) => {
                        setRevision((value) => value + 1);
                        if (!pageRefreshed) {
                            if (onRefresh) onRefresh();
                            else router.reload();
                        }
                    }}
                />
            </DialogContent>
        </Dialog>
    );
}
