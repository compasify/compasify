import { History, RotateCcw, Save } from 'lucide-react';
import { useState } from 'react';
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
import { Skeleton } from '@/components/ui/skeleton';
import { useTranslation } from '@/i18n';
import { docsRequest } from '@/lib/docsApi';
import type { PageVersionDetail, PageVersionSummary, SnapshotReason, TipTapDoc } from '@/types/docs';

export type RestoredVersion = {
    id: number;
    title: string;
    content_version: number;
    content_json: TipTapDoc;
    updated_at: string;
    restored_from: number;
};

const REASON_VARIANT: Record<SnapshotReason, 'default' | 'primary' | 'warning' | 'success'> = {
    auto: 'default',
    manual: 'primary',
    pre_restore: 'warning',
    pre_major_edit: 'success',
};

function dayKey(iso: string): string {
    const d = new Date(iso);
    return `${d.getFullYear()}-${d.getMonth()}-${d.getDate()}`;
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
    const [preview, setPreview] = useState<PageVersionDetail | null>(null);
    const [loadingId, setLoadingId] = useState<number | null>(null);
    const [confirmRestore, setConfirmRestore] = useState(false);
    const [restoring, setRestoring] = useState(false);
    const loc = locale === 'vi' ? 'vi-VN' : 'en-US';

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
    for (const v of [...versions].sort((a, b) => b.version_number - a.version_number)) {
        const label = dayLabel(v.created_at);
        const last = groups[groups.length - 1];
        if (last && last.label === label) last.items.push(v);
        else groups.push({ label, items: [v] });
    }

    const saveSnapshot = async () => {
        setSaving(true);
        const res = await docsRequest<{ version: PageVersionSummary }>('POST', `/docs/${pageId}/versions`, {});
        setSaving(false);
        if (res.ok && res.data) {
            onVersionsChange([res.data.version, ...versions]);
            toast.success(t('docs.versions.snapshotSaved'));
        } else {
            toast.error(res.message ?? t('docs.errors.generic'));
        }
    };

    const openPreview = async (version: PageVersionSummary) => {
        setLoadingId(version.id);
        const res = await docsRequest<PageVersionDetail>('GET', `/docs/${pageId}/versions/${version.id}`);
        setLoadingId(null);
        if (res.ok && res.data) setPreview(res.data);
        else toast.error(res.message ?? t('docs.errors.generic'));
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

    return (
        <div className="space-y-4" data-testid="doc-versions-tab">
            {canEdit && (
                <Button
                    type="button"
                    size="sm"
                    variant="outline"
                    className="w-full"
                    disabled={saving}
                    onClick={() => void saveSnapshot()}
                    data-testid="doc-save-snapshot"
                >
                    <Save className="h-3.5 w-3.5" />
                    {t('docs.versions.saveSnapshot')}
                </Button>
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
                            <DialogTitle>
                                {t('docs.versions.previewTitle', { number: preview?.version_number ?? 0 })}
                            </DialogTitle>
                            <DialogDescription>
                                {preview
                                    ? `${preview.author?.name ?? '—'} · ${new Date(preview.created_at).toLocaleString(loc)} · ${reasonLabel(preview.snapshot_reason)}`
                                    : ''}
                            </DialogDescription>
                        </DialogHeader>
                    }
                >
                    {preview ? (
                        <div className="rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-canvas)] p-5">
                            <h1 className="mb-3 text-2xl font-bold text-[var(--text-primary)]">
                                {preview.title || t('docs.untitled')}
                            </h1>
                            <div className="doc-prose">
                                <TipTapRenderer doc={preview.content_json} />
                            </div>
                        </div>
                    ) : (
                        <Skeleton className="h-40 w-full" />
                    )}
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
