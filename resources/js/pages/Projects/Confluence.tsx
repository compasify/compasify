import { Head, Link, router } from '@inertiajs/react';
import {
    BookOpen,
    Check,
    CheckCircle2,
    ChevronDown,
    ChevronRight,
    Copy,
    Download,
    ExternalLink,
    FileArchive,
    FileText,
    FileUp,
    FolderOpen,
    Loader2,
    Lock,
    Plus,
    RefreshCw,
    Search,
    Trash2,
    X,
} from 'lucide-react';
import { useCallback, useEffect, useMemo, useState } from 'react';
import { toast } from 'sonner';
import {
    type ConfluenceImportTarget,
    ConfluenceTargetFields,
    ConfluenceUpdateModeSelect,
} from '@/components/confluence/ConfluenceImportOptions';
import { ConfluenceImportStatus, isImportRunning } from '@/components/confluence/ConfluenceImportStatus';
import { PageImportModal } from '@/components/docs/PageImportModal';
import { TipTapRenderer } from '@/components/editor/TipTapEditor';
import { EmptyState } from '@/components/empty/EmptyState';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Switch } from '@/components/ui/switch';
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs';
import { useTranslation } from '@/i18n';
import { ProjectLayout } from '@/layouts/ProjectLayout';
import {
    buildConfluenceDraftTree,
    collectExpandableNodeIds,
    type ConfluenceDraftTreeNode,
    filterConfluenceDraftTree,
} from '@/lib/confluenceTree';
import { docsRequest } from '@/lib/docsApi';
import type {
    ConfluenceImportBatchDto,
    ConfluenceInstanceDto,
    ConfluenceSpaceMappingDto,
    ConfluenceUpdateMode,
    ImportedDocDraftDto,
    IssueConfluenceLinkDto,
    WikiPageSummaryDto,
} from '@/types/enterprise-integrations';
import type { Project } from '@/types/org';

interface ProjectLinkedPageDto extends IssueConfluenceLinkDto {
    issue_key?: string | null;
    issue_summary?: string | null;
}

interface RemoteConfluenceSpace {
    key: string;
    name: string;
    url?: string;
}

type ConfluenceSectionTab = 'drafts' | 'linked' | 'explore';

