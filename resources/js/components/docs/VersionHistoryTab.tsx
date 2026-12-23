import { ArrowLeftRight, Columns2, FileDiff, History, Pencil, Plus, RotateCcw, Save, Tag } from 'lucide-react';
import { useCallback, useEffect, useMemo, useState } from 'react';
import { toast } from 'sonner';
import { TipTapRenderer } from '@/components/editor/TipTapEditor';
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
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Skeleton } from '@/components/ui/skeleton';
import { Textarea } from '@/components/ui/textarea';
import { useTranslation } from '@/i18n';
import { docsRequest, isUntitled } from '@/lib/docsApi';
import type {
    DiffBlock,
    DiffInlineSegment,
    PageVersionDetail,
    PageVersionDiff,
    PageVersionSummary,
    SnapshotReason,
    TipTapDoc,
} from '@/types/docs';

export type RestoredVersion = {
    id: number;
    title: string;
    content_version: number;
    content_json: TipTapDoc;
    updated_at: string;
    restored_from: number;
};

type VersionDiffResponse = PageVersionDiff & {
    added_count?: number;
    removed_count?: number;
    modified_count?: number;
    unchanged_count?: number;
};

const REASON_VARIANT: Record<SnapshotReason, 'default' | 'primary' | 'warning' | 'success'> = {
    auto: 'default',
    manual: 'primary',
    pre_restore: 'warning',
    pre_major_edit: 'success',
    approval: 'primary',
};

function dayKey(iso: string): string {
    const d = new Date(iso);
    return `${d.getFullYear()}-${d.getMonth()}-${d.getDate()}`;
}

function versionLabel(v: PageVersionSummary): string {
    return v.version_name ? `v${v.version_number} · ${v.version_name}` : `v${v.version_number}`;
}

function renderSegments(segments: DiffInlineSegment[], side: 'all' | 'old' | 'new') {
    return segments.map((seg, i) => {
        if (side === 'old' && seg.kind === 'added') return null;
        if (side === 'new' && seg.kind === 'removed') return null;
        if (seg.kind === 'added') {
            return (
                <ins
                    key={i}
                    className="rounded-xs bg-emerald-500/20 px-0.5 text-emerald-800 no-underline dark:bg-emerald-500/25 dark:text-emerald-200"
                >
                    {seg.text}
                </ins>
            );
        }
        if (seg.kind === 'removed') {
            return (
                <del
                    key={i}
                    className="rounded-xs bg-rose-500/20 px-0.5 text-rose-800 line-through dark:bg-rose-500/25 dark:text-rose-200"
                >
                    {seg.text}
                </del>
            );
        }
        return <span key={i}>{seg.text}</span>;
    });
}

export function DiffBlockInline({ block }: { block: DiffBlock }) {
    const typeTag = block.node_type ? (
        <span className="mb-1 inline-block rounded bg-[var(--bg-subtle)] px-1.5 py-0.5 font-mono text-[10px] uppercase tracking-wide text-[var(--text-muted)]">
            {block.node_type}
        </span>
    ) : null;

    if (block.kind === 'added') {
        return (
            <div className="rounded-md border border-emerald-500/30 border-l-4 border-l-emerald-500 bg-emerald-500/10 px-3 py-2 text-sm text-[var(--text-primary)]">
                {typeTag}
                <div className="flex items-start gap-2 whitespace-pre-wrap break-words">
                    <span className="select-none font-mono text-xs font-bold text-emerald-700 dark:text-emerald-300">
                        +
                    </span>
                    <span className="min-w-0 flex-1">{block.new_text}</span>
                </div>
            </div>
        );
    }

    if (block.kind === 'removed') {
        return (
            <div className="rounded-md border border-rose-500/30 border-l-4 border-l-rose-500 bg-rose-500/10 px-3 py-2 text-sm text-[var(--text-primary)]">
                {typeTag}
                <div className="flex items-start gap-2 whitespace-pre-wrap break-words">
                    <span className="select-none font-mono text-xs font-bold text-rose-700 dark:text-rose-300">-</span>
                    <span className="min-w-0 flex-1 line-through opacity-85">{block.old_text}</span>
                </div>
            </div>
        );
    }

    if (block.kind === 'modified') {
        const segments = block.inline_diff ?? [];
        return (
            <div className="rounded-md border border-amber-500/30 border-l-4 border-l-amber-500 bg-amber-500/5 px-3 py-2 text-sm text-[var(--text-primary)]">
                {typeTag}
                <div className="whitespace-pre-wrap break-words">
                    {segments.length > 0 ? (
                        renderSegments(segments, 'all')
                    ) : (
                        <>
                            <span className="block text-rose-700 line-through dark:text-rose-300">
                                {block.old_text}
                            </span>
                            <span className="block text-emerald-700 dark:text-emerald-300">{block.new_text}</span>
                        </>
                    )}
                </div>
            </div>
        );
    }

    return (
        <div className="rounded-md border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-3 py-2 text-sm text-[var(--text-secondary)]">
            {typeTag}
            <div className="whitespace-pre-wrap break-words">{block.new_text ?? block.old_text}</div>
        </div>
    );
}

