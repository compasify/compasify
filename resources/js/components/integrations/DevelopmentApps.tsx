import { AlertTriangle, FlaskConical, ShieldAlert } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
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
import { developmentFor, developmentPreview, postDevelopment } from '@/lib/developmentApps';
import { local } from '@/lib/managedApps';
import type { AppCatalog, DevelopmentApp } from '@/types/integrations';

type Entry = { row: DevelopmentApp; origin: string | null; vi: boolean };

export function PreviewFrame({ panel, label }: { panel: string; label: string }) {
    return (
        <iframe
            src={panel}
            title={label}
            sandbox="allow-scripts"
            referrerPolicy="no-referrer"
            className="h-64 w-full rounded-md border border-[var(--border-default)] bg-[var(--bg-elevated)]"
        />
    );
}

function Preview({ row, origin, vi }: Entry) {
    const t = local(vi);
    // The caller remounts on any revision, digest or origin change. A poll for the
    // same upload must never re-run the sample command or reload a one-use frame.
    const [snapshot] = useState(row);
    const [result, setResult] = useState<ReturnType<typeof developmentPreview>>();
    const [failed, setFailed] = useState(false);
    useEffect(() => {
        const controller = new AbortController();
        postDevelopment(snapshot, 'preview', controller.signal)
            .then((data) => {
                const next = developmentPreview(data, snapshot.has_panel ? origin : null, window.location.origin);
                if (!controller.signal.aborted) setResult(next);
            })
            .catch(() => {
                if (!controller.signal.aborted) setFailed(true);
            });
        return () => controller.abort();
    }, [snapshot, origin]);
    if (failed)
        return (
            <p
                role="alert"
                className="flex items-center gap-2 rounded-md border border-[var(--danger-fg)]/30 bg-[var(--danger-bg)] px-3 py-2 text-xs text-[var(--danger-fg)]"
            >
                <ShieldAlert className="size-3.5 shrink-0" />
                <span>
                    {t(
                        'Preview unavailable. Reload and check access.',
                        'Không thể xem thử. Tải lại và kiểm tra quyền.',
                    )}
                </span>
            </p>
        );
    if (!result)
        return (
            <p role="status" className="text-xs text-[var(--text-muted)]">
                {t('Loading preview…', 'Đang tải bản xem thử…')}
            </p>
        );
    return (
        <div className="space-y-2 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-3 text-xs">
            <p role="status" className="break-words text-[var(--text-primary)]">
                {result.message}
            </p>
            {result.panel ? (
                <PreviewFrame panel={result.panel} label={t('DEV preview: ', 'Bản xem thử DEV: ') + row.app} />
            ) : row.has_panel ? (
                <p className="text-[var(--warning-fg)]">
                    {t('A separate HTTPS origin is required for this panel.', 'Bảng này cần địa chỉ HTTPS tách biệt.')}
                </p>
            ) : null}
        </div>
    );
}