export default function ProjectConfluence({
    project,
    canAdminister = false,
    confluenceInstances = [],
    spaceMappings = [],
    linkedPages = [],
    importBatches: loadedBatches = [],
    drafts = [],
}: {
    project: Project;
    canAdminister?: boolean;
    confluenceInstances?: ConfluenceInstanceDto[];
    spaceMappings?: ConfluenceSpaceMappingDto[];
    linkedPages?: ProjectLinkedPageDto[];
    importBatches?: ConfluenceImportBatchDto[];
    drafts?: ImportedDocDraftDto[];
}) {
    const { t } = useTranslation();

    // Polling updates single batches between page reloads
    const [polledBatches, setPolledBatches] = useState<Record<number, ConfluenceImportBatchDto>>({});
    const importBatches = useMemo(
        () =>
            loadedBatches.map((batch) => {
                const polled = polledBatches[batch.id];
                return polled && polled.updated_at > batch.updated_at ? polled : batch;
            }),
        [loadedBatches, polledBatches],
    );

    const [activeSection, setActiveSection] = useState<ConfluenceSectionTab>('drafts');
    const [selectedInstanceId, setSelectedInstanceId] = useState<string>(
        spaceMappings[0]?.confluence_instance_id
            ? String(spaceMappings[0].confluence_instance_id)
            : confluenceInstances[0]?.id
              ? String(confluenceInstances[0].id)
              : '',
    );

    // Remote spaces picker (loaded on demand from Confluence API)
    const [remoteSpacesByInstance, setRemoteSpacesByInstance] = useState<Record<string, RemoteConfluenceSpace[]>>({});
    const [loadingSpacesFor, setLoadingSpacesFor] = useState<string | null>(null);

    // Space mapping form
    const [mapSpaceKey, setMapSpaceKey] = useState('');
    const [mapSpaceName, setMapSpaceName] = useState('');
    const [mapAutoLink, setMapAutoLink] = useState(true);
    const [savingMapping, setSavingMapping] = useState(false);

    // CQL search
    const [cqlQuery, setCqlQuery] = useState('');
    const [searching, setSearching] = useState(false);
    const [hasSearched, setHasSearched] = useState(false);
    const [searchResults, setSearchResults] = useState<WikiPageSummaryDto[]>([]);

    // Import dialog
    const [importOpen, setImportOpen] = useState(false);
    const [archiveImportOpen, setArchiveImportOpen] = useState(false);
    const [importInstanceId, setImportInstanceId] = useState(selectedInstanceId);
    const [importSpaceKey, setImportSpaceKey] = useState(spaceMappings[0]?.space_key ?? '');
    const [importLimit, setImportLimit] = useState<string>('all');
    const [updateMode, setUpdateMode] = useState<ConfluenceUpdateMode>('skip');
    const [importTarget, setImportTarget] = useState<ConfluenceImportTarget>({ spaceId: null, parentPageId: null });
    const [autoPromote, setAutoPromote] = useState<boolean>(true);
    const [importing, setImporting] = useState(false);
    const [importError, setImportError] = useState<string | null>(null);

    // Draft tree navigation
    const [selectedBatchId, setSelectedBatchId] = useState<string>(
        importBatches[0]?.id ? String(importBatches[0].id) : 'all',
    );
    const [draftFilter, setDraftFilter] = useState('');
    const [collapsedIds, setCollapsedIds] = useState<Set<string>>(() => new Set());

    // Draft viewer dialog
    const [activeDraft, setActiveDraft] = useState<ImportedDocDraftDto | null>(null);
    const [loadingDraftId, setLoadingDraftId] = useState<number | null>(null);
    const [copiedMd, setCopiedMd] = useState(false);

    // Promote states
    const [promotingDraftId, setPromotingDraftId] = useState<number | null>(null);
    const [promotingBatchId, setPromotingBatchId] = useState<number | null>(null);

    useEffect(() => {
        if (importBatches.length === 0) {
            setSelectedBatchId('all');
            return;
        }
        if (selectedBatchId !== 'all' && !importBatches.some((b) => String(b.id) === selectedBatchId)) {
            setSelectedBatchId(String(importBatches[0].id));
        }
    }, [importBatches, selectedBatchId]);

    const showInertiaError = (errors: Record<string, string | undefined>) => {
        const first = Object.values(errors)[0];
        const msg = typeof first === 'string' ? first : t('errors.serverErrorTitle');
        toast.error(msg);
        return msg;
    };

    const loadRemoteSpaces = useCallback(
        async (instanceId: string, silent = false) => {
            if (!instanceId) return;
            setLoadingSpacesFor(instanceId);
            try {
                const res = await fetch(
                    `/projects/${project.id}/confluence/spaces?instance_id=${encodeURIComponent(instanceId)}`,
                    { headers: { Accept: 'application/json' } },
                );
                const data = (await res.json().catch(() => null)) as {
                    spaces?: RemoteConfluenceSpace[];
                    message?: string;
                } | null;
                if (res.ok && data?.spaces) {
                    setRemoteSpacesByInstance((prev) => ({ ...prev, [instanceId]: data.spaces ?? [] }));
                    if (!silent) {
                        toast.success(
                            t('enterpriseIntegrations.confluence.spacesLoaded', { count: data.spaces.length }),
                        );
                    }
                } else if (!silent) {
                    toast.error(data?.message ?? t('errors.serverErrorTitle'));
                }
            } catch {
                if (!silent) toast.error(t('errors.serverErrorTitle'));
            } finally {
                setLoadingSpacesFor((cur) => (cur === instanceId ? null : cur));
            }
        },
        [project.id, t],
    );

    // Auto-fetch spaces when opening the Import dialog if not yet cached for the selected instance
    useEffect(() => {
        if (importOpen && importInstanceId && !remoteSpacesByInstance[importInstanceId]) {
            void loadRemoteSpaces(importInstanceId, true);
        }
    }, [importOpen, importInstanceId, remoteSpacesByInstance, loadRemoteSpaces]);

    const selectedBatch = useMemo(
        () =>
            selectedBatchId === 'all' ? null : (importBatches.find((b) => String(b.id) === selectedBatchId) ?? null),
        [importBatches, selectedBatchId],
    );

    const visibleDrafts = useMemo(() => {
        if (selectedBatchId === 'all') return drafts;
        const batchNum = Number(selectedBatchId);
        return drafts.filter((d) => d.batch_id === batchNum);
    }, [drafts, selectedBatchId]);

    const draftTree = useMemo(() => buildConfluenceDraftTree(visibleDrafts), [visibleDrafts]);
    const filteredTree = useMemo(() => filterConfluenceDraftTree(draftTree, draftFilter), [draftTree, draftFilter]);
    const expandableIds = useMemo(() => collectExpandableNodeIds(draftTree), [draftTree]);

    const promotedCount = useMemo(
        () => visibleDrafts.filter((d) => Boolean(d.promoted_page_url)).length,
        [visibleDrafts],
    );

    const refreshImports = useCallback(() => router.reload({ only: ['importBatches', 'drafts'] }), []);
    const applyBatch = useCallback(
        (batch: ConfluenceImportBatchDto) => setPolledBatches((prev) => ({ ...prev, [batch.id]: batch })),
        [],
    );

    const openDraft = async (draft: ImportedDocDraftDto) => {
        setLoadingDraftId(draft.id);
        const res = await docsRequest<{ draft: ImportedDocDraftDto }>(
            'GET',
            `/projects/${project.id}/confluence/drafts/${draft.id}`,
        );
        setLoadingDraftId(null);
        if (res.ok && res.data) {
            setActiveDraft({ ...draft, ...res.data.draft });
        } else {
            toast.error(res.message ?? t('errors.serverErrorTitle'));
        }
    };

    const toggleCollapse = (externalPageId: string) => {
        setCollapsedIds((prev) => {
            const next = new Set(prev);
            if (next.has(externalPageId)) next.delete(externalPageId);
            else next.add(externalPageId);
            return next;
        });
    };

    const addSpaceMapping = (e: React.FormEvent) => {
        e.preventDefault();
        if (!selectedInstanceId || !mapSpaceKey.trim()) return;
        setSavingMapping(true);
        router.post(
            `/projects/${project.id}/confluence/space-mappings`,
            {
                confluence_instance_id: Number(selectedInstanceId),
                space_key: mapSpaceKey.trim(),
                space_name: mapSpaceName.trim() || null,
                auto_link_enabled: mapAutoLink,
            },
            {
                preserveScroll: true,
                onFinish: () => setSavingMapping(false),
                onSuccess: () => {
                    setMapSpaceKey('');
                    setMapSpaceName('');
                },
                onError: (errors) => {
                    showInertiaError(errors);
                },
            },
        );
    };

    const runCqlSearch = async (e: React.FormEvent) => {
        e.preventDefault();
        if (!selectedInstanceId || !cqlQuery.trim()) return;
        setSearching(true);
        setHasSearched(true);
        try {
            const url = `/projects/${project.id}/confluence/search?instance_id=${encodeURIComponent(selectedInstanceId)}&q=${encodeURIComponent(cqlQuery.trim())}`;
            const res = await fetch(url, { headers: { Accept: 'application/json' } });
            const data = (await res.json().catch(() => null)) as
                | { pages?: WikiPageSummaryDto[]; message?: string }
                | WikiPageSummaryDto[]
                | null;
            if (res.ok && data) {
                const pages = Array.isArray(data) ? data : (data.pages ?? []);
                setSearchResults(pages);
            } else {
                const msg = data && !Array.isArray(data) && data.message ? data.message : t('errors.serverErrorTitle');
                toast.error(msg);
            }
        } catch {
            toast.error(t('errors.serverErrorTitle'));
        } finally {
            setSearching(false);
        }
    };

    const runImport = (e: React.FormEvent) => {
        e.preventDefault();
        if (!importInstanceId || !importSpaceKey.trim()) return;
        setImporting(true);
        setImportError(null);
        router.post(
            `/projects/${project.id}/confluence/import`,
            {
                confluence_instance_id: Number(importInstanceId),
                space_key: importSpaceKey.trim(),
                limit: importLimit === 'all' ? null : Number(importLimit),
                auto_promote: autoPromote,
                update_mode: updateMode,
                target_space_id: importTarget.spaceId,
                target_parent_page_id: importTarget.parentPageId,
            },
            {
                preserveScroll: true,
                onFinish: () => setImporting(false),
                onSuccess: () => {
                    setImportOpen(false);
                    setActiveSection('drafts');
                    // The newest import comes first; show its progress right away
                    setSelectedBatchId('newest');
                },
                onError: (errors) => {
                    setImportError(showInertiaError(errors));
                },
            },
        );
    };

    const promoteDraft = async (draft: ImportedDocDraftDto) => {
        setPromotingDraftId(draft.id);
        const res = await docsRequest<{ page: { id: number; title: string; url: string }; created: boolean }>(
            'POST',
            `/projects/${project.id}/confluence/drafts/${draft.id}/promote`,
            {},
        );
        setPromotingDraftId(null);
        if (res.ok && res.data) {
            const url = res.data.page.url;
            toast.success(res.data.created ? t('docs.confluence.promoted') : t('docs.confluence.alreadyPromoted'), {
                action: { label: t('docs.confluence.openDoc'), onClick: () => router.visit(url) },
            });
            router.reload({ only: ['drafts'] });
        } else {
            toast.error(res.message ?? t('errors.serverErrorTitle'));
        }
    };

    const promoteBatch = async (batch: ConfluenceImportBatchDto) => {
        setPromotingBatchId(batch.id);
        const res = await docsRequest<{
            batch: ConfluenceImportBatchDto;
            pages: { id: number; title: string; url: string }[];
        }>('POST', `/projects/${project.id}/confluence/batches/${batch.id}/promote`, { update_mode: updateMode });
        setPromotingBatchId(null);
        if (res.ok && res.data && res.data.batch.status !== 'completed') {
            refreshImports();
        } else if (res.ok && res.data) {
            toast.success(t('docs.confluence.batchPromoted', { count: res.data.pages.length }), {
                action: {
                    label: t('docs.confluence.openDocs'),
                    onClick: () => router.visit(`/projects/${project.id}/docs`),
                },
            });
            refreshImports();
        } else {
            toast.error(res.message ?? t('errors.serverErrorTitle'));
        }
    };

    const copyMarkdown = async (text: string) => {
        try {
            await navigator.clipboard.writeText(text);
            setCopiedMd(true);
            setTimeout(() => setCopiedMd(false), 1800);
        } catch {
            // Clipboard unavailable
        }
    };

    const openImportDialog = (presetSpaceKey?: string, presetInstanceId?: string) => {
        setImportInstanceId(
            presetInstanceId ||
                selectedInstanceId ||
                (confluenceInstances[0]?.id ? String(confluenceInstances[0].id) : ''),
        );
        setImportSpaceKey(presetSpaceKey ?? spaceMappings[0]?.space_key ?? '');
        setImportError(null);
        setImportOpen(true);
    };

    const renderTreeNode = (node: ConfluenceDraftTreeNode) => {
        const { draft, children, depth } = node;
        const hasChildren = children.length > 0;
        const isCollapsed = !draftFilter.trim() && collapsedIds.has(draft.external_page_id);
        const indentPx = Math.min(depth, 6) * 20;

        return (
            <div key={`${draft.batch_id}-${draft.id}`}>
                <div
                    data-testid={`imported-draft-row-${draft.id}`}
                    className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border-subtle)] px-3 py-2 text-xs transition-colors hover:bg-[var(--bg-surface)]"
                    style={{ paddingLeft: `${12 + indentPx}px` }}
                >
                    <div className="flex min-w-0 flex-1 items-center gap-1.5">
                        {hasChildren ? (
                            <button
                                type="button"
                                onClick={() => toggleCollapse(draft.external_page_id)}
                                aria-label={isCollapsed ? t('docs.editor.expand') : t('docs.editor.collapse')}
                                className="inline-flex h-5 w-5 shrink-0 cursor-pointer items-center justify-center rounded text-[var(--text-muted)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
                            >
                                {isCollapsed ? (
                                    <ChevronRight className="h-3.5 w-3.5" />
                                ) : (
                                    <ChevronDown className="h-3.5 w-3.5" />
                                )}
                            </button>
                        ) : (
                            <span className="inline-block h-5 w-5 shrink-0" aria-hidden="true" />
                        )}

                        {hasChildren ? (
                            <FolderOpen className="h-3.5 w-3.5 shrink-0 text-[var(--accent-fg)]" />
                        ) : (
                            <FileText className="h-3.5 w-3.5 shrink-0 text-[var(--text-muted)]" />
                        )}

                        <button
                            type="button"
                            onClick={() => void openDraft(draft)}
                            className="min-w-0 truncate text-left font-medium text-[var(--text-primary)] hover:text-[var(--accent-fg)] hover:underline cursor-pointer"
                        >
                            {draft.title}
                        </button>

                        {hasChildren && (
                            <span className="shrink-0 rounded bg-[var(--bg-subtle)] px-1.5 py-0.5 text-[10px] font-medium text-[var(--text-muted)] tabular-nums">
                                {children.length}
                            </span>
                        )}

                        {draft.is_restricted && (
                            <Badge
                                variant="outline"
                                className="shrink-0 gap-1 text-[10px]"
                                title={t('enterpriseIntegrations.confluence.restrictedHint')}
                            >
                                <Lock className="h-3 w-3" />
                                <span>{t('enterpriseIntegrations.confluence.restrictedBadge')}</span>
                            </Badge>
                        )}
                        {draft.promoted_page_url ? (
                            <Badge variant="success" className="shrink-0 gap-1 text-[10px]">
                                <CheckCircle2 className="h-3 w-3" />
                                <span>{t('enterpriseIntegrations.confluence.promotedBadge')}</span>
                            </Badge>
                        ) : (
                            <Badge variant="outline" className="shrink-0 text-[10px]">
                                {t('enterpriseIntegrations.confluence.draftBadge')}
                            </Badge>
                        )}
                    </div>

                    <div className="flex shrink-0 items-center gap-1.5">
                        <Button
                            type="button"
                            size="sm"
                            variant="ghost"
                            className="h-7 px-2 text-xs"
                            disabled={loadingDraftId === draft.id}
                            onClick={() => void openDraft(draft)}
                            data-testid={`view-draft-btn-${draft.id}`}
                        >
                            {t('enterpriseIntegrations.confluence.viewDraft')}
                        </Button>
                        {draft.promoted_page_url ? (
                            <Button asChild size="sm" variant="outline" className="h-7 gap-1 px-2 text-xs">
                                <Link href={draft.promoted_page_url}>
                                    <BookOpen className="h-3 w-3" />
                                    <span>{t('docs.confluence.openDoc')}</span>
                                </Link>
                            </Button>
                        ) : (
                            <Button
                                type="button"
                                size="sm"
                                variant="outline"
                                className="h-7 gap-1 px-2 text-xs"
                                disabled={promotingDraftId === draft.id}
                                onClick={() => void promoteDraft(draft)}
                                data-testid={`promote-draft-btn-${draft.id}`}
                            >
                                <FileUp className="h-3 w-3" />
                                <span>
                                    {promotingDraftId === draft.id
                                        ? t('docs.confluence.promoting')
                                        : t('docs.confluence.promote')}
                                </span>
                            </Button>
                        )}
                        {draft.source_url && (
                            <a
                                href={draft.source_url}
                                target="_blank"
                                rel="noreferrer"
                                title={t('enterpriseIntegrations.confluence.viewSource')}
                                aria-label={t('enterpriseIntegrations.confluence.viewSource')}
                                className="inline-flex h-7 w-7 items-center justify-center rounded-md text-[var(--text-muted)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
                            >
                                <ExternalLink className="h-3.5 w-3.5" />
                            </a>
                        )}
                    </div>
                </div>
                {hasChildren && !isCollapsed && children.map(renderTreeNode)}
            </div>
        );
    };

    const importSpaces = remoteSpacesByInstance[importInstanceId] ?? [];
    const exploreSpaces = remoteSpacesByInstance[selectedInstanceId] ?? [];

    return (
        <ProjectLayout project={project} activeTab="confluence" tabs>
            <Head title={`${project.key} · ${t('enterpriseIntegrations.sidebar.confluence')}`} />
            <div className="mx-auto max-w-6xl space-y-4" data-testid="project-confluence-page">
                {/* Top toolbar: sub-section tabs + primary import actions */}
                <div className="flex flex-wrap items-center justify-between gap-2">
                    <div
                        role="tablist"
                        aria-label={t('enterpriseIntegrations.sidebar.confluence')}
                        className="inline-flex max-w-full flex-wrap items-center gap-0.5 rounded-md border border-[var(--border-default)] bg-[var(--bg-subtle)] p-0.5"
                    >
                        {(
                            [
                                {
                                    key: 'drafts' as const,
                                    label: t('enterpriseIntegrations.confluence.tabDrafts'),
                                    count: drafts.length,
                                },
                                {
                                    key: 'linked' as const,
                                    label: t('enterpriseIntegrations.confluence.tabLinked'),
                                    count: linkedPages.length,
                                },
                                {
                                    key: 'explore' as const,
                                    label: t('enterpriseIntegrations.confluence.tabExplore'),
                                    count: spaceMappings.length,
                                },
                            ] as const
                        ).map((tab) => {
                            const active = activeSection === tab.key;
                            return (
                                <button
                                    key={tab.key}
                                    type="button"
                                    role="tab"
                                    aria-selected={active}
                                    data-testid={`confluence-tab-${tab.key}`}
                                    onClick={() => setActiveSection(tab.key)}
                                    className={`inline-flex h-7 cursor-pointer items-center gap-1.5 rounded-[5px] px-2.5 text-xs font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)] ${
                                        active
                                            ? 'bg-[var(--bg-elevated)] text-[var(--text-primary)] shadow-2xs'
                                            : 'text-[var(--text-secondary)] hover:text-[var(--text-primary)]'
                                    }`}
                                >
                                    <span>{tab.label}</span>
                                    <span
                                        className={`rounded px-1.5 py-0.5 text-[10px] leading-none font-semibold tabular-nums ${
                                            active
                                                ? 'bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                                : 'bg-[var(--bg-canvas)]/70 text-[var(--text-muted)]'
                                        }`}
                                    >
                                        {tab.count}
                                    </span>
                                </button>
                            );
                        })}
                    </div>

                    <div className="flex flex-wrap items-center gap-2">
                        <Button asChild size="sm" variant="outline" className="h-8 gap-1.5 text-xs">
                            <Link href={`/projects/${project.id}/docs`}>
                                <BookOpen className="h-3.5 w-3.5" />
                                <span>{t('docs.confluence.openDocs')}</span>
                            </Link>
                        </Button>
                        {canAdminister && (
                            <>
                                <Button
                                    type="button"
                                    size="sm"
                                    variant="outline"
                                    className="h-8 gap-1.5 text-xs"
                                    onClick={() => setArchiveImportOpen(true)}
                                    data-testid="open-confluence-archive-import-btn"
                                >
                                    <FileArchive className="h-3.5 w-3.5" />
                                    <span>{t('docs.import.confluenceArchiveMode')}</span>
                                </Button>
                                <Button
                                    type="button"
                                    size="sm"
                                    className="h-8 gap-1.5 text-xs"
                                    onClick={() => openImportDialog()}
                                    disabled={confluenceInstances.length === 0}
                                    data-testid="open-confluence-import-btn"
                                >
                                    <Download className="h-3.5 w-3.5" />
                                    <span>{t('enterpriseIntegrations.confluence.importButton')}</span>
                                </Button>
                            </>
                        )}
                    </div>
                </div>

                {/* Tab 1: Imports & Page Tree */}
                {activeSection === 'drafts' && (
                    <div className="space-y-4">
                        {confluenceInstances.length === 0 && drafts.length === 0 && importBatches.length === 0 ? (
                            <EmptyState
                                variant="generic"
                                title={t('enterpriseIntegrations.confluence.noInstancesTitle')}
                                description={t('enterpriseIntegrations.confluence.noInstancesDesc')}
                                actionLabel={t('enterpriseIntegrations.confluence.connectInstance')}
                                actionHref="/admin/integrations?tab=confluence"
                                secondaryAction={
                                    canAdminister ? (
                                        <Button
                                            type="button"
                                            size="sm"
                                            variant="outline"
                                            onClick={() => setArchiveImportOpen(true)}
                                        >
                                            <FileArchive className="mr-1.5 h-3.5 w-3.5" />
                                            {t('docs.import.confluenceArchiveMode')}
                                        </Button>
                                    ) : undefined
                                }
                            />
                        ) : drafts.length === 0 && importBatches.length === 0 ? (
                            <EmptyState
                                variant="generic"
                                title={t('enterpriseIntegrations.confluence.importedDraftsTitle')}
                                description={t('enterpriseIntegrations.confluence.workflowHint')}
                                actionLabel={
                                    canAdminister && confluenceInstances.length > 0
                                        ? t('enterpriseIntegrations.confluence.importButton')
                                        : undefined
                                }
                                onAction={
                                    canAdminister && confluenceInstances.length > 0
                                        ? () => openImportDialog()
                                        : undefined
                                }
                            />
                        ) : (
                            <Card className="overflow-hidden">
                                {/* Batch selector + Promote All + Tree controls */}
                                <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border-default)] bg-[var(--bg-surface)] px-4 py-3">
                                    <div className="flex min-w-0 flex-wrap items-center gap-2">
                                        {importBatches.length > 0 && (
                                            <Select value={selectedBatchId} onValueChange={setSelectedBatchId}>
                                                <SelectTrigger
                                                    className="h-8 w-64 max-w-full bg-[var(--bg-canvas)] text-xs"
                                                    data-testid="confluence-batch-select"
                                                >
                                                    <SelectValue
                                                        placeholder={t('enterpriseIntegrations.confluence.selectBatch')}
                                                    />
                                                </SelectTrigger>
                                                <SelectContent>
                                                    {importBatches.map((b) => (
                                                        <SelectItem key={b.id} value={String(b.id)}>
                                                            {b.space_key} ·{' '}
                                                            {t('enterpriseIntegrations.confluence.pagesImported', {
                                                                count: b.pages_imported,
                                                            })}{' '}
                                                            (#{b.id})
                                                        </SelectItem>
                                                    ))}
                                                    <SelectItem value="all">
                                                        {t('enterpriseIntegrations.confluence.allBatches')} (
                                                        {drafts.length})
                                                    </SelectItem>
                                                </SelectContent>
                                            </Select>
                                        )}

                                        <div className="relative w-56 max-w-full">
                                            <Search className="pointer-events-none absolute top-1/2 left-2.5 h-3.5 w-3.5 -translate-y-1/2 text-[var(--text-muted)]" />
                                            <input
                                                value={draftFilter}
                                                onChange={(e) => setDraftFilter(e.target.value)}
                                                placeholder={t(
                                                    'enterpriseIntegrations.confluence.filterDraftsPlaceholder',
                                                )}
                                                aria-label={t(
                                                    'enterpriseIntegrations.confluence.filterDraftsPlaceholder',
                                                )}
                                                data-testid="confluence-draft-filter-input"
                                                className="h-8 w-full rounded-md border border-[var(--border-default)] bg-[var(--bg-canvas)] pr-7 pl-7 text-xs text-[var(--text-primary)] placeholder:text-[var(--text-muted)] hover:border-[var(--border-strong)] focus:border-[var(--focus-ring)] focus:outline-none focus:ring-1 focus:ring-[var(--focus-ring)]"
                                            />
                                            {draftFilter && (
                                                <button
                                                    type="button"
                                                    aria-label={t('common.close')}
                                                    onClick={() => setDraftFilter('')}
                                                    className="absolute top-1/2 right-1.5 flex h-5 w-5 -translate-y-1/2 cursor-pointer items-center justify-center rounded text-[var(--text-muted)] hover:bg-[var(--bg-hover)]"
                                                >
                                                    <X className="h-3 w-3" />
                                                </button>
                                            )}
                                        </div>

                                        <span className="text-xs text-[var(--text-muted)] tabular-nums">
                                            {t('enterpriseIntegrations.confluence.promotedSummary', {
                                                promoted: promotedCount,
                                                total: visibleDrafts.length,
                                            })}
                                        </span>
                                    </div>

                                    <div className="flex flex-wrap items-center gap-1.5">
                                        {expandableIds.length > 0 && (
                                            <Button
                                                type="button"
                                                size="sm"
                                                variant="ghost"
                                                className="h-8 text-xs"
                                                onClick={() =>
                                                    setCollapsedIds((prev) =>
                                                        prev.size > 0 ? new Set() : new Set(expandableIds),
                                                    )
                                                }
                                            >
                                                {collapsedIds.size > 0
                                                    ? t('enterpriseIntegrations.confluence.expandAll')
                                                    : t('enterpriseIntegrations.confluence.collapseAll')}
                                            </Button>
                                        )}

                                        {selectedBatch && promotedCount > 0 && (
                                            <ConfluenceUpdateModeSelect
                                                value={updateMode}
                                                onChange={setUpdateMode}
                                                className="h-8 w-64 max-w-full text-xs"
                                            />
                                        )}
                                        {selectedBatch && (
                                            <Button
                                                type="button"
                                                size="sm"
                                                variant="outline"
                                                className="h-8 gap-1.5 text-xs"
                                                disabled={
                                                    promotingBatchId === selectedBatch.id ||
                                                    isImportRunning(selectedBatch) ||
                                                    selectedBatch.pages_imported === 0
                                                }
                                                onClick={() => void promoteBatch(selectedBatch)}
                                                data-testid={`promote-batch-btn-${selectedBatch.id}`}
                                            >
                                                <FileUp className="h-3.5 w-3.5" />
                                                <span>
                                                    {promotingBatchId === selectedBatch.id
                                                        ? t('docs.confluence.promoting')
                                                        : t('docs.confluence.promoteAll')}
                                                </span>
                                            </Button>
                                        )}
                                    </div>
                                </div>

                                {selectedBatch && (
                                    <ConfluenceImportStatus
                                        key={selectedBatch.id}
                                        projectId={project.id}
                                        batch={selectedBatch}
                                        canAdminister={canAdminister}
                                        onChange={applyBatch}
                                        onFinished={refreshImports}
                                    />
                                )}

                                {/* Page Tree */}
                                {filteredTree.length === 0 ? (
                                    <div className="py-10 text-center text-xs text-[var(--text-muted)]">
                                        {t('common.noResults')}
                                    </div>
                                ) : (
                                    <div data-testid="confluence-draft-tree">{filteredTree.map(renderTreeNode)}</div>
                                )}
                            </Card>
                        )}
                    </div>
                )}

                {/* Tab 2: Linked Issue Pages */}
                {activeSection === 'linked' && (
                    <div>
                        {linkedPages.length === 0 ? (
                            <EmptyState
                                variant="generic"
                                title={t('enterpriseIntegrations.confluence.linkedPagesTitle')}
                                description={t('enterpriseIntegrations.confluence.noLinkedPages')}
                            />
                        ) : (
                            <Card className="overflow-hidden">
                                <div className="overflow-x-auto">
                                    <table className="w-full text-left text-sm">
                                        <thead className="border-b border-[var(--border-default)] bg-[var(--bg-surface)] text-xs font-semibold uppercase text-[var(--text-muted)]">
                                            <tr>
                                                <th className="px-4 py-2.5">
                                                    {t('enterpriseIntegrations.confluence.columnPage')}
                                                </th>
                                                <th className="px-4 py-2.5">
                                                    {t('enterpriseIntegrations.confluence.columnSpace')}
                                                </th>
                                                <th className="px-4 py-2.5">
                                                    {t('enterpriseIntegrations.confluence.columnWorkItem')}
                                                </th>
                                                <th className="px-4 py-2.5 text-right">{t('common.actions')}</th>
                                            </tr>
                                        </thead>
                                        <tbody className="divide-y divide-[var(--border-subtle)]">
                                            {linkedPages.map((lp) => (
                                                <tr key={lp.id} className="hover:bg-[var(--bg-surface)]">
                                                    <td className="px-4 py-2.5">
                                                        <a
                                                            href={lp.page_url}
                                                            target="_blank"
                                                            rel="noreferrer"
                                                            className="font-medium text-[var(--text-primary)] hover:text-[var(--accent-fg)] hover:underline"
                                                        >
                                                            {lp.title}
                                                        </a>
                                                    </td>
                                                    <td className="px-4 py-2.5">
                                                        <Badge variant="outline" className="font-mono text-[10px]">
                                                            {lp.space_key}
                                                        </Badge>
                                                    </td>
                                                    <td className="px-4 py-2.5 text-xs">
                                                        {lp.issue_key ? (
                                                            <Link
                                                                href={`/browse/${lp.issue_key}`}
                                                                className="inline-flex min-w-0 items-center gap-1.5 hover:underline"
                                                            >
                                                                <span className="shrink-0 rounded bg-[var(--accent-subtle)] px-1.5 py-0.5 font-mono text-[11px] font-semibold text-[var(--accent-fg)]">
                                                                    {lp.issue_key}
                                                                </span>
                                                                {lp.issue_summary && (
                                                                    <span className="max-w-xs truncate text-[var(--text-secondary)]">
                                                                        {lp.issue_summary}
                                                                    </span>
                                                                )}
                                                            </Link>
                                                        ) : (
                                                            <span className="text-[var(--text-muted)]">—</span>
                                                        )}
                                                    </td>
                                                    <td className="px-4 py-2.5 text-right text-xs">
                                                        <a
                                                            href={lp.page_url}
                                                            target="_blank"
                                                            rel="noreferrer"
                                                            className="inline-flex items-center gap-1 font-medium text-[var(--accent-fg)] hover:underline"
                                                        >
                                                            <span>{t('projects.developmentPage.openExternal')}</span>
                                                            <ExternalLink className="h-3.5 w-3.5" />
                                                        </a>
                                                    </td>
                                                </tr>
                                            ))}
                                        </tbody>
                                    </table>
                                </div>
                            </Card>
                        )}
                    </div>
                )}

                {/* Tab 3: Search & Space Mappings */}
                {activeSection === 'explore' && (
                    <div className="space-y-4">
                        {confluenceInstances.length === 0 ? (
                            <EmptyState
                                variant="generic"
                                title={t('enterpriseIntegrations.confluence.noInstancesTitle')}
                                description={t('enterpriseIntegrations.confluence.noInstancesDesc')}
                                actionLabel={t('enterpriseIntegrations.confluence.connectInstance')}
                                actionHref="/admin/integrations?tab=confluence"
                            />
                        ) : (
                            <>
                                {/* Space Mappings */}
                                <Card>
                                    <CardHeader className="flex flex-row flex-wrap items-start justify-between gap-2 pb-3">
                                        <div>
                                            <CardTitle className="text-sm font-semibold">
                                                {t('enterpriseIntegrations.confluence.spaceMappingsTitle')}
                                            </CardTitle>
                                            <CardDescription className="text-xs">
                                                {t('enterpriseIntegrations.confluence.spaceMappingsDesc')}
                                            </CardDescription>
                                        </div>
                                        {selectedInstanceId && (
                                            <Button
                                                type="button"
                                                size="sm"
                                                variant="outline"
                                                className="h-8 gap-1.5 text-xs"
                                                disabled={loadingSpacesFor === selectedInstanceId}
                                                onClick={() => void loadRemoteSpaces(selectedInstanceId)}
                                            >
                                                {loadingSpacesFor === selectedInstanceId ? (
                                                    <Loader2 className="h-3.5 w-3.5 animate-spin" />
                                                ) : (
                                                    <RefreshCw className="h-3.5 w-3.5" />
                                                )}
                                                <span>{t('enterpriseIntegrations.confluence.refreshSpaces')}</span>
                                            </Button>
                                        )}
                                    </CardHeader>
                                    <CardContent className="space-y-3">
                                        {canAdminister && (
                                            <form onSubmit={addSpaceMapping} className="grid gap-2 sm:grid-cols-4">
                                                <Select
                                                    value={selectedInstanceId}
                                                    onValueChange={setSelectedInstanceId}
                                                >
                                                    <SelectTrigger className="h-8 text-xs">
                                                        <SelectValue
                                                            placeholder={t(
                                                                'enterpriseIntegrations.confluence.instanceLabel',
                                                            )}
                                                        />
                                                    </SelectTrigger>
                                                    <SelectContent>
                                                        {confluenceInstances.map((inst) => (
                                                            <SelectItem key={inst.id} value={String(inst.id)}>
                                                                {inst.name}
                                                            </SelectItem>
                                                        ))}
                                                    </SelectContent>
                                                </Select>
                                                <Input
                                                    value={mapSpaceKey}
                                                    onChange={(e) => setMapSpaceKey(e.target.value)}
                                                    placeholder={t('enterpriseIntegrations.confluence.spaceKey')}
                                                    className="h-8 text-xs"
                                                    required
                                                />
                                                <Input
                                                    value={mapSpaceName}
                                                    onChange={(e) => setMapSpaceName(e.target.value)}
                                                    placeholder={t('enterpriseIntegrations.confluence.spaceName')}
                                                    className="h-8 text-xs"
                                                />
                                                <div className="flex items-center justify-between gap-2">
                                                    <label className="flex items-center gap-1.5 text-xs">
                                                        <Switch
                                                            checked={mapAutoLink}
                                                            onCheckedChange={setMapAutoLink}
                                                        />
                                                        <span className="truncate">
                                                            {t('enterpriseIntegrations.confluence.autoLinkEnabled')}
                                                        </span>
                                                    </label>
                                                    <Button
                                                        type="submit"
                                                        size="sm"
                                                        className="h-8 shrink-0 text-xs"
                                                        disabled={savingMapping}
                                                    >
                                                        <Plus className="mr-1 h-3.5 w-3.5" />
                                                        {t('enterpriseIntegrations.confluence.addSpaceMapping')}
                                                    </Button>
                                                </div>
                                            </form>
                                        )}

                                        {exploreSpaces.length > 0 && (
                                            <div className="flex flex-wrap items-center gap-1.5 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-2">
                                                {exploreSpaces.map((sp) => (
                                                    <button
                                                        key={sp.key}
                                                        type="button"
                                                        onClick={() => {
                                                            setMapSpaceKey(sp.key);
                                                            setMapSpaceName(sp.name);
                                                        }}
                                                        className="inline-flex cursor-pointer items-center gap-1 rounded border border-[var(--border-default)] bg-[var(--bg-elevated)] px-2 py-1 text-xs hover:border-[var(--accent-primary)] hover:text-[var(--accent-fg)]"
                                                    >
                                                        <span className="font-mono font-semibold">{sp.key}</span>
                                                        <span className="max-w-[140px] truncate text-[var(--text-muted)]">
                                                            {sp.name}
                                                        </span>
                                                    </button>
                                                ))}
                                            </div>
                                        )}

                                        {spaceMappings.length === 0 ? (
                                            <p className="text-xs text-[var(--text-muted)]">
                                                {t('enterpriseIntegrations.confluence.noSpaceMappings')}
                                            </p>
                                        ) : (
                                            <div className="flex flex-wrap gap-2">
                                                {spaceMappings.map((m) => (
                                                    <div
                                                        key={m.id}
                                                        className="inline-flex items-center gap-2 rounded-md border border-[var(--border-default)] bg-[var(--bg-surface)] px-2.5 py-1.5 text-xs"
                                                    >
                                                        <span className="font-mono font-semibold text-[var(--accent-fg)]">
                                                            {m.space_key}
                                                        </span>
                                                        {m.space_name && (
                                                            <span className="text-[var(--text-secondary)]">
                                                                {m.space_name}
                                                            </span>
                                                        )}
                                                        {canAdminister && (
                                                            <>
                                                                <button
                                                                    type="button"
                                                                    onClick={() =>
                                                                        openImportDialog(
                                                                            m.space_key,
                                                                            String(m.confluence_instance_id),
                                                                        )
                                                                    }
                                                                    title={t(
                                                                        'enterpriseIntegrations.confluence.importButton',
                                                                    )}
                                                                    className="cursor-pointer text-[var(--text-muted)] hover:text-[var(--accent-fg)]"
                                                                >
                                                                    <Download className="h-3.5 w-3.5" />
                                                                </button>
                                                                <button
                                                                    type="button"
                                                                    aria-label={t('common.delete')}
                                                                    onClick={() =>
                                                                        router.delete(
                                                                            `/projects/${project.id}/confluence/space-mappings/${m.id}`,
                                                                            {
                                                                                preserveScroll: true,
                                                                                onError: (errors) => {
                                                                                    showInertiaError(errors);
                                                                                },
                                                                            },
                                                                        )
                                                                    }
                                                                    className="cursor-pointer text-[var(--text-muted)] hover:text-[var(--danger-fg)]"
                                                                >
                                                                    <Trash2 className="h-3.5 w-3.5" />
                                                                </button>
                                                            </>
                                                        )}
                                                    </div>
                                                ))}
                                            </div>
                                        )}
                                    </CardContent>
                                </Card>

                                {/* CQL Search */}
                                <Card>
                                    <CardHeader className="pb-3">
                                        <CardTitle className="flex items-center gap-2 text-sm font-semibold">
                                            <Search className="h-4 w-4 text-[var(--accent-fg)]" />
                                            <span>{t('enterpriseIntegrations.confluence.cqlSearchTitle')}</span>
                                        </CardTitle>
                                    </CardHeader>
                                    <CardContent className="space-y-3">
                                        <form onSubmit={(e) => void runCqlSearch(e)} className="flex flex-wrap gap-2">
                                            <Select value={selectedInstanceId} onValueChange={setSelectedInstanceId}>
                                                <SelectTrigger className="h-8 w-52 text-xs">
                                                    <SelectValue
                                                        placeholder={t(
                                                            'enterpriseIntegrations.confluence.instanceLabel',
                                                        )}
                                                    />
                                                </SelectTrigger>
                                                <SelectContent>
                                                    {confluenceInstances.map((inst) => (
                                                        <SelectItem key={inst.id} value={String(inst.id)}>
                                                            {inst.name}
                                                        </SelectItem>
                                                    ))}
                                                </SelectContent>
                                            </Select>
                                            <Input
                                                value={cqlQuery}
                                                onChange={(e) => setCqlQuery(e.target.value)}
                                                placeholder={t('enterpriseIntegrations.confluence.cqlPlaceholder')}
                                                className="h-8 min-w-[220px] flex-1 text-xs"
                                                data-testid="confluence-cql-input"
                                            />
                                            <Button
                                                type="submit"
                                                size="sm"
                                                className="h-8 text-xs"
                                                disabled={searching || !selectedInstanceId}
                                            >
                                                <Search className="mr-1.5 h-3.5 w-3.5" />
                                                {t('enterpriseIntegrations.confluence.searchPages')}
                                            </Button>
                                        </form>

                                        {searchResults.length > 0 ? (
                                            <div className="divide-y divide-[var(--border-subtle)] rounded-md border border-[var(--border-default)]">
                                                {searchResults.map((pg) => (
                                                    <a
                                                        key={pg.id}
                                                        href={pg.url}
                                                        target="_blank"
                                                        rel="noreferrer"
                                                        className="flex items-center justify-between gap-3 px-3 py-2 text-xs hover:bg-[var(--bg-hover)]"
                                                    >
                                                        <div className="min-w-0">
                                                            <div className="flex items-center gap-2">
                                                                <Badge
                                                                    variant="outline"
                                                                    className="font-mono text-[10px]"
                                                                >
                                                                    {pg.space_key}
                                                                </Badge>
                                                                <span className="truncate font-semibold text-[var(--text-primary)]">
                                                                    {pg.title}
                                                                </span>
                                                            </div>
                                                            {pg.excerpt && (
                                                                <p className="mt-0.5 truncate text-[11px] text-[var(--text-muted)]">
                                                                    {pg.excerpt}
                                                                </p>
                                                            )}
                                                        </div>
                                                        <ExternalLink className="h-3.5 w-3.5 shrink-0 text-[var(--text-muted)]" />
                                                    </a>
                                                ))}
                                            </div>
                                        ) : (
                                            hasSearched &&
                                            !searching && (
                                                <p className="text-xs text-[var(--text-muted)]">
                                                    {t('enterpriseIntegrations.confluence.noSearchResults')}
                                                </p>
                                            )
                                        )}
                                    </CardContent>
                                </Card>
                            </>
                        )}
                    </div>
                )}
            </div>

            {/* Importer Dialog */}
            <Dialog
                open={importOpen}
                onOpenChange={(open) => {
                    setImportOpen(open);
                    if (!open) setImportError(null);
                }}
            >
                <DialogContent className="max-w-md">
                    <DialogHeader>
                        <DialogTitle>{t('enterpriseIntegrations.confluence.importTitle')}</DialogTitle>
                        <DialogDescription>{t('enterpriseIntegrations.confluence.workflowHint')}</DialogDescription>
                    </DialogHeader>
                    <form onSubmit={runImport} className="space-y-4">
                        {importError && (
                            <div
                                role="alert"
                                className="rounded-md bg-[var(--danger-bg)] px-3 py-2 text-xs text-[var(--danger-fg)]"
                            >
                                {importError}
                            </div>
                        )}
                        <div className="space-y-1">
                            <Label>{t('enterpriseIntegrations.confluence.instanceLabel')}</Label>
                            <Select
                                value={importInstanceId}
                                onValueChange={(val) => {
                                    setImportInstanceId(val);
                                    if (importError) setImportError(null);
                                }}
                            >
                                <SelectTrigger>
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    {confluenceInstances.map((inst) => (
                                        <SelectItem key={inst.id} value={String(inst.id)}>
                                            {inst.name}
                                        </SelectItem>
                                    ))}
                                </SelectContent>
                            </Select>
                        </div>

                        <div className="space-y-1.5">
                            <div className="flex items-center justify-between gap-2">
                                <Label>{t('enterpriseIntegrations.confluence.spaceKey')}</Label>
                                {importInstanceId && (
                                    <button
                                        type="button"
                                        disabled={loadingSpacesFor === importInstanceId}
                                        onClick={() => void loadRemoteSpaces(importInstanceId)}
                                        className="inline-flex cursor-pointer items-center gap-1 text-[11px] font-medium text-[var(--accent-fg)] hover:underline disabled:opacity-50"
                                    >
                                        {loadingSpacesFor === importInstanceId ? (
                                            <Loader2 className="h-3 w-3 animate-spin" />
                                        ) : (
                                            <RefreshCw className="h-3 w-3" />
                                        )}
                                        <span>
                                            {loadingSpacesFor === importInstanceId
                                                ? t('enterpriseIntegrations.confluence.loadingSpaces')
                                                : t('enterpriseIntegrations.confluence.refreshSpaces')}
                                        </span>
                                    </button>
                                )}
                            </div>

                            {importSpaces.length > 0 && (
                                <Select
                                    value={importSpaces.some((s) => s.key === importSpaceKey) ? importSpaceKey : ''}
                                    onValueChange={(val) => {
                                        setImportSpaceKey(val);
                                        if (importError) setImportError(null);
                                    }}
                                >
                                    <SelectTrigger className="h-8 text-xs" data-testid="import-space-select">
                                        <SelectValue
                                            placeholder={t('enterpriseIntegrations.confluence.chooseSpacePlaceholder')}
                                        />
                                    </SelectTrigger>
                                    <SelectContent>
                                        {importSpaces.map((sp) => (
                                            <SelectItem key={sp.key} value={sp.key}>
                                                <span className="font-mono font-semibold">{sp.key}</span> — {sp.name}
                                            </SelectItem>
                                        ))}
                                    </SelectContent>
                                </Select>
                            )}

                            <Input
                                value={importSpaceKey}
                                onChange={(e) => {
                                    setImportSpaceKey(e.target.value);
                                    if (importError) setImportError(null);
                                }}
                                placeholder="ENG"
                                required
                                data-testid="import-space-key-input"
                            />
                            {spaceMappings.length > 0 && (
                                <div className="flex flex-wrap items-center gap-1 pt-0.5">
                                    {spaceMappings.map((m) => (
                                        <button
                                            key={m.id}
                                            type="button"
                                            onClick={() => {
                                                setImportSpaceKey(m.space_key);
                                                setImportInstanceId(String(m.confluence_instance_id));
                                                if (importError) setImportError(null);
                                            }}
                                            className="cursor-pointer rounded border border-[var(--border-default)] bg-[var(--bg-subtle)] px-1.5 py-0.5 font-mono text-[11px] text-[var(--text-secondary)] hover:border-[var(--accent-primary)] hover:text-[var(--accent-fg)]"
                                        >
                                            {m.space_key}
                                        </button>
                                    ))}
                                </div>
                            )}
                        </div>

                        <div className="space-y-1">
                            <Label>{t('enterpriseIntegrations.confluence.maxPagesLabel')}</Label>
                            <Select value={importLimit} onValueChange={setImportLimit}>
                                <SelectTrigger className="h-9 text-xs" data-testid="import-limit-select">
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    <SelectItem value="all">
                                        {t('enterpriseIntegrations.confluence.maxPagesAll')}
                                    </SelectItem>
                                    <SelectItem value="250">
                                        {t('enterpriseIntegrations.confluence.maxPagesCount', { count: 250 })}
                                    </SelectItem>
                                    <SelectItem value="100">
                                        {t('enterpriseIntegrations.confluence.maxPagesCount', { count: 100 })}
                                    </SelectItem>
                                    <SelectItem value="50">
                                        {t('enterpriseIntegrations.confluence.maxPagesCount', { count: 50 })}
                                    </SelectItem>
                                    <SelectItem value="25">
                                        {t('enterpriseIntegrations.confluence.maxPagesCount', { count: 25 })}
                                    </SelectItem>
                                </SelectContent>
                            </Select>
                        </div>

                        <label className="flex items-start gap-2.5 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-2.5 text-xs">
                            <Switch checked={autoPromote} onCheckedChange={setAutoPromote} className="mt-0.5" />
                            <span className="space-y-0.5">
                                <span className="block font-medium text-[var(--text-primary)]">
                                    {t('enterpriseIntegrations.confluence.autoPromoteLabel')}
                                </span>
                                <span className="block text-[11px] text-[var(--text-muted)]">
                                    {t('enterpriseIntegrations.confluence.autoPromoteHint')}
                                </span>
                            </span>
                        </label>

                        {autoPromote && (
                            <>
                                <ConfluenceTargetFields
                                    projectId={project.id}
                                    value={importTarget}
                                    onChange={setImportTarget}
                                />
                                <div className="space-y-1">
                                    <Label>{t('enterpriseIntegrations.confluence.updateModeLabel')}</Label>
                                    <ConfluenceUpdateModeSelect value={updateMode} onChange={setUpdateMode} />
                                </div>
                            </>
                        )}

                        <p className="text-[11px] text-[var(--text-muted)]">
                            {t('enterpriseIntegrations.confluence.accessHint')}
                        </p>

                        <div className="flex flex-col-reverse gap-2 sm:flex-row sm:justify-end">
                            <Button type="button" variant="outline" onClick={() => setImportOpen(false)}>
                                {t('common.cancel')}
                            </Button>
                            <Button type="submit" disabled={importing} data-testid="submit-confluence-import-btn">
                                {importing
                                    ? t('enterpriseIntegrations.confluence.importRunning')
                                    : t('enterpriseIntegrations.confluence.importButton')}
                            </Button>
                        </div>
                    </form>
                </DialogContent>
            </Dialog>

            {/* Draft Viewer Dialog */}
            <Dialog open={Boolean(activeDraft)} onOpenChange={(o) => !o && setActiveDraft(null)}>
                <DialogContent
                    className="max-h-[85dvh] max-w-3xl"
                    data-testid="draft-viewer-dialog"
                    header={
                        activeDraft ? (
                            <DialogHeader>
                                <DialogTitle className="flex items-center justify-between gap-2 pr-6">
                                    <span className="truncate">{activeDraft.title}</span>
                                    <div className="flex shrink-0 items-center gap-1.5">
                                        {activeDraft.promoted_page_url && (
                                            <Button asChild size="sm" variant="outline" className="h-7 gap-1 text-xs">
                                                <Link href={activeDraft.promoted_page_url}>
                                                    <BookOpen className="h-3.5 w-3.5" />
                                                    <span>{t('docs.confluence.openDoc')}</span>
                                                </Link>
                                            </Button>
                                        )}
                                        {activeDraft.source_url && (
                                            <a
                                                href={activeDraft.source_url}
                                                target="_blank"
                                                rel="noreferrer"
                                                className="inline-flex items-center gap-1 text-xs font-normal text-[var(--accent-fg)] hover:underline"
                                            >
                                                <ExternalLink className="h-3.5 w-3.5" />
                                                <span>{t('enterpriseIntegrations.confluence.viewSource')}</span>
                                            </a>
                                        )}
                                    </div>
                                </DialogTitle>
                                <DialogDescription className="font-mono text-xs">
                                    #{activeDraft.external_page_id}
                                </DialogDescription>
                            </DialogHeader>
                        ) : undefined
                    }
                >
                    {activeDraft && (
                        <Tabs defaultValue="tiptap" className="w-full">
                            <TabsList>
                                <TabsTrigger value="tiptap">
                                    {t('enterpriseIntegrations.confluence.tabTiptap')}
                                </TabsTrigger>
                                <TabsTrigger value="markdown">
                                    {t('enterpriseIntegrations.confluence.tabMarkdown')}
                                </TabsTrigger>
                                <TabsTrigger value="html">{t('enterpriseIntegrations.confluence.tabHtml')}</TabsTrigger>
                                <TabsTrigger value="text">{t('enterpriseIntegrations.confluence.tabText')}</TabsTrigger>
                            </TabsList>
                            <TabsContent value="tiptap">
                                <div className="rounded-md border border-[var(--border-default)] bg-[var(--bg-canvas)] p-4">
                                    <TipTapRenderer
                                        doc={activeDraft.content_json ?? null}
                                        fallbackText={activeDraft.content_stripped}
                                    />
                                </div>
                            </TabsContent>
                            <TabsContent value="markdown" className="space-y-2">
                                <div className="flex justify-end">
                                    <Button
                                        type="button"
                                        size="sm"
                                        variant="outline"
                                        onClick={() => void copyMarkdown(activeDraft.content_markdown ?? '')}
                                    >
                                        {copiedMd ? (
                                            <Check className="mr-1.5 h-3.5 w-3.5 text-[var(--status-done-fg)]" />
                                        ) : (
                                            <Copy className="mr-1.5 h-3.5 w-3.5" />
                                        )}
                                        {t('common.copy')}
                                    </Button>
                                </div>
                                <pre className="max-h-96 overflow-auto rounded-md border border-[var(--border-default)] bg-[var(--bg-surface)] p-3 font-mono text-xs whitespace-pre-wrap">
                                    {activeDraft.content_markdown}
                                </pre>
                            </TabsContent>
                            <TabsContent value="html">
                                <pre className="max-h-96 overflow-auto rounded-md border border-[var(--border-default)] bg-[var(--bg-surface)] p-3 font-mono text-xs whitespace-pre-wrap">
                                    {activeDraft.content_html}
                                </pre>
                            </TabsContent>
                            <TabsContent value="text">
                                <pre className="max-h-96 overflow-auto rounded-md border border-[var(--border-default)] bg-[var(--bg-surface)] p-3 font-mono text-xs whitespace-pre-wrap">
                                    {activeDraft.content_stripped}
                                </pre>
                            </TabsContent>
                        </Tabs>
                    )}
                </DialogContent>
            </Dialog>

            <PageImportModal
                open={archiveImportOpen}
                onOpenChange={setArchiveImportOpen}
                mode="confluence_archive"
                space={{
                    scope: 'project',
                    project: {
                        id: project.id,
                        key: project.key,
                        name: project.name,
                        avatar_color: project.avatar_color,
                        avatar_url: project.avatar_url,
                    },
                }}
            />
        </ProjectLayout>
    );
}