function DiffBlockSideBySide({ block }: { block: DiffBlock }) {
    const segments = block.inline_diff ?? [];
    const oldText = block.old_text ?? '';
    const newText = block.new_text ?? '';

    const leftCell = (() => {
        if (block.kind === 'added') {
            return (
                <div className="min-h-[2.25rem] rounded-md border border-dashed border-[var(--border-subtle)] bg-[var(--bg-subtle)]/40 px-3 py-2" />
            );
        }
        if (block.kind === 'removed') {
            return (
                <div className="rounded-md border border-rose-500/35 bg-rose-500/10 px-3 py-2 text-sm text-[var(--text-primary)]">
                    <div className="whitespace-pre-wrap break-words line-through opacity-85">{oldText}</div>
                </div>
            );
        }
        if (block.kind === 'modified') {
            return (
                <div className="rounded-md border border-rose-500/25 bg-rose-500/5 px-3 py-2 text-sm text-[var(--text-primary)]">
                    <div className="whitespace-pre-wrap break-words">
                        {segments.length > 0 ? renderSegments(segments, 'old') : oldText}
                    </div>
                </div>
            );
        }
        return (
            <div className="rounded-md border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-3 py-2 text-sm text-[var(--text-secondary)]">
                <div className="whitespace-pre-wrap break-words">{oldText}</div>
            </div>
        );
    })();

    const rightCell = (() => {
        if (block.kind === 'removed') {
            return (
                <div className="min-h-[2.25rem] rounded-md border border-dashed border-[var(--border-subtle)] bg-[var(--bg-subtle)]/40 px-3 py-2" />
            );
        }
        if (block.kind === 'added') {
            return (
                <div className="rounded-md border border-emerald-500/35 bg-emerald-500/10 px-3 py-2 text-sm text-[var(--text-primary)]">
                    <div className="whitespace-pre-wrap break-words">{newText}</div>
                </div>
            );
        }
        if (block.kind === 'modified') {
            return (
                <div className="rounded-md border border-emerald-500/25 bg-emerald-500/5 px-3 py-2 text-sm text-[var(--text-primary)]">
                    <div className="whitespace-pre-wrap break-words">
                        {segments.length > 0 ? renderSegments(segments, 'new') : newText}
                    </div>
                </div>
            );
        }
        return (
            <div className="rounded-md border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-3 py-2 text-sm text-[var(--text-secondary)]">
                <div className="whitespace-pre-wrap break-words">{newText}</div>
            </div>
        );
    })();

    return (
        <div className="grid grid-cols-1 gap-2 md:grid-cols-2">
            {leftCell}
            {rightCell}
        </div>
    );
}

