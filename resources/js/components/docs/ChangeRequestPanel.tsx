import { useEcho } from '@laravel/echo-react';
import {
    AlertTriangle,
    ArrowLeft,
    CheckCircle2,
    Columns2,
    GitMerge,
    GitPullRequest,
    Lock,
    MessageSquare,
    Pencil,
    Plus,
    Rows2,
    Send,
    XCircle,
} from 'lucide-react';
import type { Plugin } from '@tiptap/pm/state';
import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { toast } from 'sonner';

import { showUnsentDropped } from '@/components/docs/unsentDroppedToast';
import type { CollabConnectionStatus, YjsBridgeInstance } from '@/components/editor/collab/yjsBridge';
import { DocumentEditor } from '@/components/editor/DocumentEditor';
import { TipTapEditor } from '@/components/editor/TipTapEditor';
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
import { Avatar, AvatarFallback, AvatarImage } from '@/components/ui/avatar';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Sheet, SheetContent, SheetDescription, SheetHeader, SheetTitle } from '@/components/ui/sheet';
import { Skeleton } from '@/components/ui/skeleton';
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs';
import { Textarea } from '@/components/ui/textarea';
import { useTranslation } from '@/i18n';
import { docsRequest } from '@/lib/docsApi';
import { cn } from '@/lib/utils';
import type { PageTreeItem, TipTapDoc } from '@/types/docs';

export type ChangeRequestStatus = 'open' | 'approved' | 'merged' | 'closed';

export interface ChangeRequestUserSummary {
    id: number;
    name: string;
    email?: string | null;
    avatar_url?: string | null;
}

export interface ChangeRequestDiffSegment {
    kind: 'unchanged' | 'added' | 'removed';
    text: string;
}

export interface ChangeRequestDiffBlock {
    kind: 'unchanged' | 'added' | 'removed' | 'modified';
    node_type: string;
    old_text?: string | null;
    new_text?: string | null;
    inline_diff: ChangeRequestDiffSegment[];
}

export interface ChangeRequestDiffResult {
    title_changed: boolean;
    old_title: string;
    new_title: string;
    blocks: ChangeRequestDiffBlock[];
    added_count: number;
    removed_count: number;
    modified_count: number;
    unchanged_count: number;
}

export interface PageChangeRequestCommentDto {
    id: number;
    change_request_id: number;
    author_id: number;
    author: ChangeRequestUserSummary;
    body: string;
    created_at: string;
    updated_at: string;
}

export interface PageChangeRequestSummaryDto {
    id: number;
    organization_id: number;
    space_id: number;
    page_id: number;
    title: string;
    description: string | null;
    status: ChangeRequestStatus;
    base_content_version: number;
    stale_base: boolean;
    draft_title: string;
    draft_version: number;
    author_id: number;
    author: ChangeRequestUserSummary;
    reviewer_id: number | null;
    reviewer: ChangeRequestUserSummary | null;
    merged_by_id: number | null;
    merger: ChangeRequestUserSummary | null;
    merged_version_id: number | null;
    approved_at: string | null;
    merged_at: string | null;
    closed_at: string | null;
    created_at: string;
    updated_at: string;
}

export interface PageChangeRequestDetailDto extends PageChangeRequestSummaryDto {
    base_content_json: Record<string, unknown>;
    draft_content_json: Record<string, unknown>;
    live_content_version: number;
    diff: ChangeRequestDiffResult;
    comments: PageChangeRequestCommentDto[];
}

export interface ChangeRequestPageContext {
    id: number;
    title: string;
    content_version?: number;
    is_locked?: boolean;
    is_archived?: boolean;
    locked_at?: string | null;
    archived_at?: string | null;
    content_json?: Record<string, unknown> | null;
    can?: {
        edit?: boolean;
        approve?: boolean;
        merge_change_requests?: boolean;
    };
}

export interface ChangeRequestPanelProps {
    open: boolean;
    onOpenChange: (open: boolean) => void;
    page: ChangeRequestPageContext;
    pages?: PageTreeItem[];
    canEdit?: boolean;
    canApproveOrMerge?: boolean;
    isGuest?: boolean;
    currentUser?: { id: number; name: string; avatar_url?: string | null } | null;
    currentUserId?: number;
    initialChangeRequestId?: number | null;
    onPageMerged?: (payload: {
        merged_version_id?: number;
        merged_version_number?: number;
        page?: Record<string, unknown>;
    }) => void;
}

interface PageChangeRequestUpdatedEvent {
    page_id: number;
    change_request_id: number;
    status: string;
    actor_id: number;
}

interface MergeResponsePayload {
    change_request?: PageChangeRequestDetailDto;
    page?: Record<string, unknown>;
    merged_version_id?: number;
    merged_version_number?: number;
    conflict?: boolean;
    stale_base?: boolean;
    current_version?: number;
    base_content_version?: number;
    message?: string;
}

function getInitials(name: string): string {
    return name
        .split(' ')
        .map((part) => part[0] ?? '')
        .filter(Boolean)
        .slice(0, 2)
        .join('')
        .toUpperCase();
}

function formatDateTime(iso: string | null | undefined, locale: string): string {
    if (!iso) return '';
    try {
        return new Date(iso).toLocaleString(locale === 'vi' ? 'vi-VN' : 'en-US', {
            month: 'short',
            day: 'numeric',
            hour: '2-digit',
            minute: '2-digit',
        });
    } catch {
        return iso;
    }
}

function statusBadgeVariant(status: ChangeRequestStatus): 'primary' | 'success' | 'default' | 'outline' {
    switch (status) {
        case 'open':
            return 'primary';
        case 'approved':
            return 'success';
        case 'merged':
            return 'success';
        case 'closed':
            return 'outline';
    }
}

