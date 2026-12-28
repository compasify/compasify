import { Head, router, usePage } from '@inertiajs/react';
import { useEcho } from '@laravel/echo-react';
import type { Editor } from '@tiptap/react';
import {
    AlertTriangle,
    Archive,
    BadgeCheck,
    GitPullRequest,
    Lock,
    Newspaper,
    RefreshCw,
    ShieldAlert,
    ShieldCheck,
} from 'lucide-react';
import { lazy, Suspense, useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { toast } from 'sonner';
import { showUnsentDropped } from '@/components/docs/unsentDroppedToast';
import { AssetsTab } from '@/components/docs/AssetsTab';
import { ConvertSelectionToIssueModal, type ConvertedIssue } from '@/components/docs/ConvertSelectionToIssueModal';
import { DesignOpening } from '@/components/docs/DesignOpening';
import { DocsLayout } from '@/components/docs/DocsLayout';
import type { Plugin } from '@tiptap/pm/state';
import type { CollabConnectionStatus, YjsBridgeInstance } from '@/components/editor/collab/yjsBridge';
import {
    applySuggestionDecisionToDoc,
    type EditorCollabMode,
    extractSuggestionsFromDoc,
    type SuggestionSummary,
} from '@/components/editor/extensions/SuggestionMarks';
import { ChangeRequestPanel } from '@/components/docs/ChangeRequestPanel';
import { InlineDatabaseView } from '@/components/docs/InlineDatabaseView';
import { FolderView, SmartLinkView } from '@/components/docs/PageTypeViews';
import { SuggestionReviewBar } from '@/components/docs/SuggestionReviewBar';
import { DocumentInfoTab } from '@/components/docs/DocumentInfoTab';
import { ExportPageModal } from '@/components/docs/ExportPageModal';
import { MovePageModal } from '@/components/docs/MovePageModal';
import { OutlineTab } from '@/components/docs/OutlineTab';
import { PageApprovalPanel } from '@/components/docs/PageApprovalPanel';
import { PageCommentsDrawer, type PendingAnchor } from '@/components/docs/PageCommentsDrawer';
import { PageFloatingControls } from '@/components/docs/PageFloatingControls';
import { PageFooterBar } from '@/components/docs/PageFooterBar';
import { type PageFileAction, PageHeader } from '@/components/docs/PageHeader';
import { PageImportModal } from '@/components/docs/PageImportModal';
import { PageBannerTitle } from '@/components/docs/PageHeroBanner';
import type { SyncStatus } from '@/components/docs/PresenceSyncBar';
import { PANE_TABS, type PaneTab, RightNavigationPane } from '@/components/docs/RightNavigationPane';
import { SharePageModal } from '@/components/docs/SharePageModal';
import { SpaceSettingsModal } from '@/components/docs/SpaceSettingsModal';
import { SubmittedVersionDialog, type SubmittedView } from '@/components/docs/SubmittedVersionDialog';
import { EmptyPageStarters } from '@/components/docs/EmptyPageStarters';
import { useCreatePage } from '@/components/docs/useCreatePage';
import { VersionHistoryTab, type RestoredVersion } from '@/components/docs/VersionHistoryTab';
import { applyAiRewrite } from '@/components/editor/EditorAssistControls';
import { FreshnessBanner } from '@/components/docs/FreshnessBanner';
import { MeetingNotesDialog } from '@/components/docs/MeetingNotesDialog';
import { PageIssueDraftsDialog } from '@/components/docs/PageIssueDraftsDialog';
import { DocsSpreadsheet } from '@/components/docs/DocsSpreadsheet';
import { DocsWhiteboard } from '@/components/docs/DocsWhiteboard';
import { SidePagePane } from '@/components/docs/SidePagePane';
import { DocumentEditor, type DocumentEditorSelection } from '@/components/editor/DocumentEditor';
import { DocEditorContext } from '@/components/editor/extensions/DocEditorContext';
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
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Skeleton } from '@/components/ui/skeleton';
import { Switch } from '@/components/ui/switch';
import { Textarea } from '@/components/ui/textarea';
import { useTranslation } from '@/i18n';
import { docsAnalyticsUrl, docsSpaceUrl, docsRequest, extractHeadings, isGuestUser, isUntitled } from '@/lib/docsApi';
import { keepIfEqual } from '@/lib/keepIfEqual';
import { markdownToTipTap, normalizeDocContent, tipTapToMarkdown } from '@/lib/markdownAst';
import type { SharedPageProps } from '@/types/auth';
import {
    DOCS_COMMAND_ACTIONS_EVENT,
    type DocEditorViewMode,
    type DocHeading,
    type DocIssuePreview,
    type DocsCommandAction,
    type DocsShowPayload,
    type PageApprovalsResponse,
    type PageBannerStatus,
    type PageCommentChangedPayload,
    type PageCommentDto,
    type PageContentSyncedPayload,
    type PageContentType,
    type PageDto,
    type PageMetadataUpdatedPayload,
    type PageProperties,
    type PageTemplateDto,
    type PageTitleAlign,
    type PageVersionSummary,
    type PageWatcherItem,
    type PageWidthMode,
    type SaveContentChangeRequestRequired,
    type SaveContentConflict,
    type SaveContentOk,
    type TipTapDoc,
    type PublishDraft,
} from '@/types/docs';
import { shortcutLabel } from '@/lib/utils';

const DocsDesign = lazy(() => import('@/components/docs/DocsDesign').then((m) => ({ default: m.DocsDesign })));
const MarkdownSourceEditor = lazy(() => import('@/components/editor/MarkdownSourceEditor'));
const DocsAiAssistantDrawer = lazy(() =>
    import('@/components/docs/DocsAiAssistantDrawer').then((m) => ({ default: m.DocsAiAssistantDrawer })),
);

/** Pages whose content fills the space below the header and scrolls by itself. */
const DocsInterface = lazy(() => import('@/components/docs/DocsInterface').then((m) => ({ default: m.DocsInterface })));
const FULL_PAGE_TYPES: PageContentType[] = ['whiteboard', 'spreadsheet', 'design', 'interface', 'presentation'];

const AUTOSAVE_DELAY = 800;
const SUGGEST_DELAY = 900;
const OFFLINE_RETRY_DELAY = 5000;
const OUTLINE_REFRESH_DELAY = 300;
/** Realtime edits are sent several times a second; the page reports them once this long passes without one. */
const COLLAB_SETTLE_DELAY = 1000;

type BlockedState = { kind: 'locked' | 'denied' | 'validation' | 'error'; message?: string | null };

/** The view of a table page is kept in the address, so a reload or a shared link opens the same one. */
function shownDatabaseView(): number | null {
    if (typeof window === 'undefined') return null;
    return Number(new URLSearchParams(window.location.search).get('view')) || null;
}

function showDatabaseView(id: number) {
    const url = new URL(window.location.href);
    url.searchParams.set('view', String(id));
    window.history.replaceState(window.history.state, '', url);
}

function newAnchorId(): string {
    if (typeof crypto !== 'undefined' && 'randomUUID' in crypto) return crypto.randomUUID();
    return `a-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 10)}`;
}

function readPaneTab(): PaneTab | null {
    if (typeof window === 'undefined') return null;
    const raw = new URL(window.location.href).searchParams.get('paneTab');
    return PANE_TABS.includes(raw as PaneTab) ? (raw as PaneTab) : null;
}

function writePaneTab(tab: PaneTab | null) {
    if (typeof window === 'undefined') return;
    const url = new URL(window.location.href);
    if (tab) url.searchParams.set('paneTab', tab);
    else url.searchParams.delete('paneTab');
    window.history.replaceState(window.history.state, '', url.toString());
}

export default function DocsShow({ docs }: { docs: DocsShowPayload }) {
    return <DocsShowPage key={docs.page.id} docs={docs} />;
}

