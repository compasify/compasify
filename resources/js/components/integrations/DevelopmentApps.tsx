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
import { developmentFor, developmentPreview, postDevelopment } from '@/lib/developmentApps';
import { local } from '@/lib/managedApps';
import type { AppCatalog, DevelopmentApp } from '@/types/integrations';
import { AlertTriangle, FlaskConical, ShieldAlert } from 'lucide-react';
import { SettingsCard, SettingsNote, SettingsRow, SettingsRows } from '@/components/settings/SettingsPrimitives';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';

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
            <SettingsNote role="alert" icon={ShieldAlert} tone="danger">
                {t('Preview unavailable. Reload and check access.', 'Không thể xem thử. Tải lại và kiểm tra quyền.')}
            </SettingsNote>
        );
    if (!result)
        return (
            <p role="status" className="text-xs text-[var(--text-muted)]">
                {t('Loading preview…', 'Đang tải bản xem thử…')}
            </p>
        );
    return (
        <div className="space-y-2 text-xs">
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
            <SettingsRow
                icon={FlaskConical}
                title={label}
                meta={
                    <>
                        <Badge variant="warning">DEV</Badge>
                        <span className="text-xs font-normal text-[var(--text-muted)]">
                            {row.installed
                                ? t('Installed for testing', 'Đã cài để thử')
                                : t('Not installed', 'Chưa cài')}
                        </span>
                    </>
                }
                description={<span className="font-mono text-[11px] break-all">SHA-256: {row.digest}</span>}
                actions={
                    <>
                        <Button
                            type="button"
                            size="sm"
                            className="max-sm:h-11"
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
                                variant="outline"
                                className="max-sm:h-11"
                                disabled={pending || !canPreview}
                                aria-expanded={preview && canPreview}
                                onClick={() => setPreview(!preview)}
                            >
                                {preview ? t('Close preview', 'Đóng bản xem thử') : t('Preview', 'Xem thử')}
                            </Button>
                        )}
                    </>
                }
            >
                <div className="mt-2 space-y-2 empty:hidden sm:pl-12">
                    {failed && (
                        <SettingsNote role="alert" icon={ShieldAlert} tone="danger">
                            {t(
                                'Change not confirmed. Reload to verify.',
                                'Chưa xác nhận thay đổi. Tải lại để kiểm tra.',
                            )}
                        </SettingsNote>
                    )}
                    {row.installed && !canPreview && (
                        <SettingsNote icon={AlertTriangle} tone="warning">
                            {t(
                                'Configure a separate HTTPS origin to preview this panel.',
                                'Cần cấu hình địa chỉ HTTPS tách biệt để xem thử bảng này.',
                            )}
                        </SettingsNote>
                    )}
                    {preview && row.installed && canPreview && (
                        <Preview key={[row.revision, row.digest, origin].join(':')} row={row} origin={origin} vi={vi} />
                    )}
                </div>
            </SettingsRow>

            <AlertDialog open={confirmOpen} onOpenChange={setConfirmOpen}>
                <AlertDialogContent>
                    <AlertDialogHeader>
                        <AlertDialogTitle>{action}?</AlertDialogTitle>
                        <AlertDialogDescription>{label}</AlertDialogDescription>
                    </AlertDialogHeader>
                    <code className="block font-mono break-all text-xs text-[var(--text-secondary)]">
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
        <SettingsCard
            title={t('Development builds', 'Bản phát triển')}
            count={rows.length}
            description={t(
                'Unsigned builds for this organization only. Previews refresh when a new build arrives. Sign and submit a separate package to release.',
                'Gói chưa ký chỉ dành cho tổ chức này. Bản xem thử tự cập nhật khi có bản mới. Muốn phát hành, hãy ký và gửi một gói riêng.',
            )}
        >
            <SettingsRows>
                {rows.map((row) => (
                    <DevelopmentCard
                        key={[org, row.app, row.installed, row.has_panel, data.developmentPanelOrigin].join(':')}
                        row={row}
                        origin={data.developmentPanelOrigin ?? null}
                        vi={vi}
                        reload={reload}
                    />
                ))}
            </SettingsRows>
        </SettingsCard>
    );
}