function DevelopmentCard({ row, origin, vi, reload }: Entry & { reload: () => void }) {
    const t = local(vi);
    const [preview, setPreview] = useState(false);
    const canPreview = !row.has_panel || !!origin;
    const [pending, setPending] = useState(false);
    const [failed, setFailed] = useState(false);
    const [confirmOpen, setConfirmOpen] = useState(false);
    const inFlight = useRef<AbortController | null>(null);
    useEffect(() => () => inFlight.current?.abort(), []);
    const action = row.installed ? t('Remove test install', 'Gỡ bản thử') : t('Install for testing', 'Cài để thử');
    const label = row.app + ' · ' + row.version + ' · ' + t('Organization #', 'Tổ chức #') + row.organization_id;

    async function commitChange() {
        if (inFlight.current) return;
        const controller = new AbortController();
        inFlight.current = controller;
        setPending(true);
        setFailed(false);
        setPreview(false);
        try {
            const result = await postDevelopment(row, row.installed ? 'remove' : 'install', controller.signal);
            if (!result || typeof result !== 'object' || !('ok' in result) || result.ok !== true)
                throw new Error('development-unconfirmed');
            if (!controller.signal.aborted) reload();
        } catch {
            if (!controller.signal.aborted) setFailed(true);
        } finally {
            if (!controller.signal.aborted) {
                inFlight.current = null;
                setPending(false);
            }
        }
    }

    return (
        <>
            <article className="space-y-2.5 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-elevated)] p-3.5 text-sm">
                <div className="flex flex-wrap items-center justify-between gap-2">
                    <div className="flex flex-wrap items-center gap-2">
                        <Badge variant="warning">DEV</Badge>
                        <h4 className="break-all font-semibold text-[var(--text-primary)]">{label}</h4>
                        <Badge variant={row.installed ? 'success' : 'default'}>
                            {row.installed
                                ? t('Installed for testing', 'Đã cài để thử')
                                : t('Not installed', 'Chưa cài')}
                        </Badge>
                    </div>
                    <div className="flex flex-wrap gap-2">
                        <Button
                            type="button"
                            size="sm"
                            disabled={pending}
                            variant="outline"
                            onClick={() => setConfirmOpen(true)}
                        >
                            {action}
                        </Button>
                        {row.installed && (
                            <Button
                                type="button"
                                size="sm"
                                disabled={pending || !canPreview}
                                aria-expanded={preview && canPreview}
                                onClick={() => setPreview(!preview)}
                            >
                                {preview ? t('Close preview', 'Đóng bản xem thử') : t('Preview', 'Xem thử')}
                            </Button>
                        )}
                    </div>
                </div>
                <code className="block break-all rounded bg-[var(--bg-subtle)] px-2 py-1 font-mono text-[11px] text-[var(--text-muted)]">
                    SHA-256: {row.digest}
                </code>
                {failed && (
                    <p
                        role="alert"
                        className="flex items-center gap-2 rounded-md border border-[var(--danger-fg)]/30 bg-[var(--danger-bg)] px-3 py-2 text-xs text-[var(--danger-fg)]"
                    >
                        <ShieldAlert className="size-3.5 shrink-0" />
                        <span>
                            {t(
                                'Change not confirmed. Reload to verify.',
                                'Chưa xác nhận thay đổi. Tải lại để kiểm tra.',
                            )}
                        </span>
                    </p>
                )}
                {row.installed && !canPreview && (
                    <p className="flex items-center gap-2 rounded-md border border-[var(--warning-fg)]/25 bg-[var(--warning-bg)] px-3 py-2 text-xs text-[var(--warning-fg)]">
                        <AlertTriangle className="size-3.5 shrink-0" />
                        <span>
                            {t(
                                'Configure a separate HTTPS origin to preview this panel.',
                                'Cần cấu hình địa chỉ HTTPS tách biệt để xem thử bảng này.',
                            )}
                        </span>
                    </p>
                )}
                {preview && row.installed && canPreview && (
                    <Preview key={[row.revision, row.digest, origin].join(':')} row={row} origin={origin} vi={vi} />
                )}
            </article>

            <AlertDialog open={confirmOpen} onOpenChange={setConfirmOpen}>
                <AlertDialogContent>
                    <AlertDialogHeader>
                        <AlertDialogTitle>{action}?</AlertDialogTitle>
                        <AlertDialogDescription>{label}</AlertDialogDescription>
                    </AlertDialogHeader>
                    <code className="block break-all rounded-md border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-2.5 font-mono text-xs text-[var(--text-secondary)]">
                        SHA-256: {row.digest}
                    </code>
                    <AlertDialogFooter>
                        <AlertDialogCancel>{t('Cancel', 'Hủy')}</AlertDialogCancel>
                        <AlertDialogAction
                            onClick={() => {
                                setConfirmOpen(false);
                                void commitChange();
                            }}
                        >
                            {action}
                        </AlertDialogAction>
                    </AlertDialogFooter>
                </AlertDialogContent>
            </AlertDialog>
        </>
    );
}

export function DevelopmentApps({
    data,
    org,
    project,
    sync,
    vi,
    reload,
}: {
    data: AppCatalog;
    org: number;
    project: number | null;
    sync: boolean;
    vi: boolean;
    reload: () => void;
}) {
    const rows = developmentFor(data, org, project, sync);
    if (!rows.length) return null;
    const t = local(vi);
    return (
        <section className="space-y-3 rounded-lg border border-[var(--warning-fg)]/25 bg-[var(--warning-bg)]/35 p-4">
            <div className="space-y-1">
                <h3 className="flex items-center gap-2 text-sm font-semibold text-[var(--text-primary)]">
                    <FlaskConical className="size-4 text-[var(--warning-fg)]" />
                    <span>{t('Development builds', 'Bản phát triển')}</span>
                </h3>
                <p className="text-xs text-[var(--text-muted)]">
                    {t(
                        'Unsigned builds for this organization only. Previews refresh when a new build arrives. Sign and submit a separate package to release.',
                        'Gói chưa ký chỉ dành cho tổ chức này. Bản xem thử tự cập nhật khi có bản mới. Muốn phát hành, hãy ký và gửi một gói riêng.',
                    )}
                </p>
            </div>
            <div className="space-y-2.5">
                {rows.map((row) => (
                    <DevelopmentCard
                        key={[org, row.app, row.installed, row.has_panel, data.developmentPanelOrigin].join(':')}
                        row={row}
                        origin={data.developmentPanelOrigin ?? null}
                        vi={vi}
                        reload={reload}
                    />
                ))}
            </div>
        </section>
    );
}
