import { router } from '@inertiajs/react';
import { echo, echoIsConfigured } from '@laravel/echo-react';
import { AlertTriangle, CheckCircle2, FileArchive, FolderTree, Loader2, Upload, XCircle } from 'lucide-react';
import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { toast } from 'sonner';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Switch } from '@/components/ui/switch';
import { useTranslation } from '@/i18n';
import { formatBytes, isUntitled } from '@/lib/docsApi';
import { isDrawioFilename } from '@/lib/drawio';
import { bundleImportFiles, importBundleProblem } from '@/lib/importBundle';
import { buildJsonHeaders, buildUploadHeaders } from '@/lib/http';
import type {
    DocsSpace,
    ImportBatchAcceptedResponse,
    ImportBatchProgress,
    ImportConflictStrategy,
    ImportPreviewNode,
    ImportPreviewResponse,
    ImportSummary,
    ImportWarning,
    PageTreeItem,
} from '@/types/docs';
import { DocPageIcon } from '@/components/icons/DocsIcons';

const ROOT_PARENT_VALUE = '__root__';
const DOCS_ACCEPTED_EXTENSIONS = new Set(['md', 'markdown', 'html', 'htm', 'docx', 'zip']);
const CONFLUENCE_ACCEPTED_EXTENSIONS = new Set(['zip']);

export function isSupportedDocsImportFile(file: File): boolean {
    if (isDrawioFilename(file.name)) return true;
    const ext = file.name.split('.').pop()?.toLowerCase() ?? '';
    return DOCS_ACCEPTED_EXTENSIONS.has(ext);
}

function warningText(w: ImportWarning): string {
    if (typeof w === 'string') return w;
    return w.path ? `${w.path}: ${w.message}` : w.message;
}

function extractApiError(body: unknown, fallback: string): string {
    if (!body || typeof body !== 'object') return fallback;
    const rec = body as Record<string, unknown>;
    if (rec.errors && typeof rec.errors === 'object') {
        const first = Object.values(rec.errors as Record<string, unknown>)[0];
        if (typeof first === 'string') return first;
        if (Array.isArray(first) && typeof first[0] === 'string') return first[0];
    }
    return typeof rec.message === 'string' && rec.message ? rec.message : fallback;
}

interface PreviewTreeNode extends ImportPreviewNode {
    children: PreviewTreeNode[];
}

function buildPreviewTree(nodes: ImportPreviewNode[]): PreviewTreeNode[] {
    const map = new Map<string, PreviewTreeNode>();
    for (const n of nodes) {
        map.set(n.temp_id, { ...n, children: [] });
    }
    const roots: PreviewTreeNode[] = [];
    for (const n of nodes) {
        const item = map.get(n.temp_id)!;
        const parent = n.parent_temp_id ? map.get(n.parent_temp_id) : undefined;
        if (parent && parent.temp_id !== item.temp_id) {
            parent.children.push(item);
        } else {
            roots.push(item);
        }
    }
    return roots;
}

function PreviewTreeRow({ node, depth }: { node: PreviewTreeNode; depth: number }) {
    const { t } = useTranslation();
    return (
        <div>
            <div
                className="flex items-center justify-between gap-2 rounded px-2 py-1.5 text-xs hover:bg-[var(--bg-hover)]"
                style={{ paddingLeft: `${depth * 16 + 8}px` }}
            >
                <div className="flex min-w-0 items-center gap-1.5">
                    <DocPageIcon className="h-3.5 w-3.5 shrink-0" />
                    <span className="truncate font-medium text-[var(--text-primary)]">{node.title}</span>
                    {node.source_path && (
                        <span className="hidden truncate font-mono text-[11px] text-[var(--text-muted)] sm:inline">
                            {node.source_path}
                        </span>
                    )}
                </div>
                <Badge variant={node.conflict === 'exists' ? 'warning' : 'outline'} className="shrink-0 text-[10px]">
                    {node.conflict === 'exists' ? t('docs.import.conflictExists') : t('docs.import.conflictNone')}
                </Badge>
            </div>
            {node.children.map((child) => (
                <PreviewTreeRow key={child.temp_id} node={child} depth={depth + 1} />
            ))}
        </div>
    );
}