function DocsShowPage({ docs }: { docs: DocsShowPayload }) {
    const { t, locale } = useTranslation();
    const { props } = usePage<SharedPageProps>();
    const currentUserId = props.auth?.user?.id ?? null;
    const isGuest = isGuestUser(props.auth);
    const permissions = docs.permissions;
    const space = docs.space;
    const indexUrl = docsSpaceUrl(space);
    const { createPage } = useCreatePage(space);
    const createPageRef = useRef(createPage);
    createPageRef.current = createPage;

    const [page, setPage] = useState<PageDto>(() => ({
        ...docs.page,
        properties: docs.page.properties ?? docs.properties ?? null,
    }));
    const [tree, setTree] = useState(docs.tree);
    const [title, setTitle] = useState(docs.page.title);
    const [viewMode, setViewMode] = useState<DocEditorViewMode>('rich');
    const [sourceMarkdown, setSourceMarkdown] = useState('');
    const [focusMode, setFocusMode] = useState(false);
    const [importOpen, setImportOpen] = useState(false);
    const [fileActions, setFileActions] = useState<PageFileAction[]>([]);
    const [syncStatus, setSyncStatus] = useState<SyncStatus>('idle');
    const [blocked, setBlocked] = useState<BlockedState | null>(null);
    const [conflict, setConflict] = useState<SaveContentConflict | null>(null);
    const [remoteNewer, setRemoteNewer] = useState<PageContentSyncedPayload | null>(null);
    const [issuePreviews, setIssuePreviews] = useState<Record<string, DocIssuePreview>>(docs.issuePreviews ?? {});
    const [links, setLinks] = useState(docs.links);
    const updateLinks = useCallback((next: DocsShowPayload['links'] | null) => {
        setLinks(next ?? { issues: [], backlinks: [], forward_links: [] });
        if (next) {
            setIssuePreviews((previous) => ({
                ...previous,
                ...Object.fromEntries(next.issues.map((issue) => [issue.key, issue])),
            }));
        }
    }, []);
    const [stats, setStats] = useState(docs.stats);
    const [headings, setHeadings] = useState<DocHeading[]>(docs.headings);
    const [assets, setAssets] = useState(docs.assets);
    const [versions, setVersions] = useState(docs.versions);
    const [comments, setComments] = useState<PageCommentDto[]>(docs.comments);
    const [shares, setShares] = useState(docs.shares);
    const [watchers, setWatchers] = useState<PageWatcherItem[]>(docs.watchers ?? []);
    const [muted, setMuted] = useState<boolean>(Boolean(docs.muted));
    const [watchBusy, setWatchBusy] = useState(false);
    const [orgLabels, setOrgLabels] = useState(docs.orgLabels);

    const [paneTab, setPaneTabState] = useState<PaneTab>(
        FULL_PAGE_TYPES.includes(docs.page.content_type ?? 'page') ? 'info' : 'outline',
    );
    const [paneOpen, setPaneOpen] = useState(Boolean(docs.page.view_props?.show_outline));
    const [commentsOpen, setCommentsOpen] = useState(false);
    const [pendingAnchor, setPendingAnchor] = useState<PendingAnchor | null>(null);
    /** The comment to show on an interface design. */
    const [locatedPin, setLocatedPin] = useState<{ anchorId: string } | null>(null);
    const [activeAnchorId, setActiveAnchorId] = useState<string | null>(null);
    const [shareOpen, setShareOpen] = useState(false);
    const [approvalsOpen, setApprovalsOpen] = useState(false);
    const [approval, setApproval] = useState(docs.approval ?? null);
    const [publishDraft, setPublishDraft] = useState<PublishDraft | null>(null);
    const [approvedView, setApprovedView] = useState<SubmittedView | null>(null);
    const [changeRequestsOpen, setChangeRequestsOpen] = useState(false);
    const [aiDrawerOpen, setAiDrawerOpen] = useState(false);
    const [changeRequestCount, setChangeRequestCount] = useState<number>(docs.changeRequestCount ?? 0);
    const [collabStatus, setCollabStatus] = useState<CollabConnectionStatus>('disconnected');
    const [collabUnsent, setCollabUnsent] = useState(false);
    const [titleUnsent, setTitleUnsent] = useState(false);
    const [collabPlugins, setCollabPlugins] = useState<Plugin[] | null>(null);
    const [suggestions, setSuggestions] = useState<SuggestionSummary[]>(() =>
        extractSuggestionsFromDoc(docs.page.content_json),
    );
    const titleDirtyRef = useRef(false);
    const suggestDirtyRef = useRef(false);
    const collabBridgeRef = useRef<YjsBridgeInstance | null>(null);
    const [docsSettingsOpen, setDocsSettingsOpen] = useState(false);
    const [moveOpen, setMoveOpen] = useState(false);
    const [duplicateOpen, setDuplicateOpen] = useState(false);
    const [duplicateTitle, setDuplicateTitle] = useState('');
    const [duplicateSubpages, setDuplicateSubpages] = useState(false);
    const [duplicating, setDuplicating] = useState(false);
    const [exportOpen, setExportOpen] = useState(false);
    const [deleteOpen, setDeleteOpen] = useState(false);
    const [templateOpen, setTemplateOpen] = useState(false);
    const [templateForm, setTemplateForm] = useState({ name: '', description: '', category: '' });
    const [publishBusy, setPublishBusy] = useState(false);
    const [namedVersionOpen, setNamedVersionOpen] = useState(false);
    const [namedVersionForm, setNamedVersionForm] = useState({ name: '', note: '', notifyWatchers: true });
    const [convertSelection, setConvertSelection] = useState<DocumentEditorSelection | null>(null);
    const [toolbarHost, setToolbarHost] = useState<HTMLDivElement | null>(null);
    const [toolbarPinned, setToolbarPinned] = useState<boolean>(() => {
        if (typeof window === 'undefined') return true;
        try {
            return window.localStorage.getItem('compasify.docs.toolbarPinned') !== 'false';
        } catch {
            return true;
        }
    });
    const toggleToolbarPin = useCallback(() => {
        setToolbarPinned((prev) => {
            const next = !prev;
            try {
                window.localStorage.setItem('compasify.docs.toolbarPinned', String(next));
            } catch {
                // Storage may be disabled in private browsing.
            }
            return next;
        });
    }, []);

    const editorRef = useRef<Editor | null>(null);
    const versionRef = useRef(docs.page.content_version);
    const titleRef = useRef(docs.page.title);
    const dirtyRef = useRef(false);
    const savingRef = useRef(false);
    const pendingRef = useRef(false);
    const timerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
    const retryRef = useRef<ReturnType<typeof setTimeout> | null>(null);
    const sourceSyncTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
    const sourcePendingSyncRef = useRef(false);
    const latestSourceRef = useRef('');
    const viewModeRef = useRef<DocEditorViewMode>('rich');
    viewModeRef.current = viewMode;

    const requireChangeRequests = Boolean(docs.requireChangeRequests || space.settings?.require_change_requests);
    const canEdit = permissions.canEdit && !page.is_locked && !page.archived_at && blocked?.kind !== 'denied';
    const effectiveCanEdit = canEdit && !requireChangeRequests;
    const canSuggest =
        Boolean(permissions.canSuggest) && !page.is_locked && !page.archived_at && !requireChangeRequests;
    const contentType = page.content_type ?? 'page';
    const isRichDoc = contentType === 'page' || contentType === 'blog_post';
    const defaultOpenMode = space.settings?.default_open_mode === 'edit' ? 'edit' : 'view';

    const hasEditQueryParam = () => {
        if (typeof window === 'undefined') return false;
        return new URL(window.location.href).searchParams.get('edit') === '1';
    };

    const syncEditQueryParam = (editing: boolean) => {
        if (typeof window === 'undefined') return;
        const url = new URL(window.location.href);
        if (editing) url.searchParams.set('edit', '1');
        else url.searchParams.delete('edit');
        window.history.replaceState(window.history.state, '', url.toString());
    };

    const computeInitialEditorMode = (): EditorCollabMode => {
        if (!effectiveCanEdit) return canSuggest ? 'suggesting' : 'viewing';
        if (!isRichDoc) return 'editing';
        if (hasEditQueryParam() || defaultOpenMode === 'edit') return 'editing';
        return 'viewing';
    };

    const [editorMode, setEditorMode] = useState<EditorCollabMode>(computeInitialEditorMode);
    const editorModeRef = useRef<EditorCollabMode>(editorMode);
    editorModeRef.current = editorMode;
    const canEditRef = useRef(effectiveCanEdit);
    canEditRef.current = effectiveCanEdit;
    const pageWidth: PageWidthMode =
        page.view_props?.page_width === 'narrow' ||
        page.view_props?.page_width === 'wide' ||
        page.view_props?.page_width === 'max'
            ? page.view_props.page_width
            : // New pages are stored narrow; a data table starts wide until someone picks a width.
              page.view_props?.full_width === false && contentType !== 'database'
              ? 'narrow'
              : 'max';
    const fullWidth = pageWidth === 'max';
    const titleAlign: PageTitleAlign = page.view_props?.title_align === 'center' ? 'center' : 'left';
    const bannerStatus: PageBannerStatus | null = page.view_props?.banner_status ?? null;
    const compactDensity = Boolean(page.view_props?.compact_density);
    const effectiveEditable = isRichDoc
        ? (effectiveCanEdit && editorMode !== 'viewing') || (canSuggest && editorMode === 'suggesting')
        : effectiveCanEdit;
    const isEditing = isRichDoc ? editorMode !== 'viewing' : effectiveCanEdit;

    const [meetingOpen, setMeetingOpen] = useState(false);
    const [issueDraftsOpen, setIssueDraftsOpen] = useState(false);

    // A second page read beside this one; the address keeps it across reloads.
    const [sidePane, setSidePane] = useState<{ pageId: number | null } | null>(() => {
        const id = Number(typeof window === 'undefined' ? 0 : new URLSearchParams(window.location.search).get('side'));
        return id > 0 ? { pageId: id } : null;
    });
    useEffect(() => {
        const url = new URL(window.location.href);
        if (sidePane?.pageId) url.searchParams.set('side', String(sidePane.pageId));
        else url.searchParams.delete('side');
        window.history.replaceState(window.history.state, '', url);
    }, [sidePane]);

    // Below 1440px a side pane and the main navigation leave too little room to write.
    useEffect(() => {
        if ((!paneOpen && !sidePane) || focusMode) return;
        document.body.dataset.docsPane = 'open';
        return () => {
            delete document.body.dataset.docsPane;
        };
    }, [paneOpen, sidePane, focusMode]);

    useEffect(() => {
        if (!effectiveCanEdit) {
            setEditorMode(canSuggest ? 'suggesting' : 'viewing');
            return;
        }
        if (!isRichDoc) {
            setEditorMode('editing');
            return;
        }
        setEditorMode(hasEditQueryParam() || defaultOpenMode === 'edit' ? 'editing' : 'viewing');
        // Reset open mode when switching between pages or changing space open mode
    }, [docs.page.id, defaultOpenMode, isRichDoc, effectiveCanEdit, canSuggest]);

    useEffect(() => {
        setPage((prev) => ({
            ...docs.page,
            properties: docs.page.properties ?? docs.properties ?? prev.properties ?? null,
            content_json: prev.content_json,
        }));
        setTree(docs.tree);
        setShares(docs.shares);
        setWatchers(docs.watchers ?? []);
        setMuted(Boolean(docs.muted));
        setOrgLabels(docs.orgLabels);
        setChangeRequestCount(docs.changeRequestCount ?? 0);
    }, [
        docs.page,
        docs.properties,
        docs.tree,
        docs.shares,
        docs.watchers,
        docs.muted,
        docs.orgLabels,
        docs.changeRequestCount,
    ]);

    useEffect(() => {
        setApproval(docs.approval ?? null);
    }, [docs.approval]);

    // Live editing only reports a new content version, so ask what the edit did to the approval,
    // until the answer can no longer change.
    const approvalVersionRef = useRef(docs.page.content_version);
    const editCanChangeApproval =
        (page.approval_status === 'approved' && !page.edited_after_approval) ||
        (page.approval_status === 'in_review' && !approval?.has_newer_changes);
    useEffect(() => {
        if (page.content_version === approvalVersionRef.current) return;
        approvalVersionRef.current = page.content_version;
        if (!editCanChangeApproval) return;
        const version = page.content_version;
        void docsRequest<PageApprovalsResponse>('GET', `/docs/${page.id}/approvals`).then((res) => {
            if (!res.ok || !res.data || approvalVersionRef.current !== version) return;
            const { approval_status, edited_after_approval, active } = res.data;
            setPage((prev) => ({ ...prev, approval_status, edited_after_approval }));
            setApproval(active);
        });
    }, [editCanChangeApproval, page.content_version, page.id]);

    const awaitsMyReview = Boolean(
        approval?.outcome === 'pending' &&
        approval.can_decide &&
        approval.reviewers.some((row) => row.user_id === currentUserId && row.decision === 'pending'),
    );

    useEffect(() => {
        if (docs.page.content_version === versionRef.current) {
            setLinks(docs.links);
            setIssuePreviews(docs.issuePreviews);
        }
    }, [docs.issuePreviews, docs.links, docs.page.content_version]);

    useEffect(() => {
        const fromUrl = readPaneTab();
        if (fromUrl) {
            setPaneTabState(fromUrl);
            setPaneOpen(true);
        }
    }, []);

    const setPaneTab = (tab: PaneTab) => {
        setPaneTabState(tab);
        setPaneOpen(true);
        writePaneTab(tab);
    };

    const togglePane = () => {
        setPaneOpen((open) => {
            writePaneTab(open ? null : paneTab);
            return !open;
        });
    };

    // ---------- Autosave ----------
    const flushRef = useRef<(expectedOverride?: number) => Promise<void>>(async () => {});

    const refreshLinks = useCallback(
        async (version: number) => {
            const res = await docsRequest<
                PageDto & {
                    links?: DocsShowPayload['links'];
                    issuePreviews?: Record<string, DocIssuePreview>;
                }
            >('GET', `/docs/${page.id}`);
            if (res.ok && res.data?.links && res.data.content_version === version && versionRef.current === version) {
                updateLinks(res.data.links);
                if (res.data.issuePreviews) setIssuePreviews(res.data.issuePreviews);
            }
        },
        [page.id, updateLinks],
    );

    const schedule = useCallback(() => {
        if (timerRef.current) clearTimeout(timerRef.current);
        setSyncStatus('saving');
        timerRef.current = setTimeout(() => void flushRef.current(), AUTOSAVE_DELAY);
    }, []);

    flushRef.current = async (expectedOverride?: number) => {
        if (timerRef.current) {
            clearTimeout(timerRef.current);
            timerRef.current = null;
        }
        if (retryRef.current) {
            clearTimeout(retryRef.current);
            retryRef.current = null;
        }
        const ed = editorRef.current;
        if (!ed || !canEditRef.current) return;
        if (sourcePendingSyncRef.current) {
            if (sourceSyncTimerRef.current) {
                clearTimeout(sourceSyncTimerRef.current);
                sourceSyncTimerRef.current = null;
            }
            const converted = normalizeDocContent(markdownToTipTap(latestSourceRef.current));
            ed.commands.setContent(converted, { emitUpdate: false });
            setHeadings(extractHeadings(converted));
            sourcePendingSyncRef.current = false;
        }
        if (savingRef.current) {
            pendingRef.current = true;
            return;
        }
        if (typeof navigator !== 'undefined' && navigator.onLine === false) {
            setSyncStatus('offline');
            return;
        }

        savingRef.current = true;
        pendingRef.current = false;
        setSyncStatus('saving');
        const doc = ed.getJSON() as TipTapDoc;
        const snapshot = JSON.stringify(doc);
        const sentTitle = titleRef.current;
        const res = await docsRequest<SaveContentOk | SaveContentConflict | SaveContentChangeRequestRequired>(
            'PATCH',
            `/docs/${page.id}/content`,
            {
                title: sentTitle,
                content_json: doc,
                expected_version: expectedOverride ?? versionRef.current,
            },
        );
        savingRef.current = false;

        if (res.networkError) {
            setSyncStatus('offline');
            retryRef.current = setTimeout(() => void flushRef.current(), OFFLINE_RETRY_DELAY);
            return;
        }
        if (
            res.status === 409 &&
            res.data &&
            'change_request_required' in res.data &&
            res.data.change_request_required
        ) {
            dirtyRef.current = false;
            setBlocked({ kind: 'denied', message: res.data.message });
            setSyncStatus('blocked');
            setChangeRequestsOpen(true);
            return;
        }
        if (res.status === 409 && res.data && 'conflict' in res.data && res.data.conflict) {
            setConflict(res.data as SaveContentConflict);
            setSyncStatus('conflict');
            return;
        }
        if (!res.ok || !res.data) {
            if (res.status === 403) setBlocked({ kind: page.is_locked || page.archived_at ? 'locked' : 'denied' });
            else if (res.status === 404) setBlocked({ kind: 'denied' });
            else if (res.status === 422) setBlocked({ kind: 'validation', message: res.message });
            else setBlocked({ kind: 'error', message: res.message });
            setSyncStatus('blocked');
            return;
        }

        const saved = res.data as SaveContentOk;
        if (saved.content_version < versionRef.current) return;
        versionRef.current = saved.content_version;
        setStats(saved.stats);
        updateLinks(saved.links ?? null);
        if (!saved.links) void refreshLinks(saved.content_version);
        setPage((prev) => ({
            ...prev,
            title: saved.title,
            updated_at: saved.updated_at,
            content_version: saved.content_version,
            ...(saved.edited_after_approval !== undefined
                ? { edited_after_approval: saved.edited_after_approval }
                : {}),
            ...(saved.approval_status !== undefined ? { approval_status: saved.approval_status } : {}),
        }));
        setTree((prev) => prev.map((item) => (item.id === page.id ? { ...item, title: saved.title } : item)));

        const unchanged = JSON.stringify(editorRef.current?.getJSON()) === snapshot && titleRef.current === sentTitle;
        if (unchanged && !pendingRef.current) {
            dirtyRef.current = false;
            setSyncStatus('saved');
        } else {
            schedule();
        }
    };

    useEffect(() => {
        const onOnline = () => {
            if (dirtyRef.current) void flushRef.current();
        };
        const onOffline = () => {
            if (dirtyRef.current) setSyncStatus('offline');
        };
        const onBeforeUnload = (e: BeforeUnloadEvent) => {
            if (
                dirtyRef.current ||
                titleDirtyRef.current ||
                suggestDirtyRef.current ||
                collabBridgeRef.current?.hasUnsent()
            ) {
                e.preventDefault();
            }
        };
        window.addEventListener('online', onOnline);
        window.addEventListener('offline', onOffline);
        window.addEventListener('beforeunload', onBeforeUnload);
        return () => {
            window.removeEventListener('online', onOnline);
            window.removeEventListener('offline', onOffline);
            window.removeEventListener('beforeunload', onBeforeUnload);
            if (timerRef.current) clearTimeout(timerRef.current);
            if (retryRef.current) clearTimeout(retryRef.current);
            if (sourceSyncTimerRef.current) clearTimeout(sourceSyncTimerRef.current);
            if (dirtyRef.current && canEditRef.current) void flushRef.current();
        };
    }, []);

    const syncSourceToEditor = useCallback((markdown: string) => {
        const converted = normalizeDocContent(markdownToTipTap(markdown));
        const ed = editorRef.current;
        if (ed) {
            ed.commands.setContent(converted, { emitUpdate: false });
        }
        setHeadings(extractHeadings(converted));
        sourcePendingSyncRef.current = false;
    }, []);

    const flushPendingSourceSync = useCallback(() => {
        if (!sourcePendingSyncRef.current) return;
        if (sourceSyncTimerRef.current) {
            clearTimeout(sourceSyncTimerRef.current);
            sourceSyncTimerRef.current = null;
        }
        syncSourceToEditor(latestSourceRef.current);
    }, [syncSourceToEditor]);

    /** Saves source edits before the realtime bridge reloads the page from the server. */
    const saveSourceEdits = useCallback(async (): Promise<boolean> => {
        flushPendingSourceSync();
        if (!canEditRef.current) return true;
        for (let attempt = 0; attempt < 3 && dirtyRef.current; attempt++) {
            while (savingRef.current) await new Promise((resolve) => setTimeout(resolve, 50));
            if (dirtyRef.current) await flushRef.current();
        }
        if (dirtyRef.current) toast.error(t('docs.sync.needsSave'));
        return !dirtyRef.current;
    }, [flushPendingSourceSync, t]);

    const handleViewModeChange = useCallback(
        async (nextMode: DocEditorViewMode) => {
            if (nextMode === viewModeRef.current) return;
            if (viewModeRef.current === 'rich') {
                // Leaving rich mode closes the realtime bridge, so the server must have every edit first.
                const bridge = collabBridgeRef.current;
                await bridge?.flushNow();
                if (bridge?.hasUnsent()) {
                    toast.error(t('docs.sync.needsSave'));
                    return;
                }
                const currentDoc = (editorRef.current?.getJSON() as TipTapDoc | undefined) ?? page.content_json;
                const md = tipTapToMarkdown(currentDoc);
                latestSourceRef.current = md;
                sourcePendingSyncRef.current = false;
                setSourceMarkdown(md);
            } else if (nextMode === 'rich') {
                if (!(await saveSourceEdits())) return;
            } else {
                flushPendingSourceSync();
            }
            if (nextMode !== 'rich' && isRichDoc && canEditRef.current && editorModeRef.current === 'viewing') {
                setEditorMode('editing');
                syncEditQueryParam(true);
            }
            setViewMode(nextMode);
        },
        [flushPendingSourceSync, isRichDoc, page.content_json, saveSourceEdits, t],
    );

    const handleSourceChange = useCallback(
        (nextMd: string) => {
            setSourceMarkdown(nextMd);
            latestSourceRef.current = nextMd;
            if (!canEditRef.current) return;
            sourcePendingSyncRef.current = true;
            dirtyRef.current = true;
            if (sourceSyncTimerRef.current) clearTimeout(sourceSyncTimerRef.current);
            sourceSyncTimerRef.current = setTimeout(() => {
                syncSourceToEditor(nextMd);
                schedule();
            }, 180);
        },
        [schedule, syncSourceToEditor],
    );

    // Drafts the edits as suggestions, so the owner accepts or rejects each one.
    const updateWithAi = async (changes: string) => {
        const editor = editorRef.current;
        const user = props.auth?.user;
        if (!editor || !user) return;
        setEditorMode('editing');
        await applyAiRewrite({
            editor,
            t,
            action: 'reflect_changes',
            changes,
            contextTitle: docs.page.title,
            spaceId: page.space_id ?? undefined,
            suggestAs: { id: user.id, name: user.name },
        });
    };

    const handleCopyMarkdown = useCallback(async () => {
        flushPendingSourceSync();
        const currentDoc = (editorRef.current?.getJSON() as TipTapDoc | undefined) ?? page.content_json;
        const md = tipTapToMarkdown(currentDoc, { clean: true });
        try {
            await navigator.clipboard.writeText(md);
            toast.success(t('docs.header.copiedMarkdown'));
        } catch {
            toast.error(t('docs.editor.copyFailed'));
        }
    }, [flushPendingSourceSync, page.content_json, t]);

    const suggestTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
    const sendSuggestionRef = useRef<() => Promise<void>>(async () => {});
    const suggestSendingRef = useRef(false);
    const titleTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);

    const scheduleSuggestion = useCallback((delay: number) => {
        if (suggestTimerRef.current) clearTimeout(suggestTimerRef.current);
        suggestTimerRef.current = setTimeout(() => {
            suggestTimerRef.current = null;
            void sendSuggestionRef.current();
        }, delay);
    }, []);

    sendSuggestionRef.current = async () => {
        if (suggestSendingRef.current) return;
        suggestSendingRef.current = true;
        try {
            for (let attempt = 0; attempt < 4 && suggestDirtyRef.current; attempt++) {
                const bridge = collabBridgeRef.current;
                const doc = editorRef.current?.getJSON();
                if (!bridge || !doc) return;
                const sent = bridge.captureSent();
                suggestDirtyRef.current = false;
                setSyncStatus('saving');
                const res = await docsRequest<{ content_version?: number; conflict?: boolean }>(
                    'POST',
                    `/docs/${page.id}/suggestions/propose`,
                    { expected_version: versionRef.current, proposed_content_json: doc },
                );
                if (res.ok) {
                    if (res.data?.content_version) versionRef.current = res.data.content_version;
                    await bridge.acknowledgeSent(sent);
                    setSyncStatus(suggestDirtyRef.current ? 'saving' : 'saved');
                    continue;
                }
                if (res.status === 409 && res.data?.conflict) {
                    // Someone saved first: load their version under this suggestion and send it again.
                    suggestDirtyRef.current = true;
                    await bridge.resync();
                    continue;
                }
                if (res.networkError || res.status >= 500) {
                    suggestDirtyRef.current = true;
                    setSyncStatus('offline');
                    return;
                }
                setSyncStatus('blocked');
                toast.error(res.message ?? t('docs.sync.suggestionRefused'));
                return;
            }
        } finally {
            suggestSendingRef.current = false;
            if (suggestDirtyRef.current && collabBridgeRef.current && !suggestTimerRef.current) {
                scheduleSuggestion(OFFLINE_RETRY_DELAY);
            }
        }
    };

    const outlineTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);

    const refreshOutline = useCallback((doc: TipTapDoc) => {
        const nextHeadings = extractHeadings(doc);
        const nextSuggestions = extractSuggestionsFromDoc(doc);
        setHeadings((prev) => keepIfEqual(prev, nextHeadings));
        setSuggestions((prev) => keepIfEqual(prev, nextSuggestions));
    }, []);

    const handleEditorChange = useCallback(
        (editor: Editor) => {
            // Reading the whole document on every keystroke would hold up the letters being typed.
            outlineTimerRef.current ??= setTimeout(() => {
                outlineTimerRef.current = null;
                if (editorRef.current) refreshOutline(editorRef.current.getJSON() as TipTapDoc);
            }, OUTLINE_REFRESH_DELAY);
            if (viewModeRef.current === 'split') {
                const doc = editor.getJSON() as TipTapDoc;
                const md = tipTapToMarkdown(doc);
                latestSourceRef.current = md;
                setSourceMarkdown(md);
            }
            if (collabBridgeRef.current && viewModeRef.current === 'rich') {
                if (
                    !canEditRef.current &&
                    editorModeRef.current === 'suggesting' &&
                    collabBridgeRef.current.hasLocalOnlyEdits()
                ) {
                    suggestDirtyRef.current = true;
                    setSyncStatus('saving');
                    scheduleSuggestion(SUGGEST_DELAY);
                }
                return;
            }
            if (!canEditRef.current) return;
            dirtyRef.current = true;
            schedule();
        },
        [refreshOutline, schedule, scheduleSuggestion],
    );

    const setTitleDirty = (dirty: boolean) => {
        titleDirtyRef.current = dirty;
        setTitleUnsent(dirty);
    };

    const saveTitle = async (): Promise<void> => {
        if (titleTimerRef.current) clearTimeout(titleTimerRef.current);
        titleTimerRef.current = null;
        if (!titleDirtyRef.current) return;
        const sentTitle = titleRef.current;
        const res = await docsRequest<PageDto>('PATCH', `/docs/${page.id}`, { title: sentTitle });
        if (res.ok && res.data) {
            const updated = res.data;
            setPage((prev) => ({ ...updated, content_json: prev.content_json, title: titleRef.current }));
            setTree((prev) => prev.map((item) => (item.id === page.id ? { ...item, title: updated.title } : item)));
            if (titleRef.current === sentTitle) {
                setTitleDirty(false);
                setSyncStatus('saved');
            }
        } else if (res.networkError || res.status >= 500) {
            setSyncStatus('offline');
            titleTimerRef.current ??= setTimeout(() => void saveTitle(), OFFLINE_RETRY_DELAY);
        } else {
            setTitleDirty(false);
            setSyncStatus('blocked');
            toast.error(res.message ?? t('docs.errors.generic'));
        }
    };
    const saveTitleRef = useRef(saveTitle);
    saveTitleRef.current = saveTitle;

    const handleTitleChange = (next: string) => {
        setTitle(next);
        titleRef.current = next;
        if (!canEditRef.current) return;
        if (collabBridgeRef.current && viewModeRef.current === 'rich') {
            if (titleTimerRef.current) clearTimeout(titleTimerRef.current);
            setSyncStatus('saving');
            setTitleDirty(true);
            titleTimerRef.current = setTimeout(() => void saveTitle(), AUTOSAVE_DELAY);
            return;
        }
        dirtyRef.current = true;
        schedule();
    };

    const applyContent = useCallback(
        (doc: TipTapDoc | null, nextTitle: string, version: number, nextLinks?: DocsShowPayload['links']) => {
            const normalizedDoc = normalizeDocContent(doc);
            const ed = editorRef.current;
            const scrollY = typeof window !== 'undefined' ? window.scrollY : 0;
            if (ed) {
                ed.commands.setContent(normalizedDoc, { emitUpdate: false });
            }
            if (typeof window !== 'undefined') window.scrollTo({ top: scrollY });
            setTitle(nextTitle);
            titleRef.current = nextTitle;
            versionRef.current = version;
            setIssuePreviews({});
            updateLinks(nextLinks ?? null);
            if (!nextLinks) void refreshLinks(version);
            dirtyRef.current = false;
            sourcePendingSyncRef.current = false;
            if (viewModeRef.current !== 'rich') {
                const md = tipTapToMarkdown(normalizedDoc);
                latestSourceRef.current = md;
                setSourceMarkdown(md);
            }
            setHeadings(extractHeadings(normalizedDoc));
            setRemoteNewer(null);
            setConflict(null);
            setSyncStatus('saved');
        },
        [refreshLinks, updateLinks],
    );

    const fetchLatest = useCallback(
        async (replaceLocal = false) => {
            const startingVersion = versionRef.current;
            const res = await docsRequest<
                PageDto & { issuePreviews?: Record<string, DocIssuePreview>; links?: DocsShowPayload['links'] }
            >('GET', `/docs/${page.id}`);
            if (!res.ok || !res.data) {
                toast.error(res.message ?? t('docs.errors.generic'));
                return;
            }
            const latest = res.data;
            if (
                latest.content_version < versionRef.current ||
                savingRef.current ||
                (!replaceLocal && dirtyRef.current) ||
                versionRef.current !== startingVersion
            )
                return;
            setPage((prev) => ({ ...prev, ...latest }));
            applyContent(latest.content_json, latest.title, latest.content_version, latest.links);
            if (latest.issuePreviews) setIssuePreviews(latest.issuePreviews);
        },
        [applyContent, page.id, t],
    );

    // ---------- Realtime ----------
    const realtimeRef = useRef({ applyContent, fetchLatest });
    realtimeRef.current = { applyContent, fetchLatest };

    useEcho(`pages.${page.id}`, 'PageContentSynced', (raw: unknown) => {
        const payload = raw as PageContentSyncedPayload;
        if (payload.content_version <= versionRef.current) return;
        if (collabBridgeRef.current && viewModeRef.current === 'rich') {
            versionRef.current = payload.content_version;
            setPage((prev) => ({
                ...prev,
                title: payload.title,
                content_version: payload.content_version,
                updated_at: payload.updated_at,
            }));
            if (!titleDirtyRef.current) {
                setTitle(payload.title);
                titleRef.current = payload.title;
            }
            return;
        }
        if (dirtyRef.current || savingRef.current) {
            setRemoteNewer(payload);
            return;
        }
        if (payload.content_json && !payload.requires_refresh) {
            realtimeRef.current.applyContent(payload.content_json, payload.title, payload.content_version);
        } else {
            setRemoteNewer(payload);
            void realtimeRef.current.fetchLatest();
        }
    });

    useEcho(`pages.${page.id}`, 'PageMetadataUpdated', (raw: unknown) => {
        const payload = raw as PageMetadataUpdatedPayload;
        if (payload.change === 'deleted') {
            dirtyRef.current = false;
            toast.info(t('docs.realtime.deleted'));
            router.visit(indexUrl);
            return;
        }
        setPage((prev) => ({
            ...prev,
            is_locked: payload.is_locked,
            access: payload.access,
            archived_at: payload.archived ? (prev.archived_at ?? new Date().toISOString()) : null,
            view_props: payload.view_props ?? prev.view_props,
        }));
        if (payload.actor_id !== currentUserId) {
            router.reload({ only: ['docs'] });
        }
    });

    useEcho(`pages.${page.id}`, 'PageCommentChanged', (raw: unknown) => {
        const payload = raw as PageCommentChangedPayload;
        if (payload.page_id !== page.id) return;
        void docsRequest<{ comments: PageCommentDto[] }>('GET', `/docs/${page.id}/comments`).then((res) => {
            if (res.ok && res.data) setComments(res.data.comments);
        });
    });

    useEcho(`pages.${page.id}`, 'PageChangeRequestUpdated', () => {
        void docsRequest<{ change_requests?: Array<{ status: string }> }>(
            'GET',
            `/docs/${page.id}/change-requests`,
        ).then((res) => {
            if (res.ok && Array.isArray(res.data?.change_requests)) {
                setChangeRequestCount(
                    res.data.change_requests.filter((c) => c.status === 'open' || c.status === 'approved').length,
                );
            }
        });
    });

    useEffect(() => {
        if (viewMode !== 'rich' || requireChangeRequests || !props.auth?.user) {
            collabBridgeRef.current?.destroy();
            collabBridgeRef.current = null;
            setCollabPlugins(null);
            setCollabStatus('disconnected');
            return;
        }

        let cancelled = false;
        const authUser = props.auth.user;
        let syncedMeta: { contentVersion: number; updatedAt?: string } | null = null;
        let settleTimer: ReturnType<typeof setTimeout> | null = null;
        const settle = () => {
            if (settleTimer) clearTimeout(settleTimer);
            settleTimer = setTimeout(() => {
                settleTimer = null;
                setCollabUnsent(collabBridgeRef.current?.hasUnsent() ?? false);
                setPage((prev) =>
                    syncedMeta && syncedMeta.contentVersion > prev.content_version
                        ? {
                              ...prev,
                              content_version: syncedMeta.contentVersion,
                              updated_at: syncedMeta.updatedAt ?? prev.updated_at,
                          }
                        : prev,
                );
            }, COLLAB_SETTLE_DELAY);
        };

        void import('@/components/editor/collab/yjsBridge').then(async ({ createYjsCollabBridge }) => {
            if (cancelled) return;
            const bridge = await createYjsCollabBridge({
                roomMode: 'page',
                pageId: page.id,
                user: {
                    id: authUser.id,
                    name: authUser.name,
                    avatarUrl: authUser.avatar_url ?? null,
                },
                readOnly: !effectiveCanEdit,
                initialMode: editorModeRef.current,
                onStatusChange: (next) => {
                    if (!cancelled) setCollabStatus(next);
                },
                onRemoteSynced: (meta) => {
                    if (cancelled) return;
                    if (meta.contentVersion && meta.contentVersion > versionRef.current) {
                        versionRef.current = meta.contentVersion;
                        syncedMeta = { contentVersion: meta.contentVersion, updatedAt: meta.updatedAt };
                        settle();
                    }
                    setSyncStatus('saved');
                },
                onPluginsChange: (nextPlugins) => {
                    if (!cancelled) setCollabPlugins([...nextPlugins]);
                },
                onReset: () => {
                    if (cancelled) return;
                    setSyncStatus('saved');
                    void docsRequest<
                        PageDto & { issuePreviews?: Record<string, DocIssuePreview>; links?: DocsShowPayload['links'] }
                    >('GET', `/docs/${page.id}`).then((res) => {
                        if (cancelled || !res.ok || !res.data) return;
                        const latest = res.data;
                        if (latest.content_version >= versionRef.current) {
                            versionRef.current = latest.content_version;
                            setPage((prev) => ({
                                ...prev,
                                title: latest.title,
                                content_version: latest.content_version,
                                updated_at: latest.updated_at,
                            }));
                            if (!titleDirtyRef.current) {
                                setTitle(latest.title);
                                titleRef.current = latest.title;
                            }
                            updateLinks(latest.links ?? null);
                            if (latest.issuePreviews) setIssuePreviews(latest.issuePreviews);
                        }
                    });
                },
                onChangeRequestRequired: () => {
                    if (!cancelled) {
                        setSyncStatus('blocked');
                    }
                },
                onError: (msg) => {
                    if (!cancelled) toast.error(msg);
                },
                onUnsentChange: (next) => {
                    if (cancelled) return;
                    if (next) setCollabUnsent(true);
                    else settle();
                },
                onUnsentDropped: (text) => showUnsentDropped(t, text),
            });

            if (cancelled) {
                bridge.destroy();
                return;
            }
            collabBridgeRef.current = bridge;
            setCollabPlugins(bridge.plugins);
        });

        return () => {
            cancelled = true;
            if (settleTimer) clearTimeout(settleTimer);
            if (suggestTimerRef.current) {
                clearTimeout(suggestTimerRef.current);
                suggestTimerRef.current = null;
            }
            // The first request leaves before the bridge below is closed.
            if (suggestDirtyRef.current) void sendSuggestionRef.current();
            if (titleDirtyRef.current) void saveTitleRef.current();
            const bridge = collabBridgeRef.current;
            if (bridge?.hasUnsent() && bridge.getStatus() !== 'connected') {
                toast.info(t('docs.sync.unsentKept'));
            }
            bridge?.destroy();
            collabBridgeRef.current = null;
            setCollabPlugins(null);
            setCollabUnsent(false);
        };
    }, [page.id, viewMode, requireChangeRequests, effectiveCanEdit, props.auth?.user]);

    useEffect(() => {
        collabBridgeRef.current?.setMode(editorMode);
    }, [editorMode]);
    const patchMeta = async (body: Record<string, unknown>) => {
        const res = await docsRequest<PageDto>('PATCH', `/docs/${page.id}`, body);
        if (res.ok && res.data) {
            const updated = res.data;
            setPage((prev) => ({ ...updated, content_json: prev.content_json, title: prev.title }));
            setTree((prev) =>
                prev.map((item) => (item.id === page.id ? { ...item, icon_emoji: updated.icon_emoji } : item)),
            );
            return true;
        }
        toast.error(res.message ?? t('docs.errors.generic'));
        return false;
    };

    const toggleFavorite = async () => {
        const res = await docsRequest<{ is_favorite: boolean }>(
            page.is_favorite ? 'DELETE' : 'POST',
            `/docs/${page.id}/favorite`,
            {},
        );
        if (res.ok && res.data) {
            const fav = res.data.is_favorite;
            setPage((prev) => ({ ...prev, is_favorite: fav }));
            setTree((prev) => prev.map((item) => (item.id === page.id ? { ...item, is_favorite: fav } : item)));
        } else {
            toast.error(res.message ?? t('docs.errors.generic'));
        }
    };

    const toggleLock = async () => {
        if (dirtyRef.current) await flushRef.current();
        const res = await docsRequest<PageDto>(page.is_locked ? 'DELETE' : 'POST', `/docs/${page.id}/lock`, {});
        if (res.ok && res.data) {
            const locked = res.data.is_locked;
            setPage((prev) => ({ ...prev, is_locked: locked }));
            setBlocked(null);
            toast.success(locked ? t('docs.header.lockedToast') : t('docs.header.unlockedToast'));
            router.reload({ only: ['docs'] });
        } else {
            toast.error(res.message ?? t('docs.errors.generic'));
        }
    };

    const toggleArchive = async () => {
        if (dirtyRef.current) await flushRef.current();
        const archived = Boolean(page.archived_at);
        const res = await docsRequest<PageDto>(archived ? 'DELETE' : 'POST', `/docs/${page.id}/archive`, {});
        if (res.ok && res.data) {
            const next = res.data.archived_at;
            setPage((prev) => ({ ...prev, archived_at: next }));
            toast.success(next ? t('docs.header.archivedToast') : t('docs.header.restoredToast'));
            router.reload({ only: ['docs'] });
        } else {
            toast.error(res.message ?? t('docs.errors.generic'));
        }
    };

    const deletePage = async () => {
        const res = await docsRequest('DELETE', `/docs/${page.id}`);
        if (res.ok) {
            dirtyRef.current = false;
            toast.success(t('docs.header.deletedToast'));
            router.visit(indexUrl);
        } else {
            toast.error(res.message ?? t('docs.errors.generic'));
        }
    };

    const saveTemplate = async () => {
        const body: Record<string, unknown> = {};
        if (templateForm.name.trim()) body.name = templateForm.name.trim();
        if (templateForm.description.trim()) body.description = templateForm.description.trim();
        if (templateForm.category.trim()) body.category = templateForm.category.trim();
        if (!(await saveEverything())) return;
        const res = await docsRequest<PageTemplateDto>('POST', `/docs/${page.id}/save-as-template`, body);
        if (res.ok) {
            setTemplateOpen(false);
            toast.success(t('docs.templates.saved'));
        } else {
            toast.error(res.message ?? t('docs.errors.generic'));
        }
    };

    const copyLink = async () => {
        try {
            await navigator.clipboard.writeText(new URL(page.url, window.location.origin).toString());
            toast.success(t('docs.share.linkCopied'));
        } catch {
            toast.error(t('docs.errors.generic'));
        }
    };

    const attachLabel = async (input: { page_label_id: number } | { name: string }) => {
        const res = await docsRequest<PageDto>('POST', `/docs/${page.id}/labels`, input);
        if (res.ok && res.data) {
            const labels = res.data.labels;
            setPage((prev) => ({ ...prev, labels }));
            setOrgLabels((prev) => {
                const known = new Set(prev.map((l) => l.id));
                return [...prev, ...labels.filter((l) => !known.has(l.id))];
            });
        } else {
            toast.error(res.message ?? t('docs.errors.generic'));
        }
    };

    const detachLabel = async (labelId: number) => {
        const res = await docsRequest<PageDto>('DELETE', `/docs/${page.id}/labels/${labelId}`);
        if (res.ok && res.data) {
            const labels = res.data.labels;
            setPage((prev) => ({ ...prev, labels }));
        } else {
            toast.error(res.message ?? t('docs.errors.generic'));
        }
    };

    const handleWatchChange = async (watching: boolean, includeSubpages: boolean) => {
        if (watchBusy) return;
        setWatchBusy(true);
        const res = watching
            ? await docsRequest<{ watchers?: PageWatcherItem[] }>('POST', `/docs/${page.id}/watchers`, {
                  include_subpages: includeSubpages,
              })
            : await docsRequest<{ watchers?: PageWatcherItem[] }>('DELETE', `/docs/${page.id}/watchers`, {});
        setWatchBusy(false);
        if (res.ok && res.data) {
            if (Array.isArray(res.data.watchers)) setWatchers(res.data.watchers);
            toast.success(watching ? t('docs.header.watchedToast') : t('docs.header.unwatchedToast'));
        } else {
            toast.error(res.message ?? t('docs.errors.generic'));
        }
    };

    const handleToggleMute = async () => {
        if (watchBusy) return;
        setWatchBusy(true);
        const res = await docsRequest<{ muted: boolean }>(muted ? 'DELETE' : 'POST', `/docs/${page.id}/mute`, {});
        setWatchBusy(false);
        if (res.ok && res.data) {
            setMuted(res.data.muted);
            toast.success(res.data.muted ? t('docs.header.mutedToast') : t('docs.header.unmutedToast'));
        } else {
            toast.error(res.message ?? t('docs.errors.generic'));
        }
    };

    const handleDuplicateSubmit = async (e: React.FormEvent) => {
        e.preventDefault();
        if (duplicating) return;
        if (dirtyRef.current) await flushRef.current();
        setDuplicating(true);
        const res = await docsRequest<PageDto>('POST', `/docs/${page.id}/duplicate`, {
            title: duplicateTitle.trim() || undefined,
            include_subpages: duplicateSubpages,
        });
        setDuplicating(false);
        if (res.ok && res.data) {
            setDuplicateOpen(false);
            toast.success(t('docs.tree.duplicatedToast'));
            router.visit(res.data.url);
        } else {
            toast.error(res.message ?? t('docs.errors.generic'));
        }
    };

    const handleUpdateProperties = async (nextProperties: PageProperties): Promise<boolean> => {
        return patchMeta({ properties: nextProperties });
    };

    // ---------- Comments ----------
    const handleAddComment = (sel: DocumentEditorSelection) => {
        setPendingAnchor({ anchorId: newAnchorId(), quote: sel.text, from: sel.from, to: sel.to });
        setCommentsOpen(true);
    };

    const handleAnchorCreated = (anchor: PendingAnchor) => {
        setPendingAnchor(null);
        setActiveAnchorId(anchor.anchorId);
        const ed = editorRef.current;
        if (!ed || !canEditRef.current) return;
        const maxPos = ed.state.doc.content.size;
        if (anchor.to > maxPos) return;
        const current = ed.state.doc.textBetween(anchor.from, anchor.to, '\n', ' ').trim();
        if (current !== anchor.quote.trim()) return;
        ed.chain()
            .setTextSelection({ from: anchor.from, to: anchor.to })
            .setMark('commentHighlight', { anchorId: anchor.anchorId })
            .run();
    };

    const focusThread = (anchorId: string) => {
        setActiveAnchorId(anchorId);
        setCommentsOpen(true);
        setTimeout(() => {
            document
                .querySelector(`[data-anchor-thread="${CSS.escape(anchorId)}"]`)
                ?.scrollIntoView({ behavior: 'smooth', block: 'center' });
        }, 250);
    };

    const locateAnchor = (comment: PageCommentDto) => {
        if (comment.anchor_id) setActiveAnchorId(comment.anchor_id);
        if (contentType === 'interface') {
            if (!comment.anchor_id) return;
            setLocatedPin({ anchorId: comment.anchor_id });
            setCommentsOpen(false);
            return;
        }
        const el = comment.anchor_id
            ? document.querySelector<HTMLElement>(`.doc-prose [data-anchor-id="${CSS.escape(comment.anchor_id)}"]`)
            : null;
        if (el) {
            el.scrollIntoView({ behavior: 'smooth', block: 'center' });
            el.classList.add('doc-comment-highlight-active');
            setTimeout(() => el.classList.remove('doc-comment-highlight-active'), 1800);
            return;
        }
        const ed = editorRef.current;
        const quote = comment.anchor_quote?.trim();
        if (!ed || !quote) return;
        let found: { from: number; to: number } | null = null;
        ed.state.doc.descendants((node, pos) => {
            if (found) return false;
            if (node.isText && node.text) {
                const idx = node.text.indexOf(quote);
                if (idx >= 0) found = { from: pos + idx, to: pos + idx + quote.length };
            }
            return true;
        });
        if (found) {
            ed.chain().setTextSelection(found).scrollIntoView().run();
        } else {
            toast.info(t('docs.comments.quoteNotFound'));
        }
    };

    // ---------- Issue conversion ----------
    const showNewIssue = (result: ConvertedIssue) => {
        setIssuePreviews((prev) => ({ ...prev, [result.issue_key]: result.issue }));
        setLinks((prev) =>
            prev.issues.some((issue) => issue.key === result.issue_key)
                ? prev
                : { ...prev, issues: [...prev.issues, result.issue] },
        );
    };

    const handleIssueCreated = (result: ConvertedIssue) => {
        showNewIssue(result);
        const ed = editorRef.current;
        const sel = convertSelection;
        setConvertSelection(null);
        if (!ed || !sel) return;
        ed.chain()
            .focus()
            .insertContentAt(
                { from: sel.from, to: sel.to },
                { type: 'issueEmbed', attrs: { issue_id: result.issue_id, issue_key: result.issue_key } },
            )
            .run();
    };

    const handleRestored = (restored: RestoredVersion) => {
        if (restored.content_version < versionRef.current) return;
        if (collabBridgeRef.current && viewModeRef.current === 'rich') {
            if (titleTimerRef.current) {
                clearTimeout(titleTimerRef.current);
                titleTimerRef.current = null;
            }
            setTitleDirty(false);
            const normalizedDoc = normalizeDocContent(restored.content_json);
            versionRef.current = restored.content_version;
            setTitle(restored.title);
            titleRef.current = restored.title;
            setHeadings(extractHeadings(normalizedDoc));
            setIssuePreviews({});
            updateLinks(null);
            void refreshLinks(restored.content_version);
            dirtyRef.current = false;
            sourcePendingSyncRef.current = false;
            setRemoteNewer(null);
            setConflict(null);
            setSyncStatus('saved');
            setPage((prev) => ({
                ...prev,
                title: restored.title,
                updated_at: restored.updated_at,
                content_version: restored.content_version,
            }));
            void collabBridgeRef.current.resync();
            return;
        }
        applyContent(restored.content_json, restored.title, restored.content_version);
        setPage((prev) => ({
            ...prev,
            title: restored.title,
            updated_at: restored.updated_at,
            content_version: restored.content_version,
        }));
    };

    const pageUrlFor = useCallback((id: number) => tree.find((item) => item.id === id)?.url ?? `/docs/${id}`, [tree]);
    // ---------- Metadata actions ----------
    const editorContext = useMemo(
        () => ({
            pageId: page.id,
            spaceId: space.id ?? null,
            spaceKey: space.key ?? null,
            issuePreviews,
            pageUrlFor,
        }),
        [issuePreviews, page.id, pageUrlFor, space.id, space.key],
    );

    const currentWatcher = watchers.find((w) => currentUserId !== null && w.user_id === currentUserId) ?? null;
    const isWatching = Boolean(currentWatcher);
    const watchIncludeSubpages = Boolean(currentWatcher?.include_subpages);

    const openComments = comments.filter((c) => !c.parent_comment_id && !c.resolved_at).length;
    const isWide = pageWidth === 'max' || viewMode === 'split' || focusMode;
    const contentWidth = isWide
        ? 'max-w-none px-4 sm:px-8'
        : pageWidth === 'wide'
          ? 'mx-auto max-w-5xl px-4 sm:px-8'
          : 'mx-auto max-w-3xl px-4 sm:px-8';

    useEffect(() => {
        if (typeof document === 'undefined') return;
        if (focusMode) {
            document.body.dataset.docFocusMode = 'true';
        } else {
            delete document.body.dataset.docFocusMode;
        }
        return () => {
            delete document.body.dataset.docFocusMode;
        };
    }, [focusMode]);

    useEffect(() => {
        const onKeyDown = (e: KeyboardEvent) => {
            if ((e.metaKey || e.ctrlKey) && e.shiftKey && !e.altKey && e.key?.toLowerCase() === 'f') {
                e.preventDefault();
                setFocusMode((prev) => !prev);
            }
        };
        window.addEventListener('keydown', onKeyDown);
        return () => window.removeEventListener('keydown', onKeyDown);
    }, []);

    const patchMetaRef = useRef(patchMeta);
    patchMetaRef.current = patchMeta;
    const copyMarkdownRef = useRef(handleCopyMarkdown);
    copyMarkdownRef.current = handleCopyMarkdown;
    const viewModeHandlerRef = useRef(handleViewModeChange);
    viewModeHandlerRef.current = handleViewModeChange;

    useEffect(() => {
        const actions: DocsCommandAction[] = [
            ...(permissions.canCreate
                ? [
                      {
                          id: 'docs-new-subpage',
                          label: t('commandPalette.docsNewSubPage'),
                          icon: 'file-plus' as const,
                          onSelect: () => void createPageRef.current({ parentId: page.id }),
                      },
                  ]
                : []),
            {
                id: 'docs-mode-rich',
                label: t('commandPalette.docsModeRich'),
                icon: 'eye',
                onSelect: () => viewModeHandlerRef.current('rich'),
            },
            {
                id: 'docs-mode-source',
                label: t('commandPalette.docsModeSource'),
                icon: 'code',
                onSelect: () => viewModeHandlerRef.current('source'),
            },
            {
                id: 'docs-mode-split',
                label: t('commandPalette.docsModeSplit'),
                icon: 'columns',
                onSelect: () => viewModeHandlerRef.current('split'),
            },
            {
                id: 'docs-toggle-focus',
                label: t('commandPalette.docsToggleFocusMode'),
                shortcut: shortcutLabel('F', true),
                icon: 'focus',
                onSelect: () => setFocusMode((prev) => !prev),
            },
            ...(canEdit
                ? [
                      {
                          id: 'docs-toggle-full-width',
                          label: t('commandPalette.docsToggleFullWidth'),
                          icon: 'maximize' as const,
                          onSelect: () => {
                              const nextWidth: PageWidthMode = fullWidth ? 'narrow' : 'max';
                              void patchMetaRef.current({
                                  view_props: {
                                      ...page.view_props,
                                      page_width: nextWidth,
                                      full_width: nextWidth === 'max',
                                  },
                              });
                          },
                      },
                  ]
                : []),
            {
                id: 'docs-copy-markdown',
                label: t('commandPalette.docsCopyMarkdown'),
                icon: 'copy',
                onSelect: () => void copyMarkdownRef.current(),
            },
            ...(permissions.canCreate
                ? [
                      {
                          id: 'docs-import',
                          label: t('commandPalette.docsImport'),
                          icon: 'upload' as const,
                          onSelect: () => setImportOpen(true),
                      },
                  ]
                : []),
            ...(permissions.canExport !== false
                ? [
                      {
                          id: 'docs-export',
                          label: t('commandPalette.docsExport'),
                          icon: 'download' as const,
                          onSelect: () => setExportOpen(true),
                      },
                  ]
                : []),
            {
                id: 'docs-share',
                label: t('commandPalette.docsShare'),
                icon: 'share',
                onSelect: () => setShareOpen(true),
            },
            {
                id: 'docs-history',
                label: t('commandPalette.docsHistory'),
                icon: 'history',
                onSelect: () => {
                    setFocusMode(false);
                    setPaneTabState('versions');
                    setPaneOpen(true);
                    writePaneTab('versions');
                },
            },
        ];

        (window as unknown as Record<string, unknown>).__compasifyDocsCommandActions = actions;
        window.dispatchEvent(new CustomEvent(DOCS_COMMAND_ACTIONS_EVENT, { detail: actions }));

        return () => {
            (window as unknown as Record<string, unknown>).__compasifyDocsCommandActions = [];
            window.dispatchEvent(new CustomEvent(DOCS_COMMAND_ACTIONS_EVENT, { detail: [] }));
        };
    }, [canEdit, fullWidth, page.id, page.view_props, permissions.canCreate, t]);

    const enterEditMode = useCallback(() => {
        if (!canEditRef.current) return;
        setEditorMode('editing');
        syncEditQueryParam(true);
    }, []);

    const exitEditMode = useCallback(async () => {
        if (viewModeRef.current !== 'rich') {
            if (!(await saveSourceEdits())) return;
            setViewMode('rich');
        } else if (dirtyRef.current && canEditRef.current) {
            await flushRef.current();
        }
        setEditorMode('viewing');
        syncEditQueryParam(false);
    }, [saveSourceEdits]);

    const handleEditorModeChange = useCallback(
        async (nextMode: EditorCollabMode) => {
            if (nextMode === 'viewing') {
                await exitEditMode();
                return;
            }
            if (nextMode === 'editing' && !canEditRef.current) return;
            setEditorMode(nextMode);
            syncEditQueryParam(true);
        },
        [exitEditMode],
    );

    useEffect(() => {
        const onKeyDown = (e: KeyboardEvent) => {
            if (!isRichDoc || !canEditRef.current || editorModeRef.current !== 'viewing') return;
            if (e.ctrlKey || e.metaKey || e.altKey || e.key.toLowerCase() !== 'e') return;
            const target = e.target as HTMLElement | null;
            if (
                target &&
                (target.tagName === 'INPUT' ||
                    target.tagName === 'TEXTAREA' ||
                    target.tagName === 'SELECT' ||
                    target.isContentEditable)
            ) {
                return;
            }
            if (document.querySelector('[role="dialog"]')) return;
            e.preventDefault();
            enterEditMode();
        };
        window.addEventListener('keydown', onKeyDown);
        return () => window.removeEventListener('keydown', onKeyDown);
    }, [enterEditMode, isRichDoc]);

    /** Waits until the server holds every edit, because versions and templates are copied from there. */
    const saveEverything = async (): Promise<boolean> => {
        if (viewModeRef.current !== 'rich' || !collabBridgeRef.current) return saveSourceEdits();
        await saveTitle();
        await collabBridgeRef.current.flushNow();
        if (!titleDirtyRef.current && !collabBridgeRef.current.hasUnsent()) return true;
        toast.error(t('docs.sync.needsSave'));
        return false;
    };

    const handlePublishUpdate = async (
        notifyWatchers: boolean,
        opts?: { versionName?: string; versionNote?: string },
    ): Promise<boolean> => {
        setPublishBusy(true);
        if (!(await saveEverything())) {
            setPublishBusy(false);
            return false;
        }
        const body: Record<string, unknown> = { notify_watchers: notifyWatchers };
        if (opts?.versionName?.trim()) body.version_name = opts.versionName.trim();
        if (opts?.versionNote?.trim()) body.version_note = opts.versionNote.trim();
        const res = await docsRequest<{
            version: PageVersionSummary;
            notify_watchers?: boolean;
            notified_watchers?: number;
            approval_required?: boolean;
        }>('POST', `/docs/${page.id}/versions`, body);
        setPublishBusy(false);
        if (res.data?.approval_required) {
            setPublishDraft({
                version_name: opts?.versionName?.trim() || null,
                version_note: opts?.versionNote?.trim() || null,
                notify_watchers: notifyWatchers,
            });
            setApprovalsOpen(true);
            return true;
        }
        if (!res.ok || !res.data) {
            toast.error(res.message ?? t('docs.errors.generic'));
            return false;
        }
        setVersions((prev) => [res.data!.version, ...prev.filter((v) => v.id !== res.data!.version.id)]);
        if (page.content_type === 'blog_post' && !page.published_at) {
            setPage((prev) => ({ ...prev, published_at: res.data!.version.created_at }));
        }
        if (notifyWatchers) {
            const count = res.data.notified_watchers ?? 0;
            toast.success(
                count > 0 ? t('docs.publish.updatedAndNotifiedCount', { count }) : t('docs.publish.updatedAndNotified'),
            );
        } else {
            toast.success(t('docs.publish.updatedSilently'));
        }
        if (isRichDoc && defaultOpenMode !== 'edit') {
            await exitEditMode();
        }
        return true;
    };

    const openBlogPost = useMemo(
        () =>
            contentType === 'blog_post' && !page.archived_at
                ? { id: page.id, title, icon_emoji: page.icon_emoji, published_at: page.published_at, url: page.url }
                : null,
        [contentType, page.archived_at, page.icon_emoji, page.id, page.published_at, page.url, title],
    );

    const collabStalled = collabStatus === 'offline' || collabStatus === 'reconnecting';
    const visibleSyncStatus: SyncStatus =
        collabUnsent && collabStalled
            ? 'blocked'
            : (collabUnsent || titleUnsent) && syncStatus === 'saved'
              ? 'saving'
              : syncStatus;
    const restrictedAncestor = docs.restrictedAncestor ?? page.restricted_ancestor ?? null;
    const publishNeedsApproval = Boolean(docs.publishing);
    // An approval given in another space does not count here.
    const approvedElsewhere = approval?.outcome === 'approved' && approval.space_id !== (page.space_id ?? space?.id);
    const approvedVersion =
        approval?.outcome === 'approved' && !approvedElsewhere && approval.submitted_version_id
            ? { id: approval.submitted_version_id, version_number: approval.submitted_version_number }
            : (docs.publishing?.approved_version ?? null);
    const latestApproved =
        page.approval_status === 'approved' &&
        !page.edited_after_approval &&
        !approvedElsewhere &&
        approvedVersion !== null;
    // Sending a corrected version again keeps what the sender asked for the first time.
    const pendingPublish = approval?.publish && !approval.publish.published_at ? approval.publish : null;
    const databaseId = typeof page.properties?.database_id === 'number' ? page.properties.database_id : null;
    const isWhiteboard = contentType === 'whiteboard';
    /** The content takes the whole page and scrolls by itself. */
    const fillsPage = FULL_PAGE_TYPES.includes(contentType);
    const isDesign = contentType === 'design' || contentType === 'presentation';
    const smartLinkUrl = typeof page.properties?.external_url === 'string' ? page.properties.external_url : '';

    // A whiteboard fills the page, so the header floats on it.
    const header = (
        <PageHeader
            space={space}
            page={page}
            tree={tree}
            title={title}
            syncStatus={visibleSyncStatus}
            currentUserId={currentUserId}
            permissions={permissions}
            commentCount={openComments}
            paneOpen={paneOpen}
            fullWidth={fullWidth}
            viewMode={viewMode}
            focusMode={focusMode}
            watchers={watchers}
            isWatching={isWatching}
            watchIncludeSubpages={watchIncludeSubpages}
            isMuted={muted}
            watchBusy={watchBusy}
            onViewModeChange={isRichDoc ? handleViewModeChange : undefined}
            onToggleFocusMode={() => setFocusMode((prev) => !prev)}
            onTogglePane={togglePane}
            onToggleFavorite={() => void toggleFavorite()}
            onToggleLock={() => void toggleLock()}
            onShare={() => setShareOpen(true)}
            onOpenApprovals={() => setApprovalsOpen(true)}
            onOpenChangeRequests={() => setChangeRequestsOpen(true)}
            onOpenAiAssistant={!isGuest && docs.aiEnabled !== false ? () => setAiDrawerOpen(true) : undefined}
            publishBusy={publishBusy}
            publishNeedsApproval={publishNeedsApproval && !latestApproved}
            isEditing={isEditing}
            canSuggest={canSuggest}
            onEnterEdit={isRichDoc && effectiveCanEdit ? enterEditMode : undefined}
            onEditorModeChange={
                isRichDoc && (effectiveCanEdit || canSuggest) ? (mode) => void handleEditorModeChange(mode) : undefined
            }
            onPublishUpdate={(notify) => void handlePublishUpdate(notify)}
            onOpenNamedVersion={() => {
                setNamedVersionForm({ name: '', note: '', notifyWatchers: true });
                setNamedVersionOpen(true);
            }}
            collabStatus={
                contentType === 'spreadsheet' || contentType === 'interface' || isDesign ? undefined : collabStatus
            }
            editorMode={editorMode}
            pendingSuggestionsCount={suggestions.length}
            changeRequestCount={changeRequestCount}
            isGuest={isGuest}
            floating={isWhiteboard}
            onTitleChange={fillsPage && effectiveEditable ? handleTitleChange : undefined}
            onOpenComments={() => setCommentsOpen(true)}
            onMove={() => setMoveOpen(true)}
            onDuplicate={() => {
                setDuplicateTitle(t('docs.conflict.copyTitle', { title: title || t('docs.untitled') }));
                setDuplicateSubpages(false);
                setDuplicateOpen(true);
            }}
            onWatchChange={(watching, includeSubpages) => void handleWatchChange(watching, includeSubpages)}
            onToggleMute={() => void handleToggleMute()}
            onToggleArchive={() => void toggleArchive()}
            onDelete={() => setDeleteOpen(true)}
            onSaveTemplate={() => {
                setTemplateForm({ name: title, description: '', category: '' });
                setTemplateOpen(true);
            }}
            // The generic export knows only text, which these pages do not have.
            onExport={
                contentType === 'spreadsheet' || contentType === 'presentation' || contentType === 'interface'
                    ? undefined
                    : () => setExportOpen(true)
            }
            fileActions={fileActions}
            onOpenSideBySide={() => setSidePane({ pageId: null })}
            onMeetingNotes={
                effectiveCanEdit && docs.aiEnabled && viewMode === 'rich' ? () => setMeetingOpen(true) : undefined
            }
            onIssueDrafts={
                effectiveCanEdit && docs.aiEnabled && viewMode === 'rich' ? () => setIssueDraftsOpen(true) : undefined
            }
            onToggleFullWidth={
                fillsPage
                    ? undefined
                    : () => {
                          const nextWidth: PageWidthMode = fullWidth ? 'narrow' : 'max';
                          void patchMeta({
                              view_props: {
                                  ...page.view_props,
                                  page_width: nextWidth,
                                  full_width: nextWidth === 'max',
                              },
                          });
                      }
            }
            onCopyLink={() => void copyLink()}
            onCopyMarkdown={fillsPage ? undefined : () => void handleCopyMarkdown()}
        />
    );

    return (
        <DocsLayout
            space={space}
            spaces={docs.spaces ?? []}
            project={docs.project ?? null}
            tree={tree}
            activePageId={page.id}
            openBlogPost={openBlogPost}
            aiEnabled={Boolean(docs.aiEnabled)}
            isDesign={contentType === 'design' || contentType === 'interface'}
            canCreate={permissions.canCreate}
            canAdminSpace={permissions.canAdminSpace}
            onCreatePage={(parentId, opts) => void createPage({ parentId, ...opts })}
            onOpenSpaceSettings={() => setDocsSettingsOpen(true)}
        >
            <Head title={title || t('docs.untitled')} />
            <DocEditorContext.Provider value={editorContext}>
                <div className="flex min-h-0 min-w-0 flex-1 overflow-hidden">
                    <div
                        className="doc-print-root relative flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden"
                        data-testid="doc-show"
                    >
                        {!isWhiteboard && header}

                        {isRichDoc && effectiveEditable && viewMode !== 'source' && toolbarPinned && (
                            <div
                                ref={setToolbarHost}
                                className="shrink-0"
                                data-testid="doc-editor-toolbar-slot"
                                data-print-hidden
                            />
                        )}

                        <div
                            className={`min-h-0 flex-1 overflow-y-auto scrollbar-thin max-sm:has-[[data-testid=doc-editor-toolbar]]:pb-14 ${fillsPage ? 'flex flex-col' : ''}`}
                        >
                            <div
                                className={
                                    fillsPage ? 'space-y-2 px-3 py-2 empty:hidden' : `${contentWidth} space-y-2 pt-2`
                                }
                                data-print-hidden
                            >
                                {conflict && (
                                    <div
                                        className="flex flex-wrap items-center gap-2 rounded-lg border border-[var(--danger-fg)]/40 bg-[var(--danger-bg)] px-3 py-2 text-sm text-[var(--danger-fg)]"
                                        data-testid="doc-conflict-banner"
                                        role="alert"
                                    >
                                        <AlertTriangle className="h-4 w-4 shrink-0" />
                                        <span className="min-w-0 flex-1">
                                            {t('docs.conflict.message', {
                                                name: conflict.updated_by ?? t('docs.conflict.someone'),
                                            })}
                                        </span>
                                        <Button
                                            type="button"
                                            size="sm"
                                            variant="outline"
                                            onClick={() => void fetchLatest(true)}
                                            data-testid="conflict-reload"
                                        >
                                            {t('docs.conflict.reload')}
                                        </Button>
                                        <Button
                                            type="button"
                                            size="sm"
                                            variant="outline"
                                            onClick={() => {
                                                const version = conflict.current_version;
                                                setConflict(null);
                                                void flushRef.current(version);
                                            }}
                                            data-testid="conflict-overwrite"
                                        >
                                            {t('docs.conflict.keepMine')}
                                        </Button>
                                        <Button
                                            type="button"
                                            size="sm"
                                            variant="outline"
                                            onClick={() => {
                                                dirtyRef.current = false;
                                                void createPage({
                                                    title: t('docs.conflict.copyTitle', {
                                                        title: title || t('docs.untitled'),
                                                    }),
                                                    parentId: page.parent_id,
                                                    contentJson: (editorRef.current?.getJSON() as TipTapDoc) ?? null,
                                                });
                                            }}
                                            data-testid="conflict-save-copy"
                                        >
                                            {t('docs.conflict.saveCopy')}
                                        </Button>
                                    </div>
                                )}
                                {remoteNewer && !conflict && (
                                    <div
                                        className="flex flex-wrap items-center gap-2 rounded-lg border border-[var(--info-fg)]/40 bg-[var(--info-bg)] px-3 py-2 text-sm text-[var(--info-fg)]"
                                        data-testid="doc-remote-newer-banner"
                                        role="status"
                                    >
                                        <RefreshCw className="h-4 w-4 shrink-0" />
                                        <span className="min-w-0 flex-1">
                                            {t('docs.realtime.remoteNewer', { name: remoteNewer.actor_name })}
                                        </span>
                                        <Button
                                            type="button"
                                            size="sm"
                                            variant="outline"
                                            onClick={() => void fetchLatest(true)}
                                        >
                                            {t('docs.conflict.reload')}
                                        </Button>
                                        <Button
                                            type="button"
                                            size="sm"
                                            variant="ghost"
                                            onClick={() => setRemoteNewer(null)}
                                        >
                                            {t('docs.realtime.keepEditing')}
                                        </Button>
                                    </div>
                                )}
                                {blocked && (
                                    <div
                                        className="flex flex-wrap items-center gap-2 rounded-lg border border-[var(--warning-fg)]/40 bg-[var(--warning-bg)] px-3 py-2 text-sm text-[var(--warning-fg)]"
                                        data-testid="doc-blocked-banner"
                                        data-kind={blocked.kind}
                                        role="alert"
                                    >
                                        <Lock className="h-4 w-4 shrink-0" />
                                        <span className="min-w-0 flex-1">
                                            {blocked.kind === 'locked'
                                                ? t('docs.blocked.locked')
                                                : blocked.kind === 'denied'
                                                  ? t('docs.blocked.denied')
                                                  : blocked.kind === 'validation'
                                                    ? t('docs.blocked.validation', {
                                                          message: blocked.message ?? '',
                                                      })
                                                    : t('docs.blocked.error')}
                                        </span>
                                        {(blocked.kind === 'validation' || blocked.kind === 'error') && (
                                            <Button
                                                type="button"
                                                size="sm"
                                                variant="outline"
                                                onClick={() => {
                                                    setBlocked(null);
                                                    void flushRef.current();
                                                }}
                                            >
                                                {t('docs.blocked.retry')}
                                            </Button>
                                        )}
                                    </div>
                                )}
                                {page.archived_at && (
                                    <div className="flex items-center gap-2 rounded-lg border border-[var(--border-default)] bg-[var(--bg-surface)] px-3 py-2 text-sm text-[var(--text-secondary)]">
                                        <Archive className="h-4 w-4 shrink-0" />
                                        <span className="flex-1">{t('docs.header.archivedNotice')}</span>
                                        {permissions.canManage && (
                                            <Button
                                                type="button"
                                                size="sm"
                                                variant="outline"
                                                onClick={() => void toggleArchive()}
                                            >
                                                {t('docs.header.restore')}
                                            </Button>
                                        )}
                                    </div>
                                )}
                                {requireChangeRequests && !page.archived_at && (
                                    <div
                                        className="flex flex-wrap items-center gap-2 rounded-lg border border-[var(--accent-primary)]/35 bg-[var(--accent-subtle)]/50 px-3 py-2 text-xs text-[var(--text-primary)]"
                                        data-testid="page-require-cr-banner"
                                    >
                                        <GitPullRequest className="h-3.5 w-3.5 shrink-0 text-[var(--accent-fg)]" />
                                        <span className="flex-1">{t('docs.changeRequests.requiredBanner')}</span>
                                        {canEdit && (
                                            <Button
                                                type="button"
                                                size="sm"
                                                variant="outline"
                                                className="h-7 text-xs"
                                                onClick={() => setChangeRequestsOpen(true)}
                                                data-testid="page-require-cr-open"
                                            >
                                                {t('docs.changeRequests.openDrawerButton')}
                                            </Button>
                                        )}
                                    </div>
                                )}
                                {page.is_locked && !page.archived_at && (
                                    <div className="flex items-center gap-2 rounded-lg border border-[var(--border-default)] bg-[var(--bg-surface)] px-3 py-2 text-xs text-[var(--text-secondary)]">
                                        <Lock className="h-3.5 w-3.5 shrink-0" />
                                        {t('docs.header.lockedNotice')}
                                    </div>
                                )}
                                {(restrictedAncestor || page.has_restricted_ancestor) && (
                                    <div
                                        className="flex items-center gap-2 rounded-lg border border-[var(--warning-fg)]/30 bg-[var(--warning-bg)] px-3 py-2 text-xs text-[var(--warning-fg)]"
                                        data-testid="page-inherited-restriction-banner"
                                    >
                                        <ShieldAlert className="h-3.5 w-3.5 shrink-0" />
                                        <span>
                                            {t('docs.restrictions.inheritedNotice', {
                                                title:
                                                    restrictedAncestor?.title ??
                                                    t('docs.restrictions.inheritedParentLabel'),
                                            })}
                                        </span>
                                    </div>
                                )}
                                {page.verification_status === 'needs_review' && (
                                    <div
                                        className="flex flex-wrap items-center gap-2 rounded-lg border border-[var(--warning-fg)]/40 bg-[var(--warning-bg)] px-3 py-2 text-xs text-[var(--warning-fg)]"
                                        data-testid="page-verification-expired-banner"
                                    >
                                        <AlertTriangle className="h-3.5 w-3.5 shrink-0" />
                                        <span className="flex-1">{t('docs.verification.needsReviewBanner')}</span>
                                        {!isGuest && (
                                            <Button
                                                type="button"
                                                size="sm"
                                                variant="outline"
                                                className="h-7 text-xs"
                                                onClick={() => setApprovalsOpen(true)}
                                            >
                                                {t('docs.verification.reverifyButton')}
                                            </Button>
                                        )}
                                    </div>
                                )}
                                {page.verification_status === 'verified' && page.verified_until && (
                                    <div
                                        className="flex flex-wrap items-center gap-2 rounded-lg border border-[var(--status-done-fg)]/30 bg-[var(--status-done-bg)] px-3 py-1.5 text-xs text-[var(--status-done-fg)]"
                                        data-testid="page-verified-banner"
                                    >
                                        <BadgeCheck className="h-3.5 w-3.5 shrink-0" />
                                        <span>
                                            {t('docs.verification.verifiedBanner', {
                                                date: new Date(page.verified_until).toLocaleDateString(
                                                    locale === 'vi' ? 'vi-VN' : 'en-US',
                                                    { dateStyle: 'medium' },
                                                ),
                                            })}
                                        </span>
                                    </div>
                                )}
                                {publishNeedsApproval && !latestApproved && (
                                    <div
                                        className="flex flex-wrap items-center gap-2 rounded-lg border border-[var(--warning-fg)]/30 bg-[var(--warning-bg)] px-3 py-1.5 text-xs text-[var(--warning-fg)]"
                                        data-testid="page-latest-not-approved-banner"
                                    >
                                        <AlertTriangle className="h-3.5 w-3.5 shrink-0" />
                                        <span className="min-w-0 flex-1">{t('docs.publish.latestNotApproved')}</span>
                                        {approvedVersion && (
                                            <Button
                                                type="button"
                                                size="sm"
                                                variant="outline"
                                                className="h-7 text-xs max-sm:h-11"
                                                onClick={() => setApprovedView('submitted')}
                                                data-testid="page-view-approved-version"
                                            >
                                                {t('docs.publish.viewApproved')}
                                            </Button>
                                        )}
                                    </div>
                                )}
                                {page.edited_after_approval && !publishNeedsApproval && (
                                    <div
                                        className="flex flex-wrap items-center gap-2 rounded-lg border border-[var(--warning-fg)]/30 bg-[var(--warning-bg)] px-3 py-1.5 text-xs text-[var(--warning-fg)]"
                                        data-testid="page-edited-after-approval-banner"
                                    >
                                        <AlertTriangle className="h-3.5 w-3.5 shrink-0" />
                                        <span className="flex-1">{t('docs.approvals.editedAfterApprovalBanner')}</span>
                                        {!isGuest && (
                                            <Button
                                                type="button"
                                                size="sm"
                                                variant="outline"
                                                className="h-7 text-xs"
                                                onClick={() => setApprovalsOpen(true)}
                                            >
                                                {t('docs.approvals.buttonLabel')}
                                            </Button>
                                        )}
                                    </div>
                                )}
                                {awaitsMyReview && (
                                    <div
                                        className="flex flex-wrap items-center gap-2 rounded-lg border border-[var(--accent-primary)]/35 bg-[var(--accent-subtle)]/50 px-3 py-2 text-xs text-[var(--text-primary)]"
                                        data-testid="page-awaiting-review-banner"
                                    >
                                        <ShieldCheck className="h-3.5 w-3.5 shrink-0 text-[var(--accent-fg)]" />
                                        <span className="min-w-0 flex-1">
                                            {approval?.submitted_version_number
                                                ? t('docs.approvals.reviewBanner', {
                                                      number: approval.submitted_version_number,
                                                  })
                                                : t('docs.approvals.reviewBannerNoVersion')}
                                        </span>
                                        <Button
                                            type="button"
                                            size="sm"
                                            variant="outline"
                                            className="h-7 text-xs max-sm:h-11"
                                            onClick={() => setApprovalsOpen(true)}
                                            data-testid="page-awaiting-review-open"
                                        >
                                            {t('docs.approvals.reviewNow')}
                                        </Button>
                                    </div>
                                )}
                                {page.content_type === 'blog_post' && (
                                    <div className="flex flex-wrap items-center gap-2 rounded-lg border border-[var(--border-default)] bg-[var(--bg-surface)] px-3 py-1.5 text-xs text-[var(--text-secondary)]">
                                        <Newspaper className="h-3.5 w-3.5 shrink-0 text-[var(--accent-fg)]" />
                                        <span className="min-w-0 flex-1">
                                            {!page.published_at
                                                ? t('docs.blog.draftNotice')
                                                : t('docs.blog.publishedAt', {
                                                      date: new Date(page.published_at).toLocaleDateString(
                                                          locale === 'vi' ? 'vi-VN' : 'en-US',
                                                          { dateStyle: 'medium' },
                                                      ),
                                                  })}
                                        </span>
                                        {!page.published_at && canEdit && approval?.outcome !== 'pending' && (
                                            <Button
                                                type="button"
                                                size="sm"
                                                variant="outline"
                                                className="h-7 text-xs max-sm:h-11"
                                                disabled={publishBusy}
                                                onClick={() => void handlePublishUpdate(true)}
                                                data-testid="blog-draft-publish"
                                            >
                                                {publishNeedsApproval && !latestApproved
                                                    ? t('docs.publish.sendForApproval')
                                                    : t('docs.blog.publish')}
                                            </Button>
                                        )}
                                    </div>
                                )}
                            </div>

                            {!fillsPage && (
                                <PageBannerTitle
                                    pageId={page.id}
                                    title={title}
                                    iconEmoji={page.icon_emoji}
                                    coverColor={page.cover_color}
                                    coverImageUrl={page.view_props?.cover_image_url ?? null}
                                    coverWidth={page.view_props?.cover_width ?? 'full'}
                                    coverPosition={page.view_props?.cover_position ?? 50}
                                    editable={effectiveEditable}
                                    contentWidthClass={contentWidth}
                                    titleAlign={titleAlign}
                                    pageWidth={pageWidth}
                                    bannerStatus={bannerStatus}
                                    compactDensity={compactDensity}
                                    owner={page.owner}
                                    updatedAt={page.updated_at}
                                    readingTimeSeconds={stats.reading_time_seconds}
                                    analyticsUrl={!isGuest ? docsAnalyticsUrl(space) : null}
                                    onTitleChange={handleTitleChange}
                                    onIconChange={(emoji) => void patchMeta({ icon_emoji: emoji })}
                                    onCoverChange={(color) =>
                                        void patchMeta({
                                            cover_color: color,
                                            view_props: { ...page.view_props, cover_image_url: null },
                                        })
                                    }
                                    onCoverImageChange={(url) =>
                                        void patchMeta({
                                            cover_color: null,
                                            view_props: {
                                                ...page.view_props,
                                                cover_image_url: url,
                                                cover_position: 50,
                                            },
                                        })
                                    }
                                    onCoverWidthChange={(width) =>
                                        void patchMeta({
                                            view_props: { ...page.view_props, cover_width: width },
                                        })
                                    }
                                    onCoverPositionChange={(position) =>
                                        void patchMeta({
                                            view_props: { ...page.view_props, cover_position: position },
                                        })
                                    }
                                    onAssetUploaded={(asset) =>
                                        setAssets((prev) => [asset, ...prev.filter((a) => a.id !== asset.id)])
                                    }
                                    onTitleAlignChange={(align) =>
                                        void patchMeta({ view_props: { ...page.view_props, title_align: align } })
                                    }
                                    onPageWidthChange={(nextWidth) =>
                                        void patchMeta({
                                            view_props: {
                                                ...page.view_props,
                                                page_width: nextWidth,
                                                full_width: nextWidth === 'max',
                                            },
                                        })
                                    }
                                    onBannerStatusChange={(nextStatus) =>
                                        void patchMeta({
                                            view_props: { ...page.view_props, banner_status: nextStatus },
                                        })
                                    }
                                    onCompactDensityChange={(nextCompact) =>
                                        void patchMeta({
                                            view_props: { ...page.view_props, compact_density: nextCompact },
                                        })
                                    }
                                    onStartApproval={() => setApprovalsOpen(true)}
                                    onOpenInfo={() => setPaneTab('info')}
                                    onOpenHistory={() => setPaneTab('versions')}
                                />
                            )}

                            <div
                                className={`${fillsPage ? 'flex min-h-[420px] w-full flex-1 flex-col' : `${contentWidth} pb-24`} ${
                                    compactDensity
                                        ? 'text-[13.5px] leading-snug [&_.doc-prose]:text-[13.5px] [&_.doc-prose]:leading-relaxed'
                                        : ''
                                }`}
                            >
                                {isRichDoc &&
                                    viewMode === 'rich' &&
                                    !requireChangeRequests &&
                                    suggestions.length > 0 && (
                                        <div className="mb-3 flex justify-end" data-print-hidden>
                                            <SuggestionReviewBar
                                                pageId={page.id}
                                                mode={editorMode}
                                                onModeChange={(m) => void handleEditorModeChange(m)}
                                                showModeToggle={false}
                                                canEdit={effectiveCanEdit}
                                                canSuggest={canSuggest}
                                                isLocked={Boolean(page.is_locked || page.archived_at)}
                                                suggestions={suggestions}
                                                onDecisionApplied={async (result) => {
                                                    if (
                                                        result.contentVersion &&
                                                        result.contentVersion > versionRef.current
                                                    ) {
                                                        versionRef.current = result.contentVersion;
                                                    }
                                                    if (collabBridgeRef.current) {
                                                        await collabBridgeRef.current.resync();
                                                    } else if (editorRef.current) {
                                                        let nextDoc = editorRef.current.getJSON() as TipTapDoc;
                                                        for (const sid of result.suggestionIds) {
                                                            nextDoc = applySuggestionDecisionToDoc(
                                                                nextDoc,
                                                                sid,
                                                                result.decision,
                                                            );
                                                        }
                                                        editorRef.current.commands.setContent(
                                                            normalizeDocContent(nextDoc),
                                                            {
                                                                emitUpdate: false,
                                                            },
                                                        );
                                                        setSuggestions(extractSuggestionsFromDoc(nextDoc));
                                                    }
                                                }}
                                                onError={(msg) => toast.error(msg)}
                                            />
                                        </div>
                                    )}
                                {contentType === 'folder' ? (
                                    <FolderView
                                        folderId={page.id}
                                        tree={tree}
                                        canCreate={permissions.canCreate}
                                        onCreateChild={(parentId, opts) => void createPage({ parentId, ...opts })}
                                    />
                                ) : contentType === 'database' ? (
                                    <div className="mt-6" data-testid="doc-database-view">
                                        {databaseId ? (
                                            <InlineDatabaseView
                                                key={databaseId}
                                                asPage
                                                databaseId={databaseId}
                                                viewId={shownDatabaseView()}
                                                onViewChange={showDatabaseView}
                                                isEditable={effectiveEditable}
                                            />
                                        ) : (
                                            <p className="rounded-lg border border-dashed border-[var(--border-default)] p-6 text-center text-sm text-[var(--text-muted)]">
                                                {t('docs.errors.generic')}
                                            </p>
                                        )}
                                    </div>
                                ) : isDesign ? (
                                    <Suspense fallback={<DesignOpening isSlides={contentType === 'presentation'} />}>
                                        <DocsDesign
                                            key={page.id}
                                            pageId={page.id}
                                            isSlides={contentType === 'presentation'}
                                            editable={effectiveCanEdit}
                                            canExport={permissions.canExport !== false}
                                            aiEnabled={!isGuest && docs.aiEnabled === true}
                                            onStatusChange={setSyncStatus}
                                            onFileActions={setFileActions}
                                        />
                                    </Suspense>
                                ) : contentType === 'interface' ? (
                                    <Suspense fallback={<DesignOpening />}>
                                        <DocsInterface
                                            key={page.id}
                                            pageId={page.id}
                                            title={title}
                                            editable={effectiveCanEdit}
                                            userId={currentUserId ?? 0}
                                            userName={props.auth?.user?.name ?? ''}
                                            comments={{
                                                threads: comments.flatMap(
                                                    ({
                                                        anchor_id,
                                                        parent_comment_id,
                                                        resolved_at,
                                                        author,
                                                        body_text,
                                                    }) =>
                                                        anchor_id && !parent_comment_id && !resolved_at
                                                            ? {
                                                                  anchorId: anchor_id,
                                                                  author: author?.name ?? '',
                                                                  text: body_text ?? '',
                                                              }
                                                            : [],
                                                ),
                                                active: activeAnchorId,
                                                canAdd: permissions.canComment,
                                                located: locatedPin,
                                                onOpen: focusThread,
                                                onAdd: (anchorId, quote) => {
                                                    setPendingAnchor({ anchorId, quote, from: 0, to: 0 });
                                                    setActiveAnchorId(anchorId);
                                                    setCommentsOpen(true);
                                                },
                                            }}
                                            onStatusChange={setSyncStatus}
                                            onFileActions={setFileActions}
                                        />
                                    </Suspense>
                                ) : isWhiteboard ? (
                                    <DocsWhiteboard
                                        key={page.id}
                                        pageId={page.id}
                                        title={page.title}
                                        header={header}
                                        editable={effectiveCanEdit}
                                        project={docs.project ?? null}
                                        onSaved={(saved) => setPage((prev) => ({ ...prev, ...saved.page }))}
                                    />
                                ) : contentType === 'spreadsheet' ? (
                                    <DocsSpreadsheet
                                        key={page.id}
                                        pageId={page.id}
                                        title={title}
                                        editable={effectiveCanEdit}
                                        onSaved={(saved) => setPage((prev) => ({ ...prev, ...saved }))}
                                        onStatusChange={setSyncStatus}
                                        onFileActions={setFileActions}
                                    />
                                ) : contentType === 'smart_link' ? (
                                    <SmartLinkView
                                        externalUrl={smartLinkUrl}
                                        editable={effectiveEditable}
                                        onSaveUrl={async (nextUrl) => {
                                            await patchMeta({
                                                properties: { ...page.properties, external_url: nextUrl },
                                            });
                                        }}
                                    />
                                ) : (
                                    <div
                                        className={`mt-4 ${
                                            viewMode === 'split'
                                                ? 'grid grid-cols-1 items-start gap-4 lg:grid-cols-2'
                                                : ''
                                        }`}
                                    >
                                        {viewMode !== 'rich' && (
                                            <Suspense
                                                fallback={
                                                    <div className="space-y-2 rounded-lg border border-[var(--border-default)] p-4">
                                                        <Skeleton className="h-6 w-48" />
                                                        <Skeleton className="h-64 w-full" />
                                                    </div>
                                                }
                                            >
                                                <MarkdownSourceEditor
                                                    value={sourceMarkdown}
                                                    onChange={handleSourceChange}
                                                    editable={effectiveEditable}
                                                    pages={tree}
                                                    currentPageId={page.id}
                                                />
                                            </Suspense>
                                        )}
                                        <div className={viewMode === 'source' ? 'hidden' : 'min-w-0'}>
                                            {!isGuest && (
                                                <FreshnessBanner
                                                    key={page.id}
                                                    pageId={page.id}
                                                    updatedAt={docs.page.updated_at}
                                                    onAiUpdate={
                                                        effectiveCanEdit && docs.aiEnabled && viewMode === 'rich'
                                                            ? updateWithAi
                                                            : undefined
                                                    }
                                                />
                                            )}
                                            <DocumentEditor
                                                pageId={page.id}
                                                emptyState={
                                                    editorMode !== 'editing'
                                                        ? undefined
                                                        : (editor) => (
                                                              <EmptyPageStarters
                                                                  pageId={page.id}
                                                                  onWrite={() => editor.commands.focus('end')}
                                                                  onFill={(content, template, customTitle) => {
                                                                      editor
                                                                          .chain()
                                                                          .focus()
                                                                          .setContent(content, { emitUpdate: true })
                                                                          .run();
                                                                      const name = customTitle || template.name;
                                                                      if (isUntitled(titleRef.current) && name)
                                                                          handleTitleChange(name);
                                                                  }}
                                                                  onImport={
                                                                      isGuest ? undefined : () => setImportOpen(true)
                                                                  }
                                                                  onAskAi={
                                                                      !isGuest && docs.aiEnabled !== false
                                                                          ? () => setAiDrawerOpen(true)
                                                                          : undefined
                                                                  }
                                                              />
                                                          )
                                                }
                                                initialContent={docs.page.content_json}
                                                editable={effectiveEditable}
                                                pages={tree}
                                                canComment={permissions.canComment}
                                                canCreateIssue={effectiveCanEdit}
                                                focusMode={focusMode}
                                                editorMode={editorMode}
                                                aiEnabled={!isGuest && Boolean(docs.aiEnabled)}
                                                spaceId={page.space_id ?? undefined}
                                                pageTitle={docs.page.title}
                                                toolbarContainer={
                                                    toolbarPinned
                                                        ? viewMode === 'source'
                                                            ? null
                                                            : toolbarHost
                                                        : undefined
                                                }
                                                toolbarPinned={toolbarPinned}
                                                onToggleToolbarPin={toggleToolbarPin}
                                                onOpenHistory={() => {
                                                    setFocusMode(false);
                                                    setPaneTab('versions');
                                                }}
                                                currentUser={
                                                    props.auth?.user
                                                        ? { id: props.auth.user.id, name: props.auth.user.name }
                                                        : null
                                                }
                                                collabPlugins={collabPlugins}
                                                onChange={handleEditorChange}
                                                onEditorReady={(ed) => {
                                                    editorRef.current = ed;
                                                }}
                                                onAddComment={handleAddComment}
                                                onCreateIssue={(sel) => setConvertSelection(sel)}
                                                onCommentAnchorClick={focusThread}
                                                onAssetUploaded={(asset) => setAssets((prev) => [asset, ...prev])}
                                            />
                                        </div>
                                    </div>
                                )}
                                {isRichDoc && !focusMode && (
                                    <PageFooterBar
                                        pageId={page.id}
                                        labels={page.labels}
                                        orgLabels={orgLabels}
                                        canEdit={canEdit}
                                        canComment={permissions.canComment}
                                        commentCount={openComments}
                                        currentUser={
                                            props.auth?.user
                                                ? {
                                                      name: props.auth.user.name,
                                                      avatar_url: props.auth.user.avatar_url,
                                                  }
                                                : null
                                        }
                                        onAttachLabel={(input) => void attachLabel(input)}
                                        onDetachLabel={(id) => void detachLabel(id)}
                                        onCommentCreated={(created) => setComments((prev) => [...prev, created])}
                                        onOpenComments={() => setCommentsOpen(true)}
                                    />
                                )}
                            </div>
                        </div>
                        {!focusMode && !fillsPage && (
                            <PageFloatingControls
                                paneOpen={paneOpen}
                                paneTab={paneTab}
                                commentCount={openComments}
                                aiEnabled={!isGuest && docs.aiEnabled !== false}
                                onSelectPaneTab={(target) => {
                                    if (paneOpen && paneTab === target) {
                                        togglePane();
                                    } else {
                                        setPaneTab(target);
                                    }
                                }}
                                onOpenComments={() => setCommentsOpen(true)}
                                onOpenAiAssistant={
                                    !isGuest && docs.aiEnabled !== false ? () => setAiDrawerOpen(true) : undefined
                                }
                            />
                        )}
                    </div>
                    {sidePane && !focusMode && (
                        <SidePagePane
                            pageId={sidePane.pageId}
                            pages={tree}
                            currentPageId={page.id}
                            spaceId={space.id}
                            onSelect={(pageId) => setSidePane({ pageId })}
                            onClose={() => setSidePane(null)}
                        />
                    )}

                    {paneOpen && !focusMode && (
                        <RightNavigationPane
                            tab={paneTab}
                            onTabChange={setPaneTab}
                            onClose={togglePane}
                            outline={<OutlineTab headings={headings} />}
                            info={
                                <DocumentInfoTab
                                    page={page}
                                    stats={stats}
                                    contributors={docs.contributors}
                                    orgLabels={orgLabels}
                                    canEdit={canEdit}
                                    linkedIssues={links.issues.map((issue) => issuePreviews[issue.key] ?? issue)}
                                    backlinks={links.backlinks}
                                    forwardLinks={links.forward_links}
                                    onAttachLabel={(input) => void attachLabel(input)}
                                    onDetachLabel={(id) => void detachLabel(id)}
                                    onUpdateProperties={handleUpdateProperties}
                                />
                            }
                            assets={
                                <AssetsTab
                                    pageId={page.id}
                                    assets={assets}
                                    canEdit={canEdit}
                                    onAssetsChange={setAssets}
                                />
                            }
                            versions={
                                <VersionHistoryTab
                                    pageId={page.id}
                                    versions={versions}
                                    canEdit={canEdit}
                                    onVersionsChange={setVersions}
                                    onRestored={handleRestored}
                                />
                            }
                        />
                    )}
                </div>
            </DocEditorContext.Provider>

            <PageCommentsDrawer
                open={commentsOpen}
                onOpenChange={(open) => {
                    setCommentsOpen(open);
                    if (!open) setPendingAnchor(null);
                }}
                pageId={page.id}
                comments={comments}
                onCommentsChange={setComments}
                canComment={permissions.canComment}
                currentUserId={currentUserId}
                pendingAnchor={pendingAnchor}
                onClearPendingAnchor={() => setPendingAnchor(null)}
                onAnchorCommentCreated={handleAnchorCreated}
                activeAnchorId={activeAnchorId}
                onLocateAnchor={locateAnchor}
                onDesign={contentType === 'interface'}
            />

            <SharePageModal
                open={shareOpen}
                onOpenChange={setShareOpen}
                page={page}
                shares={shares}
                projectRoles={docs.projectRoles}
                groups={docs.groups ?? []}
                restrictedAncestor={restrictedAncestor}
                initialPublicLinks={docs.publicLinks ?? []}
                allowPublicLinks={space.settings?.allow_public_links !== false}
                canManage={permissions.canManage}
                isGuest={isGuest}
                onAccessChange={(updated) => {
                    setPage((prev) => ({ ...prev, access: updated.access }));
                    setTree((prev) =>
                        prev.map((item) => (item.id === page.id ? { ...item, access: updated.access } : item)),
                    );
                }}
                onSharesChange={setShares}
            />

            {approvedVersion && (
                <SubmittedVersionDialog
                    pageId={page.id}
                    versionId={approvedVersion.id}
                    versionNumber={approvedVersion.version_number}
                    view={approvedView}
                    onViewChange={setApprovedView}
                    hasNewerChanges={!latestApproved}
                />
            )}

            <PageApprovalPanel
                open={approvalsOpen}
                onOpenChange={(open) => {
                    setApprovalsOpen(open);
                    if (!open) setPublishDraft(null);
                }}
                page={page}
                currentUserId={currentUserId}
                canManage={permissions.canManage}
                isGuest={isGuest}
                defaultVerifyDays={space.settings?.default_verify_days ?? 90}
                initialApproval={approval}
                publish={publishNeedsApproval ? (publishDraft ?? pendingPublish) : null}
                onPageGovernanceUpdated={(patch, next) => {
                    if (next !== undefined) setApproval(next);
                    setPage((prev) => ({
                        ...prev,
                        ...patch,
                        published_at:
                            prev.published_at ??
                            (prev.content_type === 'blog_post' ? next?.publish?.published_at : null),
                    }));
                    setTree((prev) =>
                        prev.map((item) =>
                            item.id === page.id
                                ? {
                                      ...item,
                                      ...(patch.approval_status ? { approval_status: patch.approval_status } : {}),
                                      ...(patch.verification_status
                                          ? { verification_status: patch.verification_status }
                                          : {}),
                                  }
                                : item,
                        ),
                    );
                }}
            />

            <SpaceSettingsModal open={docsSettingsOpen} onOpenChange={setDocsSettingsOpen} space={space} tree={tree} />

            <MovePageModal
                open={moveOpen}
                onOpenChange={setMoveOpen}
                page={page}
                currentTree={tree}
                spaces={docs.spaces ?? []}
            />

            <Dialog open={duplicateOpen} onOpenChange={setDuplicateOpen}>
                <DialogContent className="max-w-md" data-testid="header-duplicate-page-modal">
                    <DialogHeader>
                        <DialogTitle>{t('docs.header.duplicateTitle')}</DialogTitle>
                        <DialogDescription>{t('docs.header.duplicateDesc')}</DialogDescription>
                    </DialogHeader>
                    <form onSubmit={(e) => void handleDuplicateSubmit(e)} className="space-y-3">
                        <div className="space-y-1">
                            <Label htmlFor="header-duplicate-title">{t('docs.banner.titleLabel')}</Label>
                            <Input
                                id="header-duplicate-title"
                                value={duplicateTitle}
                                maxLength={500}
                                onChange={(e) => setDuplicateTitle(e.target.value)}
                                data-testid="header-duplicate-title-input"
                            />
                        </div>
                        <div className="flex items-center justify-between rounded-md border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 py-2">
                            <span className="text-xs font-medium text-[var(--text-primary)]">
                                {t('docs.header.duplicateSubpages')}
                            </span>
                            <Switch
                                checked={duplicateSubpages}
                                onCheckedChange={setDuplicateSubpages}
                                aria-label={t('docs.header.duplicateSubpages')}
                                data-testid="header-duplicate-subpages-switch"
                            />
                        </div>
                        <div className="flex justify-end gap-2">
                            <Button type="button" variant="ghost" onClick={() => setDuplicateOpen(false)}>
                                {t('common.cancel')}
                            </Button>
                            <Button type="submit" disabled={duplicating} data-testid="header-duplicate-submit">
                                {t('docs.tree.duplicate')}
                            </Button>
                        </div>
                    </form>
                </DialogContent>
            </Dialog>

            <ExportPageModal open={exportOpen} onOpenChange={setExportOpen} pageId={page.id} />

            <PageImportModal
                open={importOpen}
                onOpenChange={setImportOpen}
                space={space}
                spaceId={space.id}
                spaceKey={space.key}
                tree={tree}
                initialParentId={page.id}
            />

            <ConvertSelectionToIssueModal
                open={convertSelection !== null}
                onOpenChange={(open) => !open && setConvertSelection(null)}
                pageId={page.id}
                selectionText={convertSelection?.text ?? ''}
                defaultProjectId={page.project_id}
                onCreated={handleIssueCreated}
            />

            <ChangeRequestPanel
                open={changeRequestsOpen}
                onOpenChange={setChangeRequestsOpen}
                page={{
                    id: page.id,
                    title,
                    content_version: page.content_version,
                    is_locked: page.is_locked,
                    is_archived: Boolean(page.archived_at),
                    locked_at: null,
                    archived_at: page.archived_at,
                    content_json: (editorRef.current?.getJSON() as Record<string, unknown>) ?? page.content_json,
                    can: {
                        edit: canEdit,
                        approve: Boolean(permissions.canApproveChangeRequests ?? permissions.canManage),
                        merge_change_requests: Boolean(permissions.canApproveChangeRequests ?? permissions.canManage),
                    },
                }}
                canEdit={canEdit}
                canApproveOrMerge={Boolean(permissions.canApproveChangeRequests ?? permissions.canManage)}
                isGuest={isGuest}
                currentUserId={currentUserId ?? undefined}
                onPageMerged={() => {
                    if (collabBridgeRef.current && viewModeRef.current === 'rich') {
                        void collabBridgeRef.current.resync();
                    } else {
                        void fetchLatest(true);
                    }
                    setChangeRequestCount((c) => Math.max(0, c - 1));
                }}
            />

            {issueDraftsOpen && (
                <PageIssueDraftsDialog
                    onOpenChange={setIssueDraftsOpen}
                    pageId={page.id}
                    defaultProjectId={page.project_id ?? docs.project?.id ?? null}
                    onCreated={(created) => {
                        created.forEach(showNewIssue);
                        const editor = editorRef.current;
                        if (!editor) return;
                        setEditorMode('editing');
                        editor
                            .chain()
                            .focus('end')
                            .insertContent([
                                {
                                    type: 'heading',
                                    attrs: { level: 2 },
                                    content: [{ type: 'text', text: t('docs.issueDrafts.heading') }],
                                },
                                ...created.map((result) => ({
                                    type: 'paragraph',
                                    content: [
                                        {
                                            type: 'issueEmbed',
                                            attrs: { issue_id: result.issue_id, issue_key: result.issue_key },
                                        },
                                    ],
                                })),
                            ])
                            .run();
                    }}
                />
            )}

            {meetingOpen && (
                <MeetingNotesDialog
                    open
                    onOpenChange={setMeetingOpen}
                    pageId={page.id}
                    spaceId={page.space_id ?? undefined}
                    defaultProjectId={page.project_id ?? docs.project?.id ?? null}
                    onInsert={(markdown) => {
                        const editor = editorRef.current;
                        if (!editor) return;
                        setEditorMode('editing');
                        const blocks = markdownToTipTap(markdown).content ?? [];
                        editor.chain().focus('end').insertContent(blocks).run();
                    }}
                />
            )}

            {!isGuest && aiDrawerOpen && (
                <Suspense fallback={null}>
                    <DocsAiAssistantDrawer
                        open={aiDrawerOpen}
                        onOpenChange={setAiDrawerOpen}
                        aiEnabled={docs.aiEnabled !== false}
                        spaceId={space.id ?? null}
                        projectId={page.project_id ?? docs.project?.id ?? null}
                        page={{
                            id: page.id,
                            title,
                            project_id: page.project_id ?? docs.project?.id ?? null,
                            url: page.url,
                        }}
                        versions={versions}
                        canCreateMemory={Boolean(
                            !isGuest && (page.project_id ?? docs.project?.id) && permissions.canEdit,
                        )}
                    />
                </Suspense>
            )}

            <AlertDialog open={deleteOpen} onOpenChange={setDeleteOpen}>
                <AlertDialogContent>
                    <AlertDialogHeader>
                        <AlertDialogTitle>{t('docs.header.deleteTitle')}</AlertDialogTitle>
                        <AlertDialogDescription>
                            {t('docs.header.deleteDesc', { title: title || t('docs.untitled') })}
                        </AlertDialogDescription>
                    </AlertDialogHeader>
                    <AlertDialogFooter>
                        <AlertDialogCancel>{t('common.cancel')}</AlertDialogCancel>
                        <AlertDialogAction onClick={() => void deletePage()} data-testid="page-delete-confirm">
                            {t('common.delete')}
                        </AlertDialogAction>
                    </AlertDialogFooter>
                </AlertDialogContent>
            </AlertDialog>

            <Dialog open={namedVersionOpen} onOpenChange={setNamedVersionOpen}>
                <DialogContent className="max-w-md" data-testid="named-version-modal">
                    <DialogHeader>
                        <DialogTitle>{t('docs.publish.dialogTitle')}</DialogTitle>
                        <DialogDescription>{t('docs.publish.dialogDesc')}</DialogDescription>
                    </DialogHeader>
                    <form
                        className="space-y-3"
                        onSubmit={(e) => {
                            e.preventDefault();
                            void handlePublishUpdate(namedVersionForm.notifyWatchers, {
                                versionName: namedVersionForm.name,
                                versionNote: namedVersionForm.note,
                            }).then((ok) => {
                                if (ok) setNamedVersionOpen(false);
                            });
                        }}
                    >
                        <div className="space-y-1">
                            <Label htmlFor="named-version-name">{t('docs.publish.versionNameLabel')}</Label>
                            <Input
                                id="named-version-name"
                                maxLength={160}
                                placeholder={t('docs.publish.versionNamePlaceholder')}
                                value={namedVersionForm.name}
                                onChange={(e) => setNamedVersionForm((f) => ({ ...f, name: e.target.value }))}
                                data-testid="named-version-name-input"
                            />
                        </div>
                        <div className="space-y-1">
                            <Label htmlFor="named-version-note">{t('docs.publish.versionNoteLabel')}</Label>
                            <Textarea
                                id="named-version-note"
                                maxLength={2000}
                                rows={3}
                                placeholder={t('docs.publish.versionNotePlaceholder')}
                                value={namedVersionForm.note}
                                onChange={(e) => setNamedVersionForm((f) => ({ ...f, note: e.target.value }))}
                                data-testid="named-version-note-input"
                            />
                        </div>
                        <div className="flex items-start justify-between gap-3 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-3">
                            <div className="min-w-0">
                                <p className="text-xs font-medium text-[var(--text-primary)]">
                                    {t('docs.publish.notifyWatchersLabel')}
                                </p>
                                <p className="text-[11px] text-[var(--text-muted)]">
                                    {t('docs.publish.notifyWatchersHint')}
                                </p>
                            </div>
                            <Switch
                                checked={namedVersionForm.notifyWatchers}
                                onCheckedChange={(checked) =>
                                    setNamedVersionForm((f) => ({ ...f, notifyWatchers: checked }))
                                }
                                data-testid="named-version-notify-switch"
                            />
                        </div>
                        <div className="flex flex-col-reverse gap-2 sm:flex-row sm:justify-end">
                            <Button type="button" variant="ghost" onClick={() => setNamedVersionOpen(false)}>
                                {t('common.cancel')}
                            </Button>
                            <Button type="submit" disabled={publishBusy} data-testid="named-version-submit">
                                {publishBusy ? t('docs.publish.updating') : t('docs.publish.publishAction')}
                            </Button>
                        </div>
                    </form>
                </DialogContent>
            </Dialog>

            <Dialog open={templateOpen} onOpenChange={setTemplateOpen}>
                <DialogContent className="max-w-md" data-testid="save-template-modal">
                    <DialogHeader>
                        <DialogTitle>{t('docs.templates.saveAs')}</DialogTitle>
                        <DialogDescription>{t('docs.templates.saveAsDesc')}</DialogDescription>
                    </DialogHeader>
                    <div className="space-y-3">
                        <div className="space-y-1">
                            <Label htmlFor="template-name">{t('common.name')}</Label>
                            <Input
                                id="template-name"
                                value={templateForm.name}
                                maxLength={160}
                                onChange={(e) => setTemplateForm((f) => ({ ...f, name: e.target.value }))}
                            />
                        </div>
                        <div className="space-y-1">
                            <Label htmlFor="template-desc">{t('common.description')}</Label>
                            <Textarea
                                id="template-desc"
                                value={templateForm.description}
                                maxLength={500}
                                onChange={(e) => setTemplateForm((f) => ({ ...f, description: e.target.value }))}
                            />
                        </div>
                        <div className="space-y-1">
                            <Label htmlFor="template-category">{t('docs.templates.category')}</Label>
                            <Input
                                id="template-category"
                                value={templateForm.category}
                                maxLength={64}
                                onChange={(e) => setTemplateForm((f) => ({ ...f, category: e.target.value }))}
                            />
                        </div>
                        <div className="flex justify-end gap-2">
                            <Button type="button" variant="ghost" onClick={() => setTemplateOpen(false)}>
                                {t('common.cancel')}
                            </Button>
                            <Button
                                type="button"
                                onClick={() => void saveTemplate()}
                                data-testid="save-template-submit"
                            >
                                {t('common.save')}
                            </Button>
                        </div>
                    </div>
                </DialogContent>
            </Dialog>
        </DocsLayout>
    );
}