export function VersionHistoryTab({
    pageId,
    versions,
    canEdit,
    onVersionsChange,
    onRestored,
}: {
    pageId: number;
    versions: PageVersionSummary[];
    canEdit: boolean;
    onVersionsChange: (versions: PageVersionSummary[]) => void;
    onRestored: (restored: RestoredVersion) => void;
}) {
    const { t, locale } = useTranslation();
    const [saving, setSaving] = useState(false);
    const [namedOpen, setNamedOpen] = useState(false);
    const [versionName, setVersionName] = useState('');
    const [versionNote, setVersionNote] = useState('');

    const [preview, setPreview] = useState<PageVersionDetail | null>(null);
    const [loadingId, setLoadingId] = useState<number | null>(null);
    const [editingDetails, setEditingDetails] = useState(false);
    const [editName, setEditName] = useState('');
    const [editNote, setEditNote] = useState('');
    const [savingDetails, setSavingDetails] = useState(false);

    const [confirmRestore, setConfirmRestore] = useState(false);
    const [restoring, setRestoring] = useState(false);

    const sortedVersions = useMemo(() => [...versions].sort((a, b) => b.version_number - a.version_number), [versions]);

    const [fromId, setFromId] = useState<string>('');
    const [toId, setToId] = useState<string>('');
    const [diffOpen, setDiffOpen] = useState(false);
    const [diffMode, setDiffMode] = useState<'side-by-side' | 'inline'>('side-by-side');
    const [diffLoading, setDiffLoading] = useState(false);
    const [diffResult, setDiffResult] = useState<VersionDiffResponse | null>(null);

    const loc = locale === 'vi' ? 'vi-VN' : 'en-US';

    useEffect(() => {
        if (sortedVersions.length >= 2) {
            const latest = String(sortedVersions[0].id);
            const prev = String(sortedVersions[1].id);
            setToId((cur) => (cur && sortedVersions.some((v) => String(v.id) === cur) ? cur : latest));
            setFromId((cur) => (cur && sortedVersions.some((v) => String(v.id) === cur) ? cur : prev));
        } else if (sortedVersions.length === 1) {
            const only = String(sortedVersions[0].id);
            setToId(only);
            setFromId(only);
        }
    }, [sortedVersions]);

    const reasonLabel = (reason: SnapshotReason) => t(`docs.versions.reason.${reason}`);

    const dayLabel = (iso: string) => {
        const today = new Date();
        const yesterday = new Date();
        yesterday.setDate(today.getDate() - 1);
        if (dayKey(iso) === dayKey(today.toISOString())) return t('docs.versions.today');
        if (dayKey(iso) === dayKey(yesterday.toISOString())) return t('docs.versions.yesterday');
        return new Date(iso).toLocaleDateString(loc, { dateStyle: 'long' });
    };

    const groups: { label: string; items: PageVersionSummary[] }[] = [];
    for (const v of sortedVersions) {
        const label = dayLabel(v.created_at);
        const last = groups[groups.length - 1];
        if (last && last.label === label) last.items.push(v);
        else groups.push({ label, items: [v] });
    }

    const saveSnapshot = async (namedPayload?: { version_name?: string; version_note?: string }) => {
        setSaving(true);
        const res = await docsRequest<{ version: PageVersionSummary }>(
            'POST',
            `/docs/${pageId}/versions`,
            namedPayload ?? {},
        );
        setSaving(false);
        if (res.ok && res.data) {
            onVersionsChange([res.data.version, ...versions]);
            if (namedPayload) {
                setVersionName('');
                setVersionNote('');
                setNamedOpen(false);
            }
            toast.success(t('docs.versions.snapshotSaved'));
        } else {
            toast.error(res.message ?? t('docs.errors.generic'));
        }
    };

    const submitNamedVersion = (e: React.FormEvent) => {
        e.preventDefault();
        void saveSnapshot({
            version_name: versionName.trim() || undefined,
            version_note: versionNote.trim() || undefined,
        });
    };

    const openPreview = async (version: PageVersionSummary) => {
        setLoadingId(version.id);
        const res = await docsRequest<PageVersionDetail>('GET', `/docs/${pageId}/versions/${version.id}`);
        setLoadingId(null);
        if (res.ok && res.data) {
            setPreview(res.data);
            setEditingDetails(false);
            setEditName(res.data.version_name ?? '');
            setEditNote(res.data.version_note ?? '');
        } else {
            toast.error(res.message ?? t('docs.errors.generic'));
        }
    };

    const saveVersionDetails = async (e: React.FormEvent) => {
        e.preventDefault();
        if (!preview) return;
        setSavingDetails(true);
        const res = await docsRequest<{ version: PageVersionSummary }>(
            'PATCH',
            `/docs/${pageId}/versions/${preview.id}`,
            {
                version_name: editName.trim() || null,
                version_note: editNote.trim() || null,
            },
        );
        setSavingDetails(false);
        if (res.ok && res.data) {
            const updated = res.data.version;
            onVersionsChange(versions.map((v) => (v.id === updated.id ? { ...v, ...updated } : v)));
            setPreview((prev) =>
                prev
                    ? {
                          ...prev,
                          version_name: updated.version_name ?? null,
                          version_note: updated.version_note ?? null,
                      }
                    : null,
            );
            setEditingDetails(false);
            toast.success(t('docs.versions.detailsSaved'));
        } else {
            toast.error(res.message ?? t('docs.errors.generic'));
        }
    };

    const fetchDiff = useCallback(
        async (from: string, to: string) => {
            if (!from || !to) return;
            setDiffLoading(true);
            const res = await docsRequest<VersionDiffResponse>(
                'GET',
                `/docs/${pageId}/versions/diff?from=${encodeURIComponent(from)}&to=${encodeURIComponent(to)}`,
            );
            setDiffLoading(false);
            if (res.ok && res.data) {
                setDiffResult(res.data);
            } else {
                toast.error(res.message ?? t('docs.errors.generic'));
            }
        },
        [pageId, t],
    );

    const openCompare = (from?: string, to?: string) => {
        const nextFrom = from ?? fromId;
        const nextTo = to ?? toId;
        if (!nextFrom || !nextTo) return;
        setDiffOpen(true);
        void fetchDiff(nextFrom, nextTo);
    };

    const restore = async () => {
        if (!preview) return;
        setRestoring(true);
        const res = await docsRequest<RestoredVersion>('POST', `/docs/${pageId}/versions/${preview.id}/restore`, {});
        setRestoring(false);
        setConfirmRestore(false);
        if (res.ok && res.data) {
            onRestored(res.data);
            setPreview(null);
            toast.success(t('docs.versions.restored', { number: preview.version_number }));
            const list = await docsRequest<{ versions: PageVersionSummary[] }>('GET', `/docs/${pageId}/versions`);
            if (list.ok && list.data) onVersionsChange(list.data.versions);
        } else {
            toast.error(res.message ?? t('docs.errors.generic'));
        }
    };

    const diffCounts = useMemo(() => {
        if (!diffResult) return { added: 0, removed: 0, modified: 0, unchanged: 0 };
        if (
            diffResult.added_count !== undefined &&
            diffResult.removed_count !== undefined &&
            diffResult.modified_count !== undefined
        ) {
            return {
                added: diffResult.added_count,
                removed: diffResult.removed_count,
                modified: diffResult.modified_count,
                unchanged: diffResult.unchanged_count ?? 0,
            };
        }
        return diffResult.blocks.reduce(
            (acc, b) => {
                if (b.kind === 'added') acc.added += 1;
                else if (b.kind === 'removed') acc.removed += 1;
                else if (b.kind === 'modified') acc.modified += 1;
                else acc.unchanged += 1;
                return acc;
            },
            { added: 0, removed: 0, modified: 0, unchanged: 0 },
        );
    }, [diffResult]);

    const hasDiffChanges = Boolean(
        diffResult && (diffResult.title_changed || diffResult.blocks.some((block) => block.kind !== 'unchanged')),
    );

    return (
        <div className="space-y-4" data-testid="doc-versions-tab">
            {canEdit && (
                <div className="space-y-2">
                    <div className="flex gap-1.5">
                        <Button
                            type="button"
                            size="sm"
                            variant="outline"
                            className="flex-1"
                            disabled={saving}
                            onClick={() => void saveSnapshot()}
                            data-testid="doc-save-snapshot"
                        >
                            <Save className="h-3.5 w-3.5" />
                            {t('docs.versions.saveSnapshot')}
                        </Button>
                        <Button
                            type="button"
                            size="sm"
                            variant={namedOpen ? 'secondary' : 'outline'}
                            onClick={() => setNamedOpen((v) => !v)}
                            title={t('docs.versions.saveNamed')}
                            aria-expanded={namedOpen}
                            data-testid="doc-save-named-toggle"
                        >
                            <Tag className="h-3.5 w-3.5" />
                        </Button>
                    </div>

                    {namedOpen && (
                        <form
                            onSubmit={submitNamedVersion}
                            className="space-y-2.5 rounded-lg border border-[var(--border-default)] bg-[var(--bg-subtle)]/50 p-3"
                            data-testid="doc-named-version-form"
                        >
                            <div className="space-y-1">
                                <Label htmlFor="doc-version-name" className="text-xs font-medium">
                                    {t('docs.versions.versionName')}
                                </Label>
                                <Input
                                    id="doc-version-name"
                                    value={versionName}
                                    onChange={(e) => setVersionName(e.target.value)}
                                    placeholder={t('docs.versions.versionNamePlaceholder')}
                                    maxLength={160}
                                    className="h-8 text-xs"
                                    data-testid="doc-version-name-input"
                                />
                            </div>
                            <div className="space-y-1">
                                <Label htmlFor="doc-version-note" className="text-xs font-medium">
                                    {t('docs.versions.versionNote')}
                                </Label>
                                <Textarea
                                    id="doc-version-note"
                                    value={versionNote}
                                    onChange={(e) => setVersionNote(e.target.value)}
                                    placeholder={t('docs.versions.versionNotePlaceholder')}
                                    maxLength={2000}
                                    rows={2}
                                    className="min-h-[60px] text-xs"
                                    data-testid="doc-version-note-input"
                                />
                            </div>
                            <div className="flex justify-end gap-1.5">
                                <Button
                                    type="button"
                                    size="sm"
                                    variant="ghost"
                                    className="h-7 text-xs"
                                    onClick={() => setNamedOpen(false)}
                                >
                                    {t('common.cancel')}
                                </Button>
                                <Button
                                    type="submit"
                                    size="sm"
                                    className="h-7 text-xs"
                                    disabled={saving}
                                    data-testid="doc-save-named-submit"
                                >
                                    <Plus className="h-3 w-3" />
                                    {t('docs.versions.saveNamed')}
                                </Button>
                            </div>
                        </form>
                    )}
                </div>
            )}

            {sortedVersions.length >= 2 && (
                <div
                    className="space-y-2 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-2.5"
                    data-testid="doc-versions-compare-box"
                >
                    <div className="flex items-center gap-1.5 text-[11px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                        <FileDiff className="h-3.5 w-3.5" />
                        <span>{t('docs.versions.compareVersions')}</span>
                    </div>
                    <div className="grid grid-cols-1 gap-2">
                        <div className="space-y-1">
                            <span className="text-[11px] text-[var(--text-secondary)]">
                                {t('docs.versions.fromVersion')}
                            </span>
                            <Select value={fromId} onValueChange={setFromId}>
                                <SelectTrigger className="h-8 text-xs" data-testid="doc-diff-from-select">
                                    <SelectValue placeholder={t('docs.versions.fromVersion')} />
                                </SelectTrigger>
                                <SelectContent>
                                    {sortedVersions.map((v) => (
                                        <SelectItem key={v.id} value={String(v.id)}>
                                            {versionLabel(v)}
                                        </SelectItem>
                                    ))}
                                </SelectContent>
                            </Select>
                        </div>
                        <div className="space-y-1">
                            <span className="text-[11px] text-[var(--text-secondary)]">
                                {t('docs.versions.toVersion')}
                            </span>
                            <Select value={toId} onValueChange={setToId}>
                                <SelectTrigger className="h-8 text-xs" data-testid="doc-diff-to-select">
                                    <SelectValue placeholder={t('docs.versions.toVersion')} />
                                </SelectTrigger>
                                <SelectContent>
                                    {sortedVersions.map((v) => (
                                        <SelectItem key={v.id} value={String(v.id)}>
                                            {versionLabel(v)}
                                        </SelectItem>
                                    ))}
                                </SelectContent>
                            </Select>
                        </div>
                    </div>
                    <Button
                        type="button"
                        size="sm"
                        variant="secondary"
                        className="h-8 w-full text-xs"
                        disabled={!fromId || !toId}
                        onClick={() => openCompare()}
                        data-testid="doc-versions-compare-btn"
                    >
                        <ArrowLeftRight className="h-3.5 w-3.5" />
                        {t('docs.versions.compareVersions')}
                    </Button>
                </div>
            )}

            {groups.length === 0 ? (
                <p className="py-6 text-center text-xs text-[var(--text-muted)]">{t('docs.versions.empty')}</p>
            ) : (
                groups.map((group) => (
                    <section key={group.label} className="space-y-1">
                        <h3 className="text-[11px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                            {group.label}
                        </h3>
                        <ul className="space-y-1">
                            {group.items.map((v) => (
                                <li key={v.id}>
                                    <button
                                        type="button"
                                        onClick={() => void openPreview(v)}
                                        disabled={loadingId === v.id}
                                        data-testid={`doc-version-${v.id}`}
                                        className="flex w-full cursor-pointer items-start gap-2 rounded-md px-2 py-1.5 text-left hover:bg-[var(--bg-hover)] disabled:opacity-60"
                                    >
                                        <History className="mt-0.5 h-3.5 w-3.5 shrink-0 text-[var(--text-muted)]" />
                                        <div className="min-w-0 flex-1">
                                            <div className="flex items-center gap-1.5">
                                                <span className="text-[13px] font-medium text-[var(--text-primary)]">
                                                    v{v.version_number}
                                                </span>
                                                <span className="text-[11px] text-[var(--text-muted)]">
                                                    {new Date(v.created_at).toLocaleTimeString(loc, {
                                                        hour: '2-digit',
                                                        minute: '2-digit',
                                                    })}
                                                </span>
                                                <Badge
                                                    variant={REASON_VARIANT[v.snapshot_reason] ?? 'default'}
                                                    className="ml-auto text-[9px]"
                                                >
                                                    {reasonLabel(v.snapshot_reason)}
                                                </Badge>
                                            </div>
                                            {v.version_name && (
                                                <div className="mt-0.5 flex items-center gap-1 text-[11px] font-medium text-[var(--accent-fg)]">
                                                    <Tag className="h-3 w-3 shrink-0" />
                                                    <span className="truncate">{v.version_name}</span>
                                                </div>
                                            )}
                                            {v.version_note && (
                                                <p className="mt-0.5 line-clamp-2 text-[11px] text-[var(--text-secondary)]">
                                                    {v.version_note}
                                                </p>
                                            )}
                                            <p className="truncate text-[11px] text-[var(--text-secondary)]">
                                                {v.author?.name ?? '—'}
                                            </p>
                                        </div>
                                    </button>
                                </li>
                            ))}
                        </ul>
                    </section>
                ))
            )}

            <Dialog open={preview !== null} onOpenChange={(o) => !o && setPreview(null)}>
                <DialogContent
                    className="max-h-[88dvh] max-w-3xl"
                    data-testid="doc-version-preview"
                    header={
                        <DialogHeader>
                            <div className="flex flex-wrap items-center gap-2">
                                <DialogTitle>
                                    {t('docs.versions.previewTitle', { number: preview?.version_number ?? 0 })}
                                </DialogTitle>
                                {preview?.version_name && (
                                    <Badge variant="primary" className="text-xs">
                                        {preview.version_name}
                                    </Badge>
                                )}
                            </div>
                            <DialogDescription>
                                {preview
                                    ? `${preview.author?.name ?? '—'} · ${new Date(preview.created_at).toLocaleString(loc)} · ${reasonLabel(preview.snapshot_reason)}`
                                    : ''}
                            </DialogDescription>
                        </DialogHeader>
                    }
                >
                    {preview ? (
                        <div className="space-y-4">
                            {(preview.version_note || editingDetails) && !editingDetails && (
                                <div className="rounded-md border border-[var(--border-subtle)] bg-[var(--bg-subtle)]/50 px-3 py-2 text-xs text-[var(--text-secondary)]">
                                    {preview.version_note}
                                </div>
                            )}

                            {editingDetails && (
                                <form
                                    onSubmit={saveVersionDetails}
                                    className="space-y-3 rounded-lg border border-[var(--border-default)] bg-[var(--bg-subtle)]/50 p-3"
                                    data-testid="doc-version-edit-form"
                                >
                                    <div className="space-y-1">
                                        <Label htmlFor="edit-version-name" className="text-xs font-medium">
                                            {t('docs.versions.versionName')}
                                        </Label>
                                        <Input
                                            id="edit-version-name"
                                            value={editName}
                                            onChange={(e) => setEditName(e.target.value)}
                                            placeholder={t('docs.versions.versionNamePlaceholder')}
                                            maxLength={160}
                                            className="h-8 text-xs"
                                            data-testid="doc-version-edit-name"
                                        />
                                    </div>
                                    <div className="space-y-1">
                                        <Label htmlFor="edit-version-note" className="text-xs font-medium">
                                            {t('docs.versions.versionNote')}
                                        </Label>
                                        <Textarea
                                            id="edit-version-note"
                                            value={editNote}
                                            onChange={(e) => setEditNote(e.target.value)}
                                            placeholder={t('docs.versions.versionNotePlaceholder')}
                                            maxLength={2000}
                                            rows={2}
                                            className="min-h-[60px] text-xs"
                                            data-testid="doc-version-edit-note"
                                        />
                                    </div>
                                    <div className="flex justify-end gap-2">
                                        <Button
                                            type="button"
                                            size="sm"
                                            variant="ghost"
                                            onClick={() => setEditingDetails(false)}
                                        >
                                            {t('common.cancel')}
                                        </Button>
                                        <Button
                                            type="submit"
                                            size="sm"
                                            disabled={savingDetails}
                                            data-testid="doc-version-edit-submit"
                                        >
                                            {t('common.save')}
                                        </Button>
                                    </div>
                                </form>
                            )}

                            <div className="rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-canvas)] p-5">
                                <h1 className="mb-3 text-2xl font-bold text-[var(--text-primary)]">
                                    {isUntitled(preview.title) ? t('docs.untitled') : preview.title}
                                </h1>
                                <div className="doc-prose">
                                    <TipTapRenderer doc={preview.content_json} />
                                </div>
                            </div>
                        </div>
                    ) : (
                        <Skeleton className="h-40 w-full" />
                    )}
                    <div className="flex flex-wrap items-center justify-between gap-2">
                        <div className="flex items-center gap-2">
                            {canEdit && preview && (
                                <Button
                                    type="button"
                                    variant="outline"
                                    size="sm"
                                    onClick={() => setEditingDetails((v) => !v)}
                                    data-testid="doc-version-edit-toggle"
                                >
                                    <Pencil className="h-3.5 w-3.5" />
                                    {t('docs.versions.editDetails')}
                                </Button>
                            )}
                            {sortedVersions.length >= 2 && preview && (
                                <Button
                                    type="button"
                                    variant="outline"
                                    size="sm"
                                    onClick={() => {
                                        const latestId = String(sortedVersions[0].id);
                                        const selectedId = String(preview.id);
                                        const targetTo =
                                            selectedId === latestId && sortedVersions[1] ? latestId : latestId;
                                        const targetFrom =
                                            selectedId === latestId && sortedVersions[1]
                                                ? String(sortedVersions[1].id)
                                                : selectedId;
                                        setFromId(targetFrom);
                                        setToId(targetTo);
                                        setPreview(null);
                                        openCompare(targetFrom, targetTo);
                                    }}
                                >
                                    <FileDiff className="h-3.5 w-3.5" />
                                    {t('docs.versions.compareVersions')}
                                </Button>
                            )}
                        </div>
                        <div className="flex justify-end gap-2">
                            <Button type="button" variant="ghost" onClick={() => setPreview(null)}>
                                {t('common.close')}
                            </Button>
                            {canEdit && (
                                <Button
                                    type="button"
                                    onClick={() => setConfirmRestore(true)}
                                    data-testid="doc-version-restore"
                                >
                                    <RotateCcw className="h-4 w-4" />
                                    {t('docs.versions.restore')}
                                </Button>
                            )}
                        </div>
                    </div>
                </DialogContent>
            </Dialog>

            <Dialog open={diffOpen} onOpenChange={setDiffOpen}>
                <DialogContent
                    className="max-h-[90dvh] max-w-5xl"
                    data-testid="doc-version-diff-dialog"
                    header={
                        <DialogHeader>
                            <DialogTitle className="flex items-center gap-2">
                                <FileDiff className="h-4 w-4 text-[var(--accent-fg)]" />
                                <span>{t('docs.versions.compareVersions')}</span>
                            </DialogTitle>
                            <DialogDescription>
                                {diffResult
                                    ? `${versionLabel(diffResult.from_version)} → ${versionLabel(diffResult.to_version)}`
                                    : t('docs.versions.compareVersions')}
                            </DialogDescription>
                        </DialogHeader>
                    }
                >
                    <div className="space-y-4">
                        <div className="flex flex-wrap items-end justify-between gap-3 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-3">
                            <div className="flex flex-wrap items-end gap-3">
                                <div className="w-48 space-y-1">
                                    <span className="text-[11px] font-medium text-[var(--text-muted)]">
                                        {t('docs.versions.fromVersion')}
                                    </span>
                                    <Select
                                        value={fromId}
                                        onValueChange={(val) => {
                                            setFromId(val);
                                            void fetchDiff(val, toId);
                                        }}
                                    >
                                        <SelectTrigger className="h-8 text-xs">
                                            <SelectValue />
                                        </SelectTrigger>
                                        <SelectContent>
                                            {sortedVersions.map((v) => (
                                                <SelectItem key={v.id} value={String(v.id)}>
                                                    {versionLabel(v)}
                                                </SelectItem>
                                            ))}
                                        </SelectContent>
                                    </Select>
                                </div>
                                <div className="w-48 space-y-1">
                                    <span className="text-[11px] font-medium text-[var(--text-muted)]">
                                        {t('docs.versions.toVersion')}
                                    </span>
                                    <Select
                                        value={toId}
                                        onValueChange={(val) => {
                                            setToId(val);
                                            void fetchDiff(fromId, val);
                                        }}
                                    >
                                        <SelectTrigger className="h-8 text-xs">
                                            <SelectValue />
                                        </SelectTrigger>
                                        <SelectContent>
                                            {sortedVersions.map((v) => (
                                                <SelectItem key={v.id} value={String(v.id)}>
                                                    {versionLabel(v)}
                                                </SelectItem>
                                            ))}
                                        </SelectContent>
                                    </Select>
                                </div>
                            </div>

                            <div className="inline-flex items-center rounded-md border border-[var(--border-default)] bg-[var(--bg-canvas)] p-0.5">
                                <button
                                    type="button"
                                    onClick={() => setDiffMode('side-by-side')}
                                    data-testid="doc-diff-mode-side-by-side"
                                    className={`inline-flex cursor-pointer items-center gap-1.5 rounded px-2.5 py-1 text-xs font-medium transition-colors ${
                                        diffMode === 'side-by-side'
                                            ? 'bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                            : 'text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]'
                                    }`}
                                >
                                    <Columns2 className="h-3.5 w-3.5" />
                                    <span>{t('docs.versions.sideBySide')}</span>
                                </button>
                                <button
                                    type="button"
                                    onClick={() => setDiffMode('inline')}
                                    data-testid="doc-diff-mode-inline"
                                    className={`inline-flex cursor-pointer items-center gap-1.5 rounded px-2.5 py-1 text-xs font-medium transition-colors ${
                                        diffMode === 'inline'
                                            ? 'bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                            : 'text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]'
                                    }`}
                                >
                                    <FileDiff className="h-3.5 w-3.5" />
                                    <span>{t('docs.versions.inlineDiff')}</span>
                                </button>
                            </div>
                        </div>

                        {diffLoading ? (
                            <div className="space-y-2">
                                <Skeleton className="h-12 w-full" />
                                <Skeleton className="h-24 w-full" />
                                <Skeleton className="h-24 w-full" />
                            </div>
                        ) : diffResult ? (
                            <div className="space-y-3">
                                <div className="flex flex-wrap items-center gap-2 text-xs">
                                    <Badge variant="success" className="font-mono text-[11px]">
                                        +{diffCounts.added + diffCounts.modified} {t('docs.versions.addedLines')}
                                    </Badge>
                                    <Badge variant="danger" className="font-mono text-[11px]">
                                        -{diffCounts.removed + diffCounts.modified} {t('docs.versions.removedLines')}
                                    </Badge>
                                    <Badge variant="outline" className="font-mono text-[11px]">
                                        {diffCounts.unchanged} {t('docs.versions.unchanged')}
                                    </Badge>
                                </div>

                                {diffResult.title_changed && (
                                    <div className="rounded-lg border border-[var(--border-default)] bg-[var(--bg-surface)] p-3">
                                        <p className="mb-1 text-[11px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                                            {t('docs.versions.titleChanged')}
                                        </p>
                                        <div className="flex flex-wrap items-center gap-2 text-base font-semibold">
                                            <span className="rounded bg-rose-500/15 px-1.5 py-0.5 text-rose-700 line-through dark:text-rose-300">
                                                {diffResult.old_title || t('docs.untitled')}
                                            </span>
                                            <span className="text-[var(--text-muted)]">→</span>
                                            <span className="rounded bg-emerald-500/15 px-1.5 py-0.5 text-emerald-700 dark:text-emerald-300">
                                                {diffResult.new_title || t('docs.untitled')}
                                            </span>
                                        </div>
                                    </div>
                                )}

                                {!hasDiffChanges ? (
                                    <div className="rounded-lg border border-dashed border-[var(--border-default)] px-6 py-10 text-center text-sm text-[var(--text-muted)]">
                                        {t('docs.versions.noChanges')}
                                    </div>
                                ) : diffMode === 'side-by-side' ? (
                                    <div className="space-y-2">
                                        <div className="hidden grid-cols-2 gap-2 px-1 text-xs font-semibold text-[var(--text-muted)] md:grid">
                                            <div>{versionLabel(diffResult.from_version)}</div>
                                            <div>{versionLabel(diffResult.to_version)}</div>
                                        </div>
                                        {diffResult.blocks.map((block, idx) => (
                                            <DiffBlockSideBySide key={idx} block={block} />
                                        ))}
                                    </div>
                                ) : (
                                    <div className="space-y-2">
                                        {diffResult.blocks.map((block, idx) => (
                                            <DiffBlockInline key={idx} block={block} />
                                        ))}
                                    </div>
                                )}
                            </div>
                        ) : null}
                    </div>
                    <div className="flex justify-end">
                        <Button type="button" variant="ghost" onClick={() => setDiffOpen(false)}>
                            {t('common.close')}
                        </Button>
                    </div>
                </DialogContent>
            </Dialog>

            <AlertDialog open={confirmRestore} onOpenChange={setConfirmRestore}>
                <AlertDialogContent>
                    <AlertDialogHeader>
                        <AlertDialogTitle>{t('docs.versions.restoreConfirmTitle')}</AlertDialogTitle>
                        <AlertDialogDescription>{t('docs.versions.restoreConfirmDesc')}</AlertDialogDescription>
                    </AlertDialogHeader>
                    <AlertDialogFooter>
                        <AlertDialogCancel>{t('common.cancel')}</AlertDialogCancel>
                        <AlertDialogAction
                            disabled={restoring}
                            onClick={() => void restore()}
                            data-testid="doc-version-restore-confirm"
                        >
                            {t('docs.versions.restore')}
                        </AlertDialogAction>
                    </AlertDialogFooter>
                </AlertDialogContent>
            </AlertDialog>
        </div>
    );
}