export interface PageImportModalProps {
    open: boolean;
    onOpenChange: (open: boolean) => void;
    space: DocsSpace;
    spaceId?: number | null;
    spaceKey?: string | null;
    tree?: PageTreeItem[];
    initialParentId?: number | null;
    initialFile?: File | null;
    mode?: 'docs' | 'confluence_archive';
    onSuccess?: (summary: ImportSummary) => void;
}

export function PageImportModal({
    open,
    onOpenChange,
    space,
    spaceId,
    spaceKey,
    tree = [],
    initialParentId = null,
    initialFile = null,
    mode = 'docs',
    onSuccess,
}: PageImportModalProps) {
    const { t } = useTranslation();
    const fileInputRef = useRef<HTMLInputElement>(null);
    const effectiveSpaceId = spaceId ?? space.id ?? null;
    const effectiveSpaceKey = spaceKey ?? space.key ?? null;

    const isConfluenceArchive = mode === 'confluence_archive';
    const [file, setFile] = useState<File | null>(initialFile);
    const [bundledCount, setBundledCount] = useState(0);
    const [dragActive, setDragActive] = useState(false);
    const [parentId, setParentId] = useState<string>(initialParentId ? String(initialParentId) : ROOT_PARENT_VALUE);
    const [conflictStrategy, setConflictStrategy] = useState<ImportConflictStrategy>('create_copy');
    const [mirrorRemoteImages, setMirrorRemoteImages] = useState(false);
    const [confluenceSpaceKey, setConfluenceSpaceKey] = useState('IMPORTED');

    const [previewing, setPreviewing] = useState(false);
    const [importing, setImporting] = useState(false);
    const [error, setError] = useState<string | null>(null);
    const [preview, setPreview] = useState<ImportPreviewResponse | null>(null);
    const [activeBatchId, setActiveBatchId] = useState<number | null>(null);
    const [progress, setProgress] = useState<ImportBatchProgress | null>(null);
    const [summary, setSummary] = useState<ImportSummary | null>(null);

    const previewUrl =
        space.scope === 'project' && space.project
            ? `/projects/${space.project.id}/docs/import/preview`
            : '/docs/import/preview';
    const importUrl =
        space.scope === 'project' && space.project ? `/projects/${space.project.id}/docs/import` : '/docs/import';
    const confluenceArchiveUrl = space.project ? `/projects/${space.project.id}/confluence/import-archive` : '';

    const resetState = useCallback((nextFile: File | null, nextParentId: number | null) => {
        setFile(nextFile);
        setBundledCount(0);
        setParentId(nextParentId ? String(nextParentId) : ROOT_PARENT_VALUE);
        setConflictStrategy('create_copy');
        setMirrorRemoteImages(false);
        setPreviewing(false);
        setImporting(false);
        setError(null);
        setPreview(null);
        setActiveBatchId(null);
        setProgress(null);
        setSummary(null);
    }, []);

    useEffect(() => {
        if (open) {
            resetState(initialFile ?? null, initialParentId ?? null);
        }
    }, [open, initialFile, initialParentId, resetState]);

    const previewTree = useMemo(() => (preview ? buildPreviewTree(preview.tree) : []), [preview]);

    const activePages = useMemo(() => tree.filter((p) => !p.archived_at), [tree]);

    const acceptAttr = isConfluenceArchive ? '.zip' : '.md,.markdown,.html,.htm,.docx,.zip,.drawio,.dio,.svg,image/*';

    const selectFiles = async (candidates: File[]) => {
        if (candidates.length === 0) return;
        const bundled = candidates.length > 1 && !isConfluenceArchive;
        if (bundled) {
            const problem = importBundleProblem(candidates);
            if (problem) {
                setError(t(`docs.import.${problem}`));
                return;
            }
        }
        const candidate = bundled ? await bundleImportFiles(candidates) : candidates[0];
        const ext = candidate.name.split('.').pop()?.toLowerCase() ?? '';
        const allowed = isConfluenceArchive
            ? CONFLUENCE_ACCEPTED_EXTENSIONS.has(ext)
            : isSupportedDocsImportFile(candidate);
        if (!allowed) {
            setError(t('docs.import.unsupportedType'));
            return;
        }
        setBundledCount(bundled ? candidates.length : 0);
        setError(null);
        setPreview(null);
        setSummary(null);
        setActiveBatchId(null);
        setProgress(null);
        setFile(candidate);
    };

    const runPreview = async () => {
        if (!file) return;
        setPreviewing(true);
        setError(null);

        const form = new FormData();
        form.append('file', file);
        form.append('scope', space.scope);
        if (effectiveSpaceId) {
            form.append('space_id', String(effectiveSpaceId));
        }
        if (effectiveSpaceKey) {
            form.append('space_key', effectiveSpaceKey);
        }
        if (space.scope === 'project' && space.project) {
            form.append('project_id', String(space.project.id));
        }
        if (parentId !== ROOT_PARENT_VALUE) {
            form.append('parent_id', parentId);
        }
        form.append('mirror_remote_images', mirrorRemoteImages ? '1' : '0');

        try {
            const res = await fetch(previewUrl, {
                method: 'POST',
                credentials: 'same-origin',
                headers: buildUploadHeaders(),
                body: form,
            });
            const body = (await res.json().catch(() => null)) as ImportPreviewResponse | Record<string, unknown> | null;
            if (!res.ok || !body || !('batch_id' in body)) {
                setError(extractApiError(body, t('docs.import.failed')));
                return;
            }
            setPreview(body as ImportPreviewResponse);
        } catch {
            setError(t('docs.import.failed'));
        } finally {
            setPreviewing(false);
        }
    };

    const completeImport = useCallback(
        (result: ImportSummary) => {
            setSummary(result);
            setActiveBatchId(null);
            setImporting(false);
            router.reload({ only: ['docs'] });
            onSuccess?.(result);
        },
        [onSuccess],
    );

    const runImport = async () => {
        if (!preview) return;
        setImporting(true);
        setError(null);

        try {
            const res = await fetch(importUrl, {
                method: 'POST',
                credentials: 'same-origin',
                headers: buildJsonHeaders(),
                body: JSON.stringify({
                    batch_id: preview.batch_id,
                    conflict_strategy: conflictStrategy,
                    parent_id: parentId === ROOT_PARENT_VALUE ? null : Number(parentId),
                    mirror_remote_images: mirrorRemoteImages,
                    ...(effectiveSpaceId ? { space_id: effectiveSpaceId } : {}),
                    ...(effectiveSpaceKey ? { space_key: effectiveSpaceKey } : {}),
                }),
            });
            const body = (await res.json().catch(() => null)) as
                | ImportSummary
                | ImportBatchAcceptedResponse
                | Record<string, unknown>
                | null;

            if (!res.ok || !body) {
                setError(extractApiError(body, t('docs.import.failed')));
                setImporting(false);
                return;
            }

            if (res.status === 202 && 'channel' in body) {
                const accepted = body as ImportBatchAcceptedResponse;
                setActiveBatchId(accepted.batch_id);
                setProgress({
                    batch_id: accepted.batch_id,
                    status: accepted.status,
                    processed_pages: 0,
                    total_pages: accepted.total_pages,
                    created_count: 0,
                    updated_count: 0,
                    skipped_count: 0,
                    warnings: [],
                });
                return;
            }

            completeImport(body as ImportSummary);
        } catch {
            setError(t('docs.import.failed'));
            setImporting(false);
        }
    };

    const runConfluenceArchiveImport = async () => {
        if (!file || !confluenceArchiveUrl) return;
        setImporting(true);
        setError(null);

        const form = new FormData();
        form.append('file', file);
        if (confluenceSpaceKey.trim()) {
            form.append('space_key', confluenceSpaceKey.trim().toUpperCase());
        }

        try {
            const res = await fetch(confluenceArchiveUrl, {
                method: 'POST',
                credentials: 'same-origin',
                headers: buildUploadHeaders(),
                body: form,
            });
            const body = (await res.json().catch(() => null)) as Record<string, unknown> | null;
            if (!res.ok) {
                setError(extractApiError(body, t('docs.import.failed')));
                return;
            }
            toast.success(t('docs.import.statusCompleted'));
            onOpenChange(false);
            router.reload();
        } catch {
            setError(t('docs.import.failed'));
        } finally {
            setImporting(false);
        }
    };

    // Subscribe to Reverb progress events + fallback polling for async batches (> 10 pages)
    useEffect(() => {
        if (!open || activeBatchId === null) return;

        let cancelled = false;
        const channelName = `doc-imports.${activeBatchId}`;
        let echoChannel: { listen: (event: string, callback: (payload: unknown) => void) => unknown } | null = null;

        const handleProgressPayload = (payload: ImportBatchProgress) => {
            if (cancelled || payload.batch_id !== activeBatchId) return;
            setProgress(payload);
            if (payload.status === 'completed') {
                const resolvedSummary: ImportSummary = payload.summary ?? {
                    batch_id: payload.batch_id,
                    status: 'completed',
                    created: payload.created_count,
                    updated: payload.updated_count,
                    skipped: payload.skipped_count,
                    assets_stored: payload.assets_count ?? 0,
                    pages: [],
                    warnings: payload.warnings ?? [],
                };
                completeImport(resolvedSummary);
            } else if (payload.status === 'failed') {
                setError(payload.error_message || t('docs.import.failed'));
                setActiveBatchId(null);
                setImporting(false);
            }
        };

        try {
            if (echoIsConfigured()) {
                echoChannel = echo().private(channelName);
                echoChannel.listen('.doc_import.progress', (raw: unknown) => {
                    handleProgressPayload(raw as ImportBatchProgress);
                });
                echoChannel.listen('doc_import.progress', (raw: unknown) => {
                    handleProgressPayload(raw as ImportBatchProgress);
                });
            }
        } catch {
            // Fallback polling below handles environments without active Reverb
        }

        const pollTimer = window.setInterval(async () => {
            if (cancelled) return;
            try {
                const res = await fetch(`/docs/import/${activeBatchId}`, {
                    headers: { Accept: 'application/json' },
                    credentials: 'same-origin',
                });
                if (!res.ok) return;
                const data = (await res.json().catch(() => null)) as ImportBatchProgress | null;
                if (data) handleProgressPayload(data);
            } catch {
                // Ignore transient poll failure
            }
        }, 1500);

        return () => {
            cancelled = true;
            window.clearInterval(pollTimer);
            try {
                if (echoChannel) {
                    echo().leave(channelName);
                }
            } catch {
                // ignore
            }
        };
    }, [activeBatchId, completeImport, open, t]);

    const progressPercent =
        progress && progress.total_pages > 0
            ? Math.min(100, Math.round((progress.processed_pages / progress.total_pages) * 100))
            : 0;

    return (
        <Dialog open={open} onOpenChange={onOpenChange}>
            <DialogContent
                className="max-w-2xl"
                data-testid="page-import-modal"
                header={
                    <DialogHeader>
                        <DialogTitle className="flex items-center gap-2">
                            <FileArchive className="h-5 w-5 text-[var(--accent-fg)]" />
                            <span>
                                {isConfluenceArchive ? t('docs.import.confluenceArchiveMode') : t('docs.import.title')}
                            </span>
                        </DialogTitle>
                        <DialogDescription>
                            {isConfluenceArchive
                                ? t('docs.import.confluenceArchiveHint')
                                : t('docs.import.description')}
                        </DialogDescription>
                    </DialogHeader>
                }
            >
                <div className="space-y-4">
                    {error && (
                        <div
                            role="alert"
                            data-testid="import-error-alert"
                            className="flex items-start gap-2 rounded-lg border border-[var(--danger-fg)]/30 bg-[var(--danger-bg)] px-3 py-2 text-xs text-[var(--danger-fg)]"
                        >
                            <XCircle className="mt-0.5 h-4 w-4 shrink-0" />
                            <span className="flex-1">{error}</span>
                        </div>
                    )}

                    {/* Step 3: Completion summary */}
                    {summary && (
                        <div className="space-y-4" data-testid="import-summary">
                            <div className="flex items-center gap-2 rounded-lg border border-[var(--success-fg)]/30 bg-[var(--success-bg)] px-3 py-2.5 text-sm text-[var(--success-fg)]">
                                <CheckCircle2 className="h-4 w-4 shrink-0" />
                                <span className="font-medium">{t('docs.import.statusCompleted')}</span>
                            </div>

                            <div className="flex flex-wrap gap-2">
                                <Badge variant="success">
                                    {t('docs.import.summaryCreated', { count: summary.created })}
                                </Badge>
                                <Badge variant="primary">
                                    {t('docs.import.summaryUpdated', { count: summary.updated })}
                                </Badge>
                                <Badge variant="outline">
                                    {t('docs.import.summarySkipped', { count: summary.skipped })}
                                </Badge>
                                <Badge variant="outline">
                                    {t('docs.import.summaryAssets', { count: summary.assets_stored })}
                                </Badge>
                            </div>

                            {summary.warnings.length > 0 && (
                                <div className="space-y-1.5 rounded-lg border border-[var(--warning-fg)]/30 bg-[var(--warning-bg)] p-3 text-xs text-[var(--warning-fg)]">
                                    <p className="flex items-center gap-1.5 font-semibold">
                                        <AlertTriangle className="h-3.5 w-3.5" />
                                        {t('docs.import.warningsTitle', { count: summary.warnings.length })}
                                    </p>
                                    <ul className="max-h-32 list-disc space-y-0.5 overflow-y-auto pl-4">
                                        {summary.warnings.map((w, idx) => (
                                            <li key={idx}>{warningText(w)}</li>
                                        ))}
                                    </ul>
                                </div>
                            )}

                            <div className="flex justify-end gap-2">
                                {summary.pages[0] && (
                                    <Button
                                        type="button"
                                        variant="outline"
                                        onClick={() => {
                                            const firstUrl = summary.pages[0].url;
                                            onOpenChange(false);
                                            router.visit(firstUrl);
                                        }}
                                        data-testid="import-open-first-page"
                                    >
                                        {t('docs.import.openFirstPage')}
                                    </Button>
                                )}
                                <Button type="button" onClick={() => onOpenChange(false)} data-testid="import-done-btn">
                                    {t('docs.import.done')}
                                </Button>
                            </div>
                        </div>
                    )}

                    {/* Async progress view */}
                    {!summary && activeBatchId !== null && progress && (
                        <div
                            className="space-y-3 rounded-lg border border-[var(--border-default)] bg-[var(--bg-surface)] p-4"
                            data-testid="import-progress"
                        >
                            <div className="flex items-center justify-between gap-2 text-sm font-medium text-[var(--text-primary)]">
                                <span className="flex items-center gap-2">
                                    <Loader2 className="h-4 w-4 animate-spin text-[var(--accent-fg)]" />
                                    {progress.status === 'pending'
                                        ? t('docs.import.statusPending')
                                        : t('docs.import.statusRunning')}
                                </span>
                                <span className="font-mono text-xs text-[var(--text-muted)]">{progressPercent}%</span>
                            </div>
                            <div className="h-2 w-full overflow-hidden rounded-full bg-[var(--bg-subtle)]">
                                <div
                                    className="h-full bg-[var(--accent-primary)] transition-all duration-300"
                                    style={{ width: `${progressPercent}%` }}
                                />
                            </div>
                            <p className="text-xs text-[var(--text-muted)]">
                                {t('docs.import.progressLabel', {
                                    processed: progress.processed_pages,
                                    total: progress.total_pages,
                                })}
                            </p>
                        </div>
                    )}

                    {/* File dropzone + options */}
                    {!summary && activeBatchId === null && (
                        <>
                            <input
                                ref={fileInputRef}
                                type="file"
                                accept={acceptAttr}
                                multiple={!isConfluenceArchive}
                                className="hidden"
                                data-testid="import-file-input"
                                onChange={(e) => {
                                    void selectFiles(Array.from(e.target.files ?? []));
                                    e.target.value = '';
                                }}
                            />

                            <div
                                onDragOver={(e) => {
                                    e.preventDefault();
                                    setDragActive(true);
                                }}
                                onDragLeave={() => setDragActive(false)}
                                onDrop={(e) => {
                                    e.preventDefault();
                                    setDragActive(false);
                                    void selectFiles(Array.from(e.dataTransfer.files ?? []));
                                }}
                                className={`flex flex-col items-center justify-center gap-2 rounded-lg border-2 border-dashed px-4 py-6 text-center transition-colors ${
                                    dragActive
                                        ? 'border-[var(--accent-primary)] bg-[var(--accent-subtle)]'
                                        : 'border-[var(--border-default)] bg-[var(--bg-surface)]'
                                }`}
                                data-testid="import-dropzone"
                            >
                                <Upload className="h-6 w-6 text-[var(--accent-fg)]" />
                                {file ? (
                                    <div className="space-y-1">
                                        <p className="text-xs font-medium text-[var(--text-muted)]">
                                            {t('docs.import.selectedFile')}
                                        </p>
                                        <p className="text-sm font-semibold text-[var(--text-primary)]">
                                            {bundledCount
                                                ? t('docs.import.selectedFiles', { count: bundledCount })
                                                : file.name}{' '}
                                            <span className="font-normal text-[var(--text-muted)]">
                                                ({formatBytes(file.size)})
                                            </span>
                                        </p>
                                    </div>
                                ) : (
                                    <>
                                        <p className="text-sm font-medium text-[var(--text-primary)]">
                                            {t('docs.import.dropzoneTitle')}
                                        </p>
                                        <p className="text-xs text-[var(--text-muted)]">
                                            {isConfluenceArchive
                                                ? t('docs.import.confluenceArchiveHint')
                                                : t('docs.import.dropzoneHint')}
                                        </p>
                                    </>
                                )}
                                <Button
                                    type="button"
                                    size="sm"
                                    variant="outline"
                                    onClick={() => fileInputRef.current?.click()}
                                    data-testid="import-browse-btn"
                                >
                                    {file ? t('docs.import.changeFile') : t('docs.import.chooseFile')}
                                </Button>
                            </div>

                            {isConfluenceArchive ? (
                                <div className="space-y-3">
                                    <div className="space-y-1">
                                        <Label htmlFor="confluence-archive-space-key">
                                            {t('enterpriseIntegrations.confluence.spaceKey')}
                                        </Label>
                                        <Input
                                            id="confluence-archive-space-key"
                                            value={confluenceSpaceKey}
                                            onChange={(e) => setConfluenceSpaceKey(e.target.value)}
                                            placeholder="ENG"
                                            data-testid="confluence-archive-space-key-input"
                                        />
                                    </div>
                                    <div className="flex justify-end gap-2">
                                        <Button type="button" variant="ghost" onClick={() => onOpenChange(false)}>
                                            {t('common.cancel')}
                                        </Button>
                                        <Button
                                            type="button"
                                            disabled={!file || importing}
                                            onClick={() => void runConfluenceArchiveImport()}
                                            data-testid="confluence-archive-submit-btn"
                                        >
                                            {importing ? t('docs.import.importing') : t('docs.import.title')}
                                        </Button>
                                    </div>
                                </div>
                            ) : (
                                <>
                                    <div className="grid gap-3 sm:grid-cols-2">
                                        <div className="space-y-1">
                                            <Label>{t('docs.import.parentPage')}</Label>
                                            <Select value={parentId} onValueChange={setParentId}>
                                                <SelectTrigger data-testid="import-parent-select">
                                                    <SelectValue />
                                                </SelectTrigger>
                                                <SelectContent>
                                                    <SelectItem value={ROOT_PARENT_VALUE}>
                                                        {t('docs.import.topLevel')}
                                                    </SelectItem>
                                                    {activePages.map((p) => (
                                                        <SelectItem key={p.id} value={String(p.id)}>
                                                            {p.icon_emoji ? `${p.icon_emoji} ` : ''}
                                                            {isUntitled(p.title) ? t('docs.untitled') : p.title}
                                                        </SelectItem>
                                                    ))}
                                                </SelectContent>
                                            </Select>
                                        </div>

                                        <div className="space-y-1">
                                            <Label>{t('docs.import.conflictStrategy')}</Label>
                                            <Select
                                                value={conflictStrategy}
                                                onValueChange={(v) => setConflictStrategy(v as ImportConflictStrategy)}
                                            >
                                                <SelectTrigger data-testid="import-conflict-select">
                                                    <SelectValue />
                                                </SelectTrigger>
                                                <SelectContent>
                                                    <SelectItem value="create_copy">
                                                        {t('docs.import.strategyCreateCopy')}
                                                    </SelectItem>
                                                    <SelectItem value="overwrite">
                                                        {t('docs.import.strategyOverwrite')}
                                                    </SelectItem>
                                                    <SelectItem value="skip">
                                                        {t('docs.import.strategySkip')}
                                                    </SelectItem>
                                                </SelectContent>
                                            </Select>
                                        </div>
                                    </div>

                                    <p className="text-[11px] text-[var(--text-muted)]">
                                        {conflictStrategy === 'create_copy'
                                            ? t('docs.import.strategyCreateCopyDesc')
                                            : conflictStrategy === 'overwrite'
                                              ? t('docs.import.strategyOverwriteDesc')
                                              : t('docs.import.strategySkipDesc')}
                                    </p>

                                    <div className="flex items-center justify-between gap-3 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 py-2.5">
                                        <div className="space-y-0.5">
                                            <Label htmlFor="mirror-remote-images" className="text-xs font-medium">
                                                {t('docs.import.mirrorRemoteImages')}
                                            </Label>
                                            <p className="text-[11px] text-[var(--text-muted)]">
                                                {t('docs.import.mirrorRemoteImagesHint')}
                                            </p>
                                        </div>
                                        <Switch
                                            id="mirror-remote-images"
                                            checked={mirrorRemoteImages}
                                            onCheckedChange={(checked) => {
                                                setMirrorRemoteImages(checked);
                                                setPreview(null);
                                            }}
                                            data-testid="import-mirror-switch"
                                        />
                                    </div>

                                    {/* Step 1 Preview Tree */}
                                    {preview && (
                                        <div className="space-y-2.5" data-testid="import-preview-panel">
                                            <div className="flex flex-wrap items-center justify-between gap-2 text-xs">
                                                <span className="flex items-center gap-1.5 font-semibold text-[var(--text-primary)]">
                                                    <FolderTree className="h-3.5 w-3.5 text-[var(--accent-fg)]" />
                                                    {t('docs.import.previewSummary', {
                                                        pages: preview.total_pages,
                                                        assets: preview.assets_count,
                                                    })}
                                                </span>
                                            </div>

                                            {previewTree.length === 0 ? (
                                                <p className="rounded-md border border-[var(--border-default)] px-3 py-4 text-center text-xs text-[var(--text-muted)]">
                                                    {t('docs.import.emptyTree')}
                                                </p>
                                            ) : (
                                                <div className="max-h-56 overflow-y-auto rounded-lg border border-[var(--border-default)] bg-[var(--bg-canvas)] p-1">
                                                    {previewTree.map((node) => (
                                                        <PreviewTreeRow key={node.temp_id} node={node} depth={0} />
                                                    ))}
                                                </div>
                                            )}

                                            {preview.warnings.length > 0 && (
                                                <div className="space-y-1 rounded-lg border border-[var(--warning-fg)]/30 bg-[var(--warning-bg)] p-2.5 text-xs text-[var(--warning-fg)]">
                                                    <p className="flex items-center gap-1.5 font-semibold">
                                                        <AlertTriangle className="h-3.5 w-3.5" />
                                                        {t('docs.import.warningsTitle', {
                                                            count: preview.warnings.length,
                                                        })}
                                                    </p>
                                                    <ul className="max-h-24 list-disc space-y-0.5 overflow-y-auto pl-4">
                                                        {preview.warnings.map((w, idx) => (
                                                            <li key={idx}>{warningText(w)}</li>
                                                        ))}
                                                    </ul>
                                                </div>
                                            )}
                                        </div>
                                    )}

                                    <div className="flex justify-end gap-2 pt-1">
                                        <Button type="button" variant="ghost" onClick={() => onOpenChange(false)}>
                                            {t('common.cancel')}
                                        </Button>
                                        {!preview ? (
                                            <Button
                                                type="button"
                                                disabled={!file || previewing}
                                                onClick={() => void runPreview()}
                                                data-testid="import-preview-btn"
                                            >
                                                {previewing
                                                    ? t('docs.import.previewing')
                                                    : t('docs.import.previewButton')}
                                            </Button>
                                        ) : (
                                            <Button
                                                type="button"
                                                disabled={importing || preview.total_pages === 0}
                                                onClick={() => void runImport()}
                                                data-testid="import-confirm-btn"
                                            >
                                                {importing
                                                    ? t('docs.import.importing')
                                                    : t('docs.import.importButton', { count: preview.total_pages })}
                                            </Button>
                                        )}
                                    </div>
                                </>
                            )}
                        </>
                    )}
                </div>
            </DialogContent>
        </Dialog>
    );
}

export default PageImportModal;