export function ChangeRequestPanel({
    open,
    onOpenChange,
    page,
    pages = [],
    canEdit,
    canApproveOrMerge,
    isGuest = false,
    currentUser = null,
    currentUserId,
    initialChangeRequestId = null,
    onPageMerged,
}: ChangeRequestPanelProps) {
    const { t, locale } = useTranslation();

    const effectiveCanEdit = canEdit ?? Boolean(page.can?.edit);
    const effectiveCanApproveOrMerge =
        !isGuest &&
        (canApproveOrMerge ?? Boolean(page.can?.approve ?? page.can?.merge_change_requests ?? effectiveCanEdit));
    const isArchived = Boolean(page.is_archived || page.archived_at);
    const isLocked = Boolean(page.is_locked || page.locked_at);
    const effectiveUserId = currentUser?.id ?? currentUserId;
    const collabUser = useMemo(
        () =>
            effectiveUserId !== undefined
                ? {
                      id: effectiveUserId,
                      name: currentUser?.name ?? 'Editor',
                      avatarUrl: currentUser?.avatar_url ?? null,
                  }
                : null,
        [effectiveUserId, currentUser?.name, currentUser?.avatar_url],
    );

    const [mode, setMode] = useState<'list' | 'create' | 'detail'>('list');
    const [statusFilter, setStatusFilter] = useState<'all' | ChangeRequestStatus>('all');
    const [items, setItems] = useState<PageChangeRequestSummaryDto[]>([]);
    const [loadingList, setLoadingList] = useState(false);

    const [selectedCr, setSelectedCr] = useState<PageChangeRequestDetailDto | null>(null);
    const [loadingDetail, setLoadingDetail] = useState(false);
    const [detailTab, setDetailTab] = useState<'diff' | 'draft' | 'discussion'>('diff');
    const [diffViewMode, setDiffViewMode] = useState<'inline' | 'split'>('inline');

    const [createTitle, setCreateTitle] = useState('');
    const [createDescription, setCreateDescription] = useState('');
    const [createDraftTitle, setCreateDraftTitle] = useState(page.title);
    const [createDraftDoc, setCreateDraftDoc] = useState<Record<string, unknown> | null>(
        page.content_json ?? { type: 'doc', content: [{ type: 'paragraph' }] },
    );
    const [creating, setCreating] = useState(false);

    const [editTitle, setEditTitle] = useState('');
    const [editDescription, setEditDescription] = useState('');
    const [editDraftTitle, setEditDraftTitle] = useState('');
    const [draftDirty, setDraftDirty] = useState(false);
    const [savingDraft, setSavingDraft] = useState(false);

    const crBridgeRef = useRef<YjsBridgeInstance | null>(null);
    const [crCollabPlugins, setCrCollabPlugins] = useState<Plugin[] | null>(null);
    const [crCollabStatus, setCrCollabStatus] = useState<CollabConnectionStatus>('disconnected');

    const [commentBody, setCommentBody] = useState('');
    const [postingComment, setPostingComment] = useState(false);

    const [acting, setActing] = useState<'approve' | 'merge' | 'close' | null>(null);
    const [confirmCloseOpen, setConfirmCloseOpen] = useState(false);
    const [staleConflict, setStaleConflict] = useState<{
        currentVersion: number;
        baseVersion: number;
    } | null>(null);

    const fetchList = useCallback(async () => {
        setLoadingList(true);
        const res = await docsRequest<{ change_requests: PageChangeRequestSummaryDto[] }>(
            'GET',
            `/docs/${page.id}/change-requests`,
        );
        setLoadingList(false);
        if (res.ok && res.data) {
            setItems(res.data.change_requests ?? []);
        } else if (!res.ok) {
            toast.error(res.message || t('docs.changeRequests.loadError'));
        }
    }, [page.id, t]);

    const loadDetail = useCallback(
        async (crId: number) => {
            setLoadingDetail(true);
            const res = await docsRequest<{ change_request: PageChangeRequestDetailDto }>(
                'GET',
                `/docs/${page.id}/change-requests/${crId}`,
            );
            setLoadingDetail(false);
            if (res.ok && res.data?.change_request) {
                const detail = res.data.change_request;
                setSelectedCr(detail);
                setEditTitle(detail.title);
                setEditDescription(detail.description ?? '');
                setEditDraftTitle(detail.draft_title);
                setDraftDirty(false);
                setMode('detail');
            } else {
                toast.error(res.message || t('docs.changeRequests.loadDetailError'));
            }
        },
        [page.id, t],
    );

    useEffect(() => {
        if (!open) return;
        void fetchList();
        if (initialChangeRequestId) {
            void loadDetail(initialChangeRequestId);
        } else {
            setMode('list');
        }
    }, [open, initialChangeRequestId, fetchList, loadDetail]);

    useEcho(`pages.${page.id}`, 'PageChangeRequestUpdated', (raw: unknown) => {
        if (!open) return;
        const payload = raw as PageChangeRequestUpdatedEvent;
        if (payload.page_id !== page.id) return;
        void fetchList();
        if (mode === 'detail' && selectedCr && payload.change_request_id === selectedCr.id && !draftDirty) {
            void loadDetail(selectedCr.id);
        }
    });

    const filteredItems = useMemo(() => {
        if (statusFilter === 'all') return items;
        return items.filter((item) => item.status === statusFilter);
    }, [items, statusFilter]);

    const openCreateView = () => {
        setCreateTitle('');
        setCreateDescription('');
        setCreateDraftTitle(page.title);
        setCreateDraftDoc(page.content_json ?? { type: 'doc', content: [{ type: 'paragraph' }] });
        setMode('create');
    };

    const handleCreate = async (e: React.FormEvent) => {
        e.preventDefault();
        if (!createTitle.trim()) {
            toast.error(t('docs.changeRequests.titleRequired'));
            return;
        }
        setCreating(true);
        const res = await docsRequest<{ change_request: PageChangeRequestDetailDto }>(
            'POST',
            `/docs/${page.id}/change-requests`,
            {
                title: createTitle.trim(),
                description: createDescription.trim() || null,
                draft_title: createDraftTitle.trim() || page.title,
                draft_content_json: createDraftDoc,
            },
        );
        setCreating(false);
        if (res.ok && res.data?.change_request) {
            toast.success(t('docs.changeRequests.created'));
            const detail = res.data.change_request;
            setSelectedCr(detail);
            setEditTitle(detail.title);
            setEditDescription(detail.description ?? '');
            setEditDraftTitle(detail.draft_title);
            setDraftDirty(false);
            setDetailTab('draft');
            setMode('detail');
            void fetchList();
        } else {
            toast.error(res.message || t('docs.changeRequests.createError'));
        }
    };

    const canEditSelectedDraft = useMemo(() => {
        if (!selectedCr) return false;
        if (isArchived || isLocked) return false;
        if (selectedCr.status !== 'open') return false;
        if (!effectiveCanEdit) return false;
        if (isGuest && effectiveUserId !== undefined && selectedCr.author_id !== effectiveUserId) {
            return false;
        }
        return true;
    }, [selectedCr, isArchived, isLocked, effectiveCanEdit, isGuest, effectiveUserId]);

    const canCloseSelected = useMemo(() => {
        if (!selectedCr || isArchived) return false;
        if (selectedCr.status !== 'open' && selectedCr.status !== 'approved') return false;
        if (effectiveCanApproveOrMerge) return true;
        return effectiveUserId !== undefined && selectedCr.author_id === effectiveUserId;
    }, [selectedCr, isArchived, effectiveCanApproveOrMerge, effectiveUserId]);

    useEffect(() => {
        const shouldConnect =
            open &&
            mode === 'detail' &&
            detailTab === 'draft' &&
            canEditSelectedDraft &&
            selectedCr !== null &&
            collabUser !== null;

        if (!shouldConnect || !selectedCr || !collabUser) {
            crBridgeRef.current?.destroy();
            crBridgeRef.current = null;
            setCrCollabPlugins(null);
            setCrCollabStatus('disconnected');
            return;
        }

        let cancelled = false;
        const crId = selectedCr.id;

        void import('@/components/editor/collab/yjsBridge').then(async ({ createYjsCollabBridge }) => {
            if (cancelled) return;
            const bridge = await createYjsCollabBridge({
                roomMode: 'change_request',
                pageId: page.id,
                changeRequestId: crId,
                user: collabUser,
                readOnly: false,
                onStatusChange: (next) => {
                    if (!cancelled) setCrCollabStatus(next);
                },
                onPluginsChange: (nextPlugins) => {
                    if (!cancelled) setCrCollabPlugins(nextPlugins);
                },
                onError: (msg) => {
                    if (!cancelled) toast.error(msg);
                },
                onUnsentDropped: (text) => showUnsentDropped(t, text),
            });

            if (cancelled) {
                bridge.destroy();
                return;
            }
            crBridgeRef.current = bridge;
            setCrCollabPlugins(bridge.plugins);
        });

        return () => {
            cancelled = true;
            crBridgeRef.current?.destroy();
            crBridgeRef.current = null;
            setCrCollabPlugins(null);
            setCrCollabStatus('disconnected');
        };
    }, [open, mode, detailTab, canEditSelectedDraft, selectedCr?.id, page.id, collabUser]);

    const handleSaveDraft = async () => {
        if (!selectedCr) return;
        setSavingDraft(true);
        await crBridgeRef.current?.flushNow();
        const res = await docsRequest<{ change_request: PageChangeRequestDetailDto }>(
            'PATCH',
            `/docs/${page.id}/change-requests/${selectedCr.id}`,
            {
                title: editTitle.trim(),
                description: editDescription.trim() ? editDescription.trim() : null,
                draft_title: editDraftTitle.trim() || selectedCr.draft_title,
            },
        );
        setSavingDraft(false);
        if (res.ok && res.data?.change_request) {
            const detail = res.data.change_request;
            setSelectedCr(detail);
            setEditTitle(detail.title);
            setEditDescription(detail.description ?? '');
            setEditDraftTitle(detail.draft_title);
            setDraftDirty(false);
            toast.success(t('docs.changeRequests.draftSaved'));
            void fetchList();
        } else {
            toast.error(res.message || t('docs.changeRequests.saveDraftError'));
        }
    };

    const handlePostComment = async (e: React.FormEvent) => {
        e.preventDefault();
        if (!selectedCr || !commentBody.trim()) return;
        setPostingComment(true);
        const res = await docsRequest<{ comment: PageChangeRequestCommentDto }>(
            'POST',
            `/docs/${page.id}/change-requests/${selectedCr.id}/comments`,
            { body: commentBody.trim() },
        );
        setPostingComment(false);
        if (res.ok && res.data?.comment) {
            setCommentBody('');
            setSelectedCr((prev) =>
                prev
                    ? {
                          ...prev,
                          comments: [...prev.comments, res.data!.comment],
                      }
                    : prev,
            );
        } else {
            toast.error(res.message || t('docs.changeRequests.commentError'));
        }
    };

    const handleApprove = async () => {
        if (!selectedCr) return;
        setActing('approve');
        await crBridgeRef.current?.flushNow();
        const res = await docsRequest<{ change_request: PageChangeRequestDetailDto }>(
            'POST',
            `/docs/${page.id}/change-requests/${selectedCr.id}/approve`,
        );
        setActing(null);
        if (res.ok && res.data?.change_request) {
            setSelectedCr(res.data.change_request);
            toast.success(t('docs.changeRequests.approvedSuccess'));
            void fetchList();
        } else {
            toast.error(res.message || t('docs.changeRequests.approveError'));
        }
    };

    const handleMerge = async (forceOverwrite = false) => {
        if (!selectedCr) return;
        setActing('merge');
        await crBridgeRef.current?.flushNow();
        const res = await docsRequest<MergeResponsePayload>(
            'POST',
            `/docs/${page.id}/change-requests/${selectedCr.id}/merge`,
            forceOverwrite ? { force_overwrite: true } : {},
        );
        setActing(null);

        if (res.status === 409 && res.data?.stale_base) {
            setStaleConflict({
                currentVersion: res.data.current_version ?? selectedCr.live_content_version,
                baseVersion: res.data.base_content_version ?? selectedCr.base_content_version,
            });
            return;
        }

        if (res.ok && res.data?.change_request) {
            setStaleConflict(null);
            setSelectedCr(res.data.change_request);
            toast.success(t('docs.changeRequests.mergedSuccess'));
            void fetchList();
            onPageMerged?.({
                merged_version_id: res.data.merged_version_id,
                merged_version_number: res.data.merged_version_number,
                page: res.data.page,
            });
        } else {
            toast.error(res.message || res.data?.message || t('docs.changeRequests.mergeError'));
        }
    };

    const handleClose = async () => {
        if (!selectedCr) return;
        setActing('close');
        const res = await docsRequest<{ change_request: PageChangeRequestDetailDto }>(
            'POST',
            `/docs/${page.id}/change-requests/${selectedCr.id}/close`,
        );
        setActing(null);
        setConfirmCloseOpen(false);
        if (res.ok && res.data?.change_request) {
            setSelectedCr(res.data.change_request);
            toast.success(t('docs.changeRequests.closedSuccess'));
            void fetchList();
        } else {
            toast.error(res.message || t('docs.changeRequests.closeError'));
        }
    };

    const renderDiff = (diff: ChangeRequestDiffResult) => {
        return (
            <div className="space-y-3">
                <div className="flex flex-wrap items-center justify-between gap-2">
                    <div className="flex flex-wrap items-center gap-1.5">
                        <span className="inline-flex items-center rounded-md bg-emerald-500/15 px-2 py-0.5 text-xs font-medium text-emerald-700 dark:text-emerald-300">
                            +{diff.added_count ?? 0} {t('docs.changeRequests.diffAdded')}
                        </span>
                        <span className="inline-flex items-center rounded-md bg-rose-500/15 px-2 py-0.5 text-xs font-medium text-rose-700 dark:text-rose-300">
                            -{diff.removed_count ?? 0} {t('docs.changeRequests.diffRemoved')}
                        </span>
                        <span className="inline-flex items-center rounded-md bg-amber-500/15 px-2 py-0.5 text-xs font-medium text-amber-700 dark:text-amber-300">
                            ~{diff.modified_count ?? 0} {t('docs.changeRequests.diffModified')}
                        </span>
                    </div>

                    <div className="inline-flex rounded-md border border-[var(--border-default)] bg-[var(--bg-subtle)] p-0.5">
                        <button
                            type="button"
                            onClick={() => setDiffViewMode('inline')}
                            className={cn(
                                'inline-flex cursor-pointer items-center gap-1 rounded px-2 py-1 text-xs font-medium transition-colors',
                                diffViewMode === 'inline'
                                    ? 'bg-[var(--bg-elevated)] text-[var(--text-primary)] shadow-2xs'
                                    : 'text-[var(--text-secondary)] hover:text-[var(--text-primary)]',
                            )}
                        >
                            <Rows2 className="h-3.5 w-3.5" />
                            {t('docs.changeRequests.diffInline')}
                        </button>
                        <button
                            type="button"
                            onClick={() => setDiffViewMode('split')}
                            className={cn(
                                'inline-flex cursor-pointer items-center gap-1 rounded px-2 py-1 text-xs font-medium transition-colors',
                                diffViewMode === 'split'
                                    ? 'bg-[var(--bg-elevated)] text-[var(--text-primary)] shadow-2xs'
                                    : 'text-[var(--text-secondary)] hover:text-[var(--text-primary)]',
                            )}
                        >
                            <Columns2 className="h-3.5 w-3.5" />
                            {t('docs.changeRequests.diffSplit')}
                        </button>
                    </div>
                </div>

                {diff.title_changed && (
                    <div className="rounded-lg border border-amber-500/30 bg-amber-500/10 p-3 text-xs">
                        <div className="mb-1 font-semibold text-amber-700 dark:text-amber-300">
                            {t('docs.changeRequests.titleChanged')}
                        </div>
                        <div className="flex flex-wrap items-center gap-2">
                            <span className="rounded bg-rose-500/15 px-1.5 py-0.5 text-rose-700 line-through dark:text-rose-300">
                                {diff.old_title}
                            </span>
                            <span className="text-[var(--text-muted)]">-&gt;</span>
                            <span className="rounded bg-emerald-500/15 px-1.5 py-0.5 font-medium text-emerald-700 dark:text-emerald-300">
                                {diff.new_title}
                            </span>
                        </div>
                    </div>
                )}

                {(!diff.blocks || diff.blocks.length === 0) && !diff.title_changed ? (
                    <div className="rounded-lg border border-dashed border-[var(--border-default)] p-6 text-center text-sm text-[var(--text-muted)]">
                        {t('docs.changeRequests.noDiffChanges')}
                    </div>
                ) : diffViewMode === 'inline' ? (
                    <div className="space-y-1.5 rounded-lg border border-[var(--border-default)] bg-[var(--bg-canvas)] p-3 text-sm">
                        {diff.blocks.map((block, idx) => {
                            if (block.kind === 'unchanged') {
                                return (
                                    <div key={idx} className="rounded px-2 py-1 text-[var(--text-secondary)]">
                                        {block.new_text || block.old_text || ' '}
                                    </div>
                                );
                            }
                            if (block.kind === 'added') {
                                return (
                                    <div
                                        key={idx}
                                        className="rounded border-l-2 border-emerald-500 bg-emerald-500/10 px-2.5 py-1 text-emerald-900 dark:text-emerald-200"
                                    >
                                        <span className="mr-1.5 font-mono text-xs text-emerald-600 dark:text-emerald-400">
                                            +
                                        </span>
                                        {block.new_text}
                                    </div>
                                );
                            }
                            if (block.kind === 'removed') {
                                return (
                                    <div
                                        key={idx}
                                        className="rounded border-l-2 border-rose-500 bg-rose-500/10 px-2.5 py-1 text-rose-900 line-through dark:text-rose-200"
                                    >
                                        <span className="mr-1.5 font-mono text-xs text-rose-600 dark:text-rose-400">
                                            -
                                        </span>
                                        {block.old_text}
                                    </div>
                                );
                            }
                            return (
                                <div
                                    key={idx}
                                    className="rounded border-l-2 border-amber-500 bg-amber-500/5 px-2.5 py-1 text-[var(--text-primary)]"
                                >
                                    {block.inline_diff && block.inline_diff.length > 0 ? (
                                        block.inline_diff.map((seg, segIdx) => {
                                            if (seg.kind === 'added') {
                                                return (
                                                    <span
                                                        key={segIdx}
                                                        className="rounded bg-emerald-500/20 px-0.5 text-emerald-800 dark:text-emerald-200"
                                                    >
                                                        {seg.text}
                                                    </span>
                                                );
                                            }
                                            if (seg.kind === 'removed') {
                                                return (
                                                    <span
                                                        key={segIdx}
                                                        className="rounded bg-rose-500/20 px-0.5 text-rose-800 line-through dark:text-rose-200"
                                                    >
                                                        {seg.text}
                                                    </span>
                                                );
                                            }
                                            return <span key={segIdx}>{seg.text}</span>;
                                        })
                                    ) : (
                                        <span>{block.new_text}</span>
                                    )}
                                </div>
                            );
                        })}
                    </div>
                ) : (
                    <div className="overflow-hidden rounded-lg border border-[var(--border-default)] bg-[var(--bg-canvas)] text-sm">
                        <div className="grid grid-cols-2 border-b border-[var(--border-default)] bg-[var(--bg-subtle)] text-xs font-semibold text-[var(--text-secondary)]">
                            <div className="border-r border-[var(--border-default)] px-3 py-2">
                                {t('docs.changeRequests.diffLiveColumn')}
                            </div>
                            <div className="px-3 py-2">{t('docs.changeRequests.diffDraftColumn')}</div>
                        </div>
                        <div className="divide-y divide-[var(--border-subtle)]">
                            {diff.blocks.map((block, idx) => (
                                <div key={idx} className="grid grid-cols-2">
                                    <div
                                        className={cn(
                                            'border-r border-[var(--border-default)] px-3 py-1.5 break-words',
                                            block.kind === 'removed' &&
                                                'bg-rose-500/10 text-rose-900 dark:text-rose-200',
                                            block.kind === 'modified' && 'bg-rose-500/5 text-[var(--text-primary)]',
                                            block.kind === 'added' &&
                                                'bg-[var(--bg-subtle)]/40 text-[var(--text-muted)]',
                                        )}
                                    >
                                        {block.old_text ?? (block.kind === 'added' ? '' : block.new_text)}
                                    </div>
                                    <div
                                        className={cn(
                                            'px-3 py-1.5 break-words',
                                            block.kind === 'added' &&
                                                'bg-emerald-500/10 text-emerald-900 dark:text-emerald-200',
                                            block.kind === 'modified' && 'bg-emerald-500/5 text-[var(--text-primary)]',
                                            block.kind === 'removed' &&
                                                'bg-[var(--bg-subtle)]/40 text-[var(--text-muted)]',
                                        )}
                                    >
                                        {block.new_text ?? (block.kind === 'removed' ? '' : block.old_text)}
                                    </div>
                                </div>
                            ))}
                        </div>
                    </div>
                )}
            </div>
        );
    };

    return (
        <>
            <Sheet open={open} onOpenChange={onOpenChange}>
                <SheetContent side="right" className="flex w-full flex-col gap-0 p-0 sm:max-w-[780px]">
                    <SheetHeader className="border-b border-[var(--border-default)] px-5 py-4">
                        <div className="flex items-center justify-between gap-2 pr-8">
                            <div className="flex min-w-0 items-center gap-2">
                                {mode !== 'list' && (
                                    <Button
                                        type="button"
                                        variant="ghost"
                                        size="icon"
                                        onClick={() => setMode('list')}
                                        aria-label={t('docs.changeRequests.backToList')}
                                    >
                                        <ArrowLeft className="h-4 w-4" />
                                    </Button>
                                )}
                                <GitPullRequest className="h-4 w-4 shrink-0 text-[var(--accent-fg)]" />
                                <SheetTitle className="truncate">
                                    {mode === 'create'
                                        ? t('docs.changeRequests.newTitle')
                                        : mode === 'detail' && selectedCr
                                          ? `#${selectedCr.id} ${selectedCr.title}`
                                          : t('docs.changeRequests.title')}
                                </SheetTitle>
                            </div>
                            {mode === 'list' && effectiveCanEdit && !isArchived && !isLocked && (
                                <Button type="button" size="sm" onClick={openCreateView}>
                                    <Plus className="h-3.5 w-3.5" />
                                    {t('docs.changeRequests.newButton')}
                                </Button>
                            )}
                        </div>
                        <SheetDescription className="truncate">{page.title}</SheetDescription>
                    </SheetHeader>

                    {mode === 'list' && (
                        <div className="flex min-h-0 flex-1 flex-col">
                            <div className="flex flex-wrap items-center gap-1.5 border-b border-[var(--border-subtle)] bg-[var(--bg-subtle)]/40 px-5 py-2.5">
                                {(['all', 'open', 'approved', 'merged', 'closed'] as const).map((statusKey) => (
                                    <button
                                        key={statusKey}
                                        type="button"
                                        onClick={() => setStatusFilter(statusKey)}
                                        className={cn(
                                            'cursor-pointer rounded-md px-2.5 py-1 text-xs font-medium transition-colors',
                                            statusFilter === statusKey
                                                ? 'bg-[var(--accent-primary)] text-white'
                                                : 'text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]',
                                        )}
                                    >
                                        {t(`docs.changeRequests.filter.${statusKey}`)}
                                    </button>
                                ))}
                            </div>

                            <div className="min-h-0 flex-1 overflow-y-auto p-5">
                                {loadingList ? (
                                    <div className="space-y-3">
                                        <Skeleton className="h-20 w-full rounded-lg" />
                                        <Skeleton className="h-20 w-full rounded-lg" />
                                        <Skeleton className="h-20 w-full rounded-lg" />
                                    </div>
                                ) : filteredItems.length === 0 ? (
                                    <div className="flex flex-col items-center justify-center rounded-xl border border-dashed border-[var(--border-default)] p-10 text-center">
                                        <GitPullRequest className="mb-3 h-8 w-8 text-[var(--text-muted)]" />
                                        <p className="text-sm font-medium text-[var(--text-primary)]">
                                            {t('docs.changeRequests.emptyTitle')}
                                        </p>
                                        <p className="mt-1 max-w-sm text-xs text-[var(--text-muted)]">
                                            {t('docs.changeRequests.emptyHint')}
                                        </p>
                                    </div>
                                ) : (
                                    <div className="space-y-2.5">
                                        {filteredItems.map((cr) => (
                                            <button
                                                key={cr.id}
                                                type="button"
                                                onClick={() => {
                                                    setDetailTab('diff');
                                                    void loadDetail(cr.id);
                                                }}
                                                className="w-full cursor-pointer rounded-lg border border-[var(--border-default)] bg-[var(--bg-canvas)] p-3.5 text-left transition-colors hover:border-[var(--border-strong)] hover:bg-[var(--bg-hover)]"
                                            >
                                                <div className="flex items-start justify-between gap-3">
                                                    <div className="min-w-0 flex-1">
                                                        <div className="flex flex-wrap items-center gap-2">
                                                            <span className="font-mono text-xs text-[var(--text-muted)]">
                                                                #{cr.id}
                                                            </span>
                                                            <span className="truncate text-sm font-semibold text-[var(--text-primary)]">
                                                                {cr.title}
                                                            </span>
                                                        </div>
                                                        {cr.description && (
                                                            <p className="mt-1 line-clamp-2 text-xs text-[var(--text-secondary)]">
                                                                {cr.description}
                                                            </p>
                                                        )}
                                                        <div className="mt-2 flex flex-wrap items-center gap-3 text-xs text-[var(--text-muted)]">
                                                            <span>{cr.author.name}</span>
                                                            <span>
                                                                v{cr.base_content_version} -&gt; d{cr.draft_version}
                                                            </span>
                                                            <span>{formatDateTime(cr.updated_at, locale)}</span>
                                                        </div>
                                                    </div>
                                                    <div className="flex shrink-0 flex-col items-end gap-1.5">
                                                        <Badge variant={statusBadgeVariant(cr.status)}>
                                                            {t(`docs.changeRequests.status.${cr.status}`)}
                                                        </Badge>
                                                        {cr.stale_base &&
                                                            (cr.status === 'open' || cr.status === 'approved') && (
                                                                <Badge variant="warning">
                                                                    <AlertTriangle className="h-3 w-3" />
                                                                    {t('docs.changeRequests.staleBadge')}
                                                                </Badge>
                                                            )}
                                                    </div>
                                                </div>
                                            </button>
                                        ))}
                                    </div>
                                )}
                            </div>
                        </div>
                    )}

                    {mode === 'create' && (
                        <form onSubmit={handleCreate} className="flex min-h-0 flex-1 flex-col">
                            <div className="min-h-0 flex-1 space-y-4 overflow-y-auto p-5">
                                <div className="space-y-1.5">
                                    <Label htmlFor="cr-create-title">{t('docs.changeRequests.fieldTitle')}</Label>
                                    <Input
                                        id="cr-create-title"
                                        value={createTitle}
                                        onChange={(e) => setCreateTitle(e.target.value)}
                                        placeholder={t('docs.changeRequests.fieldTitlePlaceholder')}
                                        maxLength={240}
                                        required
                                    />
                                </div>

                                <div className="space-y-1.5">
                                    <Label htmlFor="cr-create-desc">{t('docs.changeRequests.fieldDescription')}</Label>
                                    <Textarea
                                        id="cr-create-desc"
                                        value={createDescription}
                                        onChange={(e) => setCreateDescription(e.target.value)}
                                        placeholder={t('docs.changeRequests.fieldDescriptionPlaceholder')}
                                        rows={3}
                                    />
                                </div>

                                <div className="space-y-1.5">
                                    <Label htmlFor="cr-create-draft-title">
                                        {t('docs.changeRequests.fieldDraftTitle')}
                                    </Label>
                                    <Input
                                        id="cr-create-draft-title"
                                        value={createDraftTitle}
                                        onChange={(e) => setCreateDraftTitle(e.target.value)}
                                        maxLength={500}
                                    />
                                </div>

                                <div className="space-y-1.5">
                                    <Label>{t('docs.changeRequests.fieldDraftContent')}</Label>
                                    <TipTapEditor
                                        value={createDraftDoc}
                                        onChange={setCreateDraftDoc}
                                        placeholder={t('docs.changeRequests.fieldDraftPlaceholder')}
                                        minHeight="240px"
                                    />
                                </div>
                            </div>

                            <div className="flex items-center justify-end gap-2 border-t border-[var(--border-default)] bg-[var(--bg-subtle)]/40 px-5 py-3">
                                <Button
                                    type="button"
                                    variant="outline"
                                    onClick={() => setMode('list')}
                                    disabled={creating}
                                >
                                    {t('common.cancel')}
                                </Button>
                                <Button type="submit" disabled={creating}>
                                    {creating ? t('common.saving') : t('docs.changeRequests.submitCreate')}
                                </Button>
                            </div>
                        </form>
                    )}

                    {mode === 'detail' && (
                        <div className="flex min-h-0 flex-1 flex-col">
                            {loadingDetail || !selectedCr ? (
                                <div className="space-y-3 p-5">
                                    <Skeleton className="h-8 w-2/3" />
                                    <Skeleton className="h-40 w-full" />
                                </div>
                            ) : (
                                <>
                                    <div className="space-y-2.5 border-b border-[var(--border-default)] px-5 py-3.5">
                                        <div className="flex flex-wrap items-center justify-between gap-2">
                                            <div className="flex flex-wrap items-center gap-2">
                                                <Badge variant={statusBadgeVariant(selectedCr.status)}>
                                                    {t(`docs.changeRequests.status.${selectedCr.status}`)}
                                                </Badge>
                                                <span className="text-xs text-[var(--text-muted)]">
                                                    {t('docs.changeRequests.byAuthor', {
                                                        name: selectedCr.author.name,
                                                    })}
                                                </span>
                                                <span className="font-mono text-xs text-[var(--text-muted)]">
                                                    base v{selectedCr.base_content_version} · live v
                                                    {selectedCr.live_content_version}
                                                </span>
                                            </div>
                                            {selectedCr.reviewer && (
                                                <span className="text-xs text-emerald-700 dark:text-emerald-300">
                                                    {t('docs.changeRequests.approvedBy', {
                                                        name: selectedCr.reviewer.name,
                                                    })}
                                                </span>
                                            )}
                                        </div>

                                        {selectedCr.description && (
                                            <p className="text-xs text-[var(--text-secondary)]">
                                                {selectedCr.description}
                                            </p>
                                        )}

                                        {selectedCr.stale_base &&
                                            (selectedCr.status === 'open' || selectedCr.status === 'approved') && (
                                                <div className="flex items-start gap-2 rounded-lg border border-amber-500/30 bg-amber-500/10 px-3 py-2 text-xs text-amber-800 dark:text-amber-200">
                                                    <AlertTriangle className="mt-0.5 h-4 w-4 shrink-0" />
                                                    <span>
                                                        {t('docs.changeRequests.staleBanner', {
                                                            base: selectedCr.base_content_version,
                                                            live: selectedCr.live_content_version,
                                                        })}
                                                    </span>
                                                </div>
                                            )}

                                        {isLocked &&
                                            (selectedCr.status === 'open' || selectedCr.status === 'approved') && (
                                                <div className="flex items-center gap-2 rounded-lg border border-[var(--border-default)] bg-[var(--bg-subtle)] px-3 py-2 text-xs text-[var(--text-secondary)]">
                                                    <Lock className="h-3.5 w-3.5 shrink-0" />
                                                    <span>{t('docs.changeRequests.lockedNotice')}</span>
                                                </div>
                                            )}
                                    </div>

                                    <Tabs
                                        value={detailTab}
                                        onValueChange={(v) => {
                                            const nextTab = v as 'diff' | 'draft' | 'discussion';
                                            if (
                                                detailTab === 'draft' &&
                                                nextTab === 'diff' &&
                                                selectedCr &&
                                                !draftDirty
                                            ) {
                                                const crId = selectedCr.id;
                                                void (crBridgeRef.current?.flushNow() ?? Promise.resolve()).then(() =>
                                                    loadDetail(crId),
                                                );
                                            }
                                            setDetailTab(nextTab);
                                        }}
                                        className="flex min-h-0 flex-1 flex-col"
                                    >
                                        <div className="border-b border-[var(--border-subtle)] px-5 pt-2">
                                            <TabsList>
                                                <TabsTrigger value="diff">
                                                    {t('docs.changeRequests.tabDiff')}
                                                </TabsTrigger>
                                                <TabsTrigger value="draft" className="gap-1.5">
                                                    <Pencil className="h-3.5 w-3.5" />
                                                    {t('docs.changeRequests.tabDraft')}
                                                    {draftDirty && (
                                                        <span className="h-1.5 w-1.5 rounded-full bg-amber-500" />
                                                    )}
                                                </TabsTrigger>
                                                <TabsTrigger value="discussion" className="gap-1.5">
                                                    <MessageSquare className="h-3.5 w-3.5" />
                                                    {t('docs.changeRequests.tabDiscussion')} (
                                                    {selectedCr.comments.length})
                                                </TabsTrigger>
                                            </TabsList>
                                        </div>

                                        <TabsContent value="diff" className="mt-0 min-h-0 flex-1 overflow-y-auto p-5">
                                            {renderDiff(selectedCr.diff)}
                                        </TabsContent>

                                        <TabsContent value="draft" className="mt-0 min-h-0 flex-1 overflow-y-auto p-5">
                                            {canEditSelectedDraft ? (
                                                <div className="space-y-4">
                                                    <div className="space-y-1.5">
                                                        <Label htmlFor="cr-edit-title">
                                                            {t('docs.changeRequests.fieldTitle')}
                                                        </Label>
                                                        <Input
                                                            id="cr-edit-title"
                                                            value={editTitle}
                                                            onChange={(e) => {
                                                                setEditTitle(e.target.value);
                                                                setDraftDirty(true);
                                                            }}
                                                            maxLength={240}
                                                        />
                                                    </div>
                                                    <div className="space-y-1.5">
                                                        <Label htmlFor="cr-edit-desc">
                                                            {t('docs.changeRequests.fieldDescription')}
                                                        </Label>
                                                        <Textarea
                                                            id="cr-edit-desc"
                                                            value={editDescription}
                                                            onChange={(e) => {
                                                                setEditDescription(e.target.value);
                                                                setDraftDirty(true);
                                                            }}
                                                            rows={2}
                                                        />
                                                    </div>
                                                    <div className="space-y-1.5">
                                                        <Label htmlFor="cr-edit-draft-title">
                                                            {t('docs.changeRequests.fieldDraftTitle')}
                                                        </Label>
                                                        <Input
                                                            id="cr-edit-draft-title"
                                                            value={editDraftTitle}
                                                            onChange={(e) => {
                                                                setEditDraftTitle(e.target.value);
                                                                setDraftDirty(true);
                                                            }}
                                                            maxLength={500}
                                                        />
                                                    </div>
                                                    <div className="space-y-1.5">
                                                        <div className="flex items-center justify-between gap-2">
                                                            <Label>{t('docs.changeRequests.fieldDraftContent')}</Label>
                                                            <Badge
                                                                variant={
                                                                    crCollabStatus === 'connected'
                                                                        ? 'success'
                                                                        : 'outline'
                                                                }
                                                            >
                                                                {crCollabStatus}
                                                            </Badge>
                                                        </div>
                                                        {crCollabPlugins ? (
                                                            <div className="rounded-lg border border-[var(--border-default)] bg-[var(--bg-canvas)] p-3">
                                                                <DocumentEditor
                                                                    key={`cr-editor-${selectedCr.id}`}
                                                                    pageId={page.id}
                                                                    initialContent={
                                                                        (selectedCr.draft_content_json as TipTapDoc) ??
                                                                        null
                                                                    }
                                                                    editable={canEditSelectedDraft}
                                                                    pages={pages}
                                                                    canComment={false}
                                                                    canCreateIssue={false}
                                                                    currentUser={collabUser}
                                                                    collabPlugins={crCollabPlugins}
                                                                    onChange={() => {
                                                                        // Synced directly via isolated change-request Yjs bridge deltas
                                                                    }}
                                                                />
                                                            </div>
                                                        ) : (
                                                            <Skeleton className="h-56 w-full rounded-lg" />
                                                        )}
                                                    </div>
                                                    <div className="flex justify-end">
                                                        <Button
                                                            type="button"
                                                            onClick={handleSaveDraft}
                                                            disabled={savingDraft || !draftDirty}
                                                        >
                                                            {savingDraft
                                                                ? t('common.saving')
                                                                : t('docs.changeRequests.saveDraft')}
                                                        </Button>
                                                    </div>
                                                </div>
                                            ) : (
                                                <div className="space-y-3">
                                                    <div className="rounded-lg border border-[var(--border-default)] bg-[var(--bg-subtle)]/50 px-3 py-2 text-xs text-[var(--text-secondary)]">
                                                        {t('docs.changeRequests.readOnlyDraftHint')}
                                                    </div>
                                                    <div className="rounded-lg border border-[var(--border-default)] bg-[var(--bg-canvas)] p-4">
                                                        <h4 className="mb-2 text-base font-semibold text-[var(--text-primary)]">
                                                            {selectedCr.draft_title}
                                                        </h4>
                                                        {renderDiff(selectedCr.diff)}
                                                    </div>
                                                </div>
                                            )}
                                        </TabsContent>

                                        <TabsContent
                                            value="discussion"
                                            className="mt-0 flex min-h-0 flex-1 flex-col p-5"
                                        >
                                            <div className="min-h-0 flex-1 space-y-3 overflow-y-auto pr-1">
                                                {selectedCr.comments.length === 0 ? (
                                                    <p className="py-6 text-center text-sm text-[var(--text-muted)]">
                                                        {t('docs.changeRequests.noComments')}
                                                    </p>
                                                ) : (
                                                    selectedCr.comments.map((comment) => (
                                                        <div
                                                            key={comment.id}
                                                            className="flex items-start gap-2.5 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-canvas)] p-3"
                                                        >
                                                            <Avatar className="h-7 w-7">
                                                                {comment.author.avatar_url && (
                                                                    <AvatarImage
                                                                        src={comment.author.avatar_url}
                                                                        alt={comment.author.name}
                                                                    />
                                                                )}
                                                                <AvatarFallback>
                                                                    {getInitials(comment.author.name)}
                                                                </AvatarFallback>
                                                            </Avatar>
                                                            <div className="min-w-0 flex-1">
                                                                <div className="flex items-center justify-between gap-2">
                                                                    <span className="text-xs font-semibold text-[var(--text-primary)]">
                                                                        {comment.author.name}
                                                                    </span>
                                                                    <span className="text-[11px] text-[var(--text-muted)]">
                                                                        {formatDateTime(comment.created_at, locale)}
                                                                    </span>
                                                                </div>
                                                                <p className="mt-1 whitespace-pre-wrap text-sm text-[var(--text-secondary)]">
                                                                    {comment.body}
                                                                </p>
                                                            </div>
                                                        </div>
                                                    ))
                                                )}
                                            </div>

                                            {!isArchived && (
                                                <form
                                                    onSubmit={handlePostComment}
                                                    className="mt-3 flex gap-2 border-t border-[var(--border-subtle)] pt-3"
                                                >
                                                    <Textarea
                                                        value={commentBody}
                                                        onChange={(e) => setCommentBody(e.target.value)}
                                                        placeholder={t('docs.changeRequests.commentPlaceholder')}
                                                        rows={2}
                                                        className="min-h-[60px] flex-1"
                                                    />
                                                    <Button
                                                        type="submit"
                                                        size="sm"
                                                        disabled={postingComment || !commentBody.trim()}
                                                        className="self-end"
                                                    >
                                                        <Send className="h-3.5 w-3.5" />
                                                        {t('docs.changeRequests.commentSubmit')}
                                                    </Button>
                                                </form>
                                            )}
                                        </TabsContent>
                                    </Tabs>

                                    {(selectedCr.status === 'open' || selectedCr.status === 'approved') &&
                                        (effectiveCanApproveOrMerge || canCloseSelected) && (
                                            <div className="flex flex-wrap items-center justify-between gap-2 border-t border-[var(--border-default)] bg-[var(--bg-subtle)]/40 px-5 py-3">
                                                <div>
                                                    {canCloseSelected && (
                                                        <Button
                                                            type="button"
                                                            variant="outline"
                                                            size="sm"
                                                            onClick={() => setConfirmCloseOpen(true)}
                                                            disabled={acting !== null}
                                                        >
                                                            <XCircle className="h-3.5 w-3.5" />
                                                            {t('docs.changeRequests.closeAction')}
                                                        </Button>
                                                    )}
                                                </div>

                                                {effectiveCanApproveOrMerge && (
                                                    <div className="flex flex-wrap items-center gap-2">
                                                        {selectedCr.status === 'open' && (
                                                            <Button
                                                                type="button"
                                                                variant="outline"
                                                                size="sm"
                                                                onClick={handleApprove}
                                                                disabled={acting !== null}
                                                            >
                                                                <CheckCircle2 className="h-3.5 w-3.5" />
                                                                {acting === 'approve'
                                                                    ? t('docs.changeRequests.approving')
                                                                    : t('docs.changeRequests.approveAction')}
                                                            </Button>
                                                        )}
                                                        <Button
                                                            type="button"
                                                            size="sm"
                                                            onClick={() => void handleMerge(false)}
                                                            disabled={
                                                                acting !== null || isLocked || isArchived || draftDirty
                                                            }
                                                            title={
                                                                draftDirty
                                                                    ? t('docs.changeRequests.saveBeforeMergeHint')
                                                                    : undefined
                                                            }
                                                        >
                                                            <GitMerge className="h-3.5 w-3.5" />
                                                            {acting === 'merge'
                                                                ? t('docs.changeRequests.merging')
                                                                : selectedCr.status === 'open'
                                                                  ? t('docs.changeRequests.approveAndMergeAction')
                                                                  : t('docs.changeRequests.mergeAction')}
                                                        </Button>
                                                    </div>
                                                )}
                                            </div>
                                        )}
                                </>
                            )}
                        </div>
                    )}
                </SheetContent>
            </Sheet>

            <AlertDialog open={confirmCloseOpen} onOpenChange={setConfirmCloseOpen}>
                <AlertDialogContent>
                    <AlertDialogHeader>
                        <AlertDialogTitle>{t('docs.changeRequests.closeConfirmTitle')}</AlertDialogTitle>
                        <AlertDialogDescription>
                            {t('docs.changeRequests.closeConfirmDescription')}
                        </AlertDialogDescription>
                    </AlertDialogHeader>
                    <AlertDialogFooter>
                        <AlertDialogCancel disabled={acting === 'close'}>{t('common.cancel')}</AlertDialogCancel>
                        <AlertDialogAction onClick={() => void handleClose()} disabled={acting === 'close'}>
                            {acting === 'close' ? t('common.saving') : t('docs.changeRequests.closeConfirmAction')}
                        </AlertDialogAction>
                    </AlertDialogFooter>
                </AlertDialogContent>
            </AlertDialog>

            <AlertDialog open={staleConflict !== null} onOpenChange={(next) => !next && setStaleConflict(null)}>
                <AlertDialogContent>
                    <AlertDialogHeader>
                        <AlertDialogTitle>{t('docs.changeRequests.staleMergeTitle')}</AlertDialogTitle>
                        <AlertDialogDescription>
                            {t('docs.changeRequests.staleMergeDescription', {
                                base: staleConflict?.baseVersion ?? 0,
                                live: staleConflict?.currentVersion ?? 0,
                            })}
                        </AlertDialogDescription>
                    </AlertDialogHeader>
                    <AlertDialogFooter>
                        <AlertDialogCancel disabled={acting === 'merge'}>{t('common.cancel')}</AlertDialogCancel>
                        <AlertDialogAction onClick={() => void handleMerge(true)} disabled={acting === 'merge'}>
                            {acting === 'merge'
                                ? t('docs.changeRequests.merging')
                                : t('docs.changeRequests.forceOverwriteMergeAction')}
                        </AlertDialogAction>
                    </AlertDialogFooter>
                </AlertDialogContent>
            </AlertDialog>
        </>
    );
}
