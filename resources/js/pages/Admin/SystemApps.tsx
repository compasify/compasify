import { Head, router, usePage } from '@inertiajs/react';
import {
    AlertTriangle,
    Box,
    ChevronDown,
    Cpu,
    Database,
    KeyRound,
    Layers,
    PackageCheck,
    RefreshCw,
    Server,
    Shield,
    ShieldAlert,
    Trash2,
} from 'lucide-react';
import { useState } from 'react';
import { OutboundAccess } from '@/components/integrations/OutboundAccess';
import { SystemPackages } from '@/components/integrations/SystemPackages';
import { TestCasesRetention } from '@/components/integrations/TestCasesRetention';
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
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { useTranslation } from '@/i18n';
import { SystemSettingsLayout } from '@/layouts/SystemSettingsLayout';
import { httpAvailable, requestsHttp } from '@/lib/appHttp';
import { local, releaseState, sendAppCommand } from '@/lib/managedApps';
import type { PackageIndex } from '@/lib/systemPackages';
import type { SharedPageProps } from '@/types/auth';
import type { HttpDestination } from '@/types/integrations';

type NativeBuild = {
    digest: string;
    version: string;
    capabilities: string[];
    supported: boolean;
    origin: 'self_build';
    verified: false;
};
type Release = {
    in_binary?: boolean;
    id: number;
    digest: string;
    runtime: string;
    state: string;
    origin: string;
    reconciled: boolean;
    approved_by: number;
    manifest: { version: string; capabilities: string[]; outbound?: HttpDestination[] };
    http_supported?: boolean;
};
export type SystemProduct = {
    product: {
        app: string;
        name?: string;
        publisher: string;
        revision: number;
        offered: number | null;
        target_org: number | null;
        distributing: boolean;
        dropping: boolean;
        request_id?: number | null;
        native_build?: NativeBuild;
    };
    releases: Release[];
    policy: {
        mode: string;
        auto_enable: boolean;
        release: number;
        defaults: Record<string, unknown>;
        done: boolean;
        failed_org: number | null;
        actor: number;
        executor: number;
    } | null;
    progress: { org: number; outcome: string; revision: number | null }[];
    installed: {
        org: number;
        scope: number;
        release: number;
        generation: number;
        installation: number;
        enabled: boolean;
        policy: number | null;
    }[];
    drop_ready: boolean;
    regions: number;
};

type ConfirmDialogState = {
    title: string;
    description: string;
    confirmLabel: string;
    destructive?: boolean;
    requireText?: string;
    onConfirm: () => void;
};

function ready(r: Release) {
    return (
        r.in_binary !== false &&
        r.state === 'ready' &&
        r.reconciled &&
        httpAvailable(r.manifest.capabilities, r.manifest.outbound, r.http_supported)
    );
}

function releaseBadgeVariant(state: string): 'success' | 'primary' | 'warning' | 'danger' | 'default' {
    if (state === 'ready') return 'success';
    if (state === 'deploying') return 'primary';
    if (state === 'approved') return 'warning';
    if (state === 'failed' || state === 'revoked') return 'danger';
    return 'default';
}

export function SystemCard({ item, vi }: { item: SystemProduct; vi: boolean }) {
    const t = local(vi);
    const { product: p, releases, policy, progress, installed } = item;
    const native = p.native_build;
    const offer = releases.find((r) => r.id === p.offered);
    const [busy, setBusy] = useState(false);
    const [failed, setFailed] = useState(false);
    const [target, setTarget] = useState(String(p.target_org ?? ''));
    const [defaults, setDefaults] = useState(JSON.stringify(policy?.defaults ?? {}));
    const [auto, setAuto] = useState(Boolean(policy?.auto_enable));
    const autoAllowed = offer && !requestsHttp(offer.manifest.capabilities, offer.manifest.outbound);
    const [required, setRequired] = useState(policy?.mode === 'required');
    const [confirmDialog, setConfirmDialog] = useState<ConfirmDialogState | null>(null);
    const [confirmInput, setConfirmInput] = useState('');
    const conflicts = progress.filter((x) => ['blocked', 'independent'].includes(x.outcome));
    const removable = policy && ['default', 'required'].includes(policy.mode);

    function openConfirm(dialog: ConfirmDialogState) {
        setConfirmInput('');
        setConfirmDialog(dialog);
    }

    async function send(change: Record<string, unknown>) {
        if (busy) return;
        setBusy(true);
        try {
            await sendAppCommand('/admin/system-apps', { app: p.app, revision: p.revision, change });
            router.reload({ onFinish: () => setBusy(false) });
            setFailed(false);
        } catch {
            setFailed(true);
            setBusy(false);
        }
    }

    function requestSavePolicy() {
        if (!offer) return;
        let parsed: unknown;
        try {
            parsed = JSON.parse(defaults);
        } catch {
            setFailed(true);
            return;
        }
        openConfirm({
            title: t('Apply organization policy?', 'Áp dụng chính sách toàn hệ thống?'),
            description: t(
                'Apply to all organizations, including future ones?',
                'Áp dụng cho mọi tổ chức hiện tại và tạo mới?',
            ),
            confirmLabel: t('Apply to every organization', 'Áp dụng cho mọi tổ chức'),
            onConfirm: () =>
                void send({
                    action: 'policy',
                    required,
                    auto_enable: auto && autoAllowed,
                    defaults: parsed,
                    grants: auto && autoAllowed ? offer.manifest.capabilities : [],
                }),
        });
    }

    return (
        <>
            <Card className="overflow-hidden">
                <fieldset className="m-0 min-w-0 border-0 p-0" disabled={busy}>
                    {/* Card Header */}
                    <CardHeader className="border-b border-[var(--border-subtle)] bg-[var(--bg-surface)]/60 pb-4">
                        <div className="flex flex-wrap items-start justify-between gap-3">
                            <div className="min-w-0 space-y-1.5">
                                <div className="flex flex-wrap items-center gap-2">
                                    <PackageCheck className="size-4 shrink-0 text-[var(--accent-fg)]" />
                                    <CardTitle className="text-base">{p.name ?? p.app}</CardTitle>
                                    {p.name && p.name !== p.app && (
                                        <Badge variant="default" className="font-mono text-[11px]">
                                            {p.app}
                                        </Badge>
                                    )}
                                    <Badge variant="outline">{p.publisher}</Badge>
                                    <Badge variant={p.distributing ? 'success' : 'default'}>
                                        {p.distributing ? `#${p.offered}` : t('Closed', 'Đã đóng')}
                                    </Badge>
                                    {p.dropping && (
                                        <Badge variant="danger">{t('Drop pending', 'Đang chờ xóa lược đồ')}</Badge>
                                    )}
                                </div>
                                <p className="text-xs text-[var(--text-muted)]">
                                    {t('Offered release', 'Bản phân phối')}:{' '}
                                    <span className="font-medium text-[var(--text-secondary)]">
                                        {p.distributing ? '#' + p.offered : t('Closed', 'Đã đóng')}
                                    </span>{' '}
                                    · {t('Registrations', 'Bản cài')}:{' '}
                                    <span className="font-medium text-[var(--text-secondary)]">{installed.length}</span>{' '}
                                    · {t('Data regions', 'Vùng dữ liệu')}:{' '}
                                    <span className="font-medium text-[var(--text-secondary)]">{item.regions}</span>
                                </p>
                            </div>
                            {p.distributing && (
                                <Button
                                    type="button"
                                    variant="outline"
                                    size="sm"
                                    onClick={() => void send({ action: 'withdraw' })}
                                >
                                    {t('Close new installs', 'Ngừng phân phối')}
                                </Button>
                            )}
                        </div>
                    </CardHeader>

                    <CardContent className="space-y-5 pt-5 text-sm">
                        {failed && (
                            <p
                                role="alert"
                                className="flex items-start gap-2 rounded-md border border-[var(--danger-fg)]/30 bg-[var(--danger-bg)] px-3.5 py-2.5 text-xs text-[var(--danger-fg)]"
                            >
                                <ShieldAlert className="mt-0.5 size-4 shrink-0" />
                                <span>
                                    {t(
                                        'Check the selection and reload before retrying.',
                                        'Kiểm tra lựa chọn và tải lại trước khi thử lại.',
                                    )}
                                </span>
                            </p>
                        )}

                        {/* Distribution target scope */}
                        <div className="max-w-sm space-y-1.5">
                            <Label htmlFor={`target-org-${p.app}`} className="text-xs text-[var(--text-secondary)]">
                                {t(
                                    'Organization ID for distribution (blank = all)',
                                    'ID tổ chức được cài (để trống = tất cả)',
                                )}
                            </Label>
                            <Input
                                id={`target-org-${p.app}`}
                                value={target}
                                onChange={(e) => setTarget(e.target.value)}
                                type="number"
                                min={1}
                                placeholder={t('All organizations', 'Tất cả tổ chức')}
                            />
                        </div>

                        {/* Unapproved native self-build */}
                        {native && !releases.some((r) => r.digest === native.digest) && (
                            <section className="space-y-2.5 rounded-lg border border-[var(--warning-fg)]/30 bg-[var(--warning-bg)]/50 p-4 text-xs">
                                <div className="flex flex-wrap items-center gap-2">
                                    <Cpu className="size-4 text-[var(--warning-fg)]" />
                                    <h3 className="font-semibold text-[var(--text-primary)]">
                                        native · {native.version} ·{' '}
                                        {t(
                                            'Self-build, publisher not verified',
                                            'Tự biên dịch, chưa xác minh nhà phát hành',
                                        )}
                                    </h3>
                                </div>
                                <code className="block break-all rounded bg-[var(--bg-elevated)] px-2.5 py-1.5 font-mono text-[11px] text-[var(--text-secondary)]">
                                    {native.digest}
                                </code>
                                {native.capabilities.length > 0 && (
                                    <div className="flex flex-wrap gap-1.5">
                                        {native.capabilities.map((cap) => (
                                            <Badge key={cap} variant="outline" className="font-mono text-[11px]">
                                                {cap}
                                            </Badge>
                                        ))}
                                    </div>
                                )}
                                <p className="text-[var(--warning-fg)]">
                                    {t(
                                        'Native code runs inside the server process. Review the source before approval.',
                                        'Mã native chạy trong tiến trình máy chủ. Đọc mã nguồn trước khi duyệt.',
                                    )}
                                </p>
                                {native.supported ? (
                                    <Button
                                        size="sm"
                                        type="button"
                                        disabled={p.dropping}
                                        onClick={() =>
                                            openConfirm({
                                                title: t(
                                                    'Approve native self-build?',
                                                    'Duyệt bản native tự biên dịch?',
                                                ),
                                                description: t(
                                                    'Approve only this build? Schema deployment still requires compasify migrate.',
                                                    'Chỉ duyệt bản này? Để triển khai lược đồ vẫn cần chạy compasify migrate.',
                                                ),
                                                confirmLabel: t('Approve this build', 'Duyệt bản này'),
                                                onConfirm: () =>
                                                    void send({ action: 'approve_native', digest: native.digest }),
                                            })
                                        }
                                    >
                                        {t('Approve this build', 'Duyệt bản này')}
                                    </Button>
                                ) : (
                                    <p className="font-medium text-[var(--danger-fg)]">
                                        {t('Unsupported host profile', 'Host chưa hỗ trợ cấu hình này')}
                                    </p>
                                )}
                            </section>
                        )}

                        {/* Releases list */}
                        {releases.length > 0 && (
                            <div className="space-y-3">
                                <h3 className="text-xs font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                                    {t('Releases', 'Các phiên bản')} ({releases.length})
                                </h3>
                                <div className="space-y-2.5">
                                    {releases.map((r) => (
                                        <section
                                            key={r.id}
                                            className="space-y-2.5 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-4 text-xs"
                                        >
                                            <div className="flex flex-wrap items-center justify-between gap-2">
                                                <div className="flex flex-wrap items-center gap-2">
                                                    <h4 className="text-sm font-semibold text-[var(--text-primary)]">
                                                        #{r.id} · {r.manifest.version}
                                                    </h4>
                                                    <Badge variant={releaseBadgeVariant(r.state)}>
                                                        {releaseState(r.state, vi)}
                                                    </Badge>
                                                    <Badge variant="outline" className="font-mono text-[11px]">
                                                        {r.runtime}
                                                    </Badge>
                                                    <Badge variant="default" className="text-[11px]">
                                                        {r.origin}
                                                    </Badge>
                                                </div>
                                                <Button
                                                    type="button"
                                                    size="sm"
                                                    disabled={
                                                        !ready(r) ||
                                                        p.dropping ||
                                                        (target !== '' &&
                                                            (!Number.isSafeInteger(Number(target)) ||
                                                                Number(target) < 1))
                                                    }
                                                    onClick={() =>
                                                        void send({
                                                            action: 'distribute',
                                                            release: r.id,
                                                            target_org: target === '' ? null : Number(target),
                                                        })
                                                    }
                                                >
                                                    {t('Offer for new installs', 'Phân phối cho bản cài mới')}
                                                </Button>
                                            </div>

                                            <div className="flex flex-wrap items-center gap-x-3 gap-y-1 text-[var(--text-secondary)]">
                                                <span>
                                                    {t('Approved by', 'Duyệt bởi')} #{r.approved_by}
                                                </span>
                                                {r.manifest.capabilities.length > 0 && (
                                                    <span className="flex flex-wrap items-center gap-1">
                                                        {r.manifest.capabilities.map((cap) => (
                                                            <Badge
                                                                key={cap}
                                                                variant="outline"
                                                                className="font-mono text-[11px]"
                                                            >
                                                                {cap}
                                                            </Badge>
                                                        ))}
                                                    </span>
                                                )}
                                            </div>

                                            {r.in_binary === false && (
                                                <p className="flex items-center gap-2 rounded-md border border-[var(--warning-fg)]/25 bg-[var(--warning-bg)] px-3 py-1.5 text-[var(--warning-fg)]">
                                                    <AlertTriangle className="size-3.5 shrink-0" />
                                                    <span>
                                                        {t(
                                                            'Not included in this server build. Data is retained.',
                                                            'Máy chủ thiếu bản native này. Dữ liệu vẫn được giữ.',
                                                        )}
                                                    </span>
                                                </p>
                                            )}
                                            {r.origin === 'self' && (
                                                <p className="text-[var(--warning-fg)]">
                                                    {t(
                                                        'Self-build, publisher not verified',
                                                        'Tự biên dịch, chưa xác minh nhà phát hành',
                                                    )}
                                                </p>
                                            )}
                                            {r.in_binary && r.state === 'approved' && (
                                                <p className="text-[var(--text-muted)]">
                                                    {t(
                                                        'Awaiting deployment: compasify migrate',
                                                        'Chờ triển khai: compasify migrate',
                                                    )}
                                                </p>
                                            )}

                                            <OutboundAccess
                                                label={'#' + r.id}
                                                vi={vi}
                                                rights={r.manifest.capabilities}
                                                rules={r.manifest.outbound}
                                                available={httpAvailable(
                                                    r.manifest.capabilities,
                                                    r.manifest.outbound,
                                                    r.http_supported,
                                                )}
                                            />

                                            <code className="block break-all rounded bg-[var(--bg-subtle)] px-2 py-1 font-mono text-[11px] text-[var(--text-muted)]">
                                                {r.digest}
                                            </code>
                                        </section>
                                    ))}
                                </div>
                            </div>
                        )}

                        {/* Installed releases and rollback */}
                        <details className="group rounded-lg border border-[var(--border-default)] bg-[var(--bg-surface)]">
                            <summary className="flex cursor-pointer list-none items-center justify-between gap-2 px-4 py-3 text-xs font-medium text-[var(--text-primary)] select-none hover:bg-[var(--bg-hover)]/50">
                                <span className="flex items-center gap-2">
                                    <Server className="size-3.5 text-[var(--accent-fg)]" />
                                    <span>
                                        {t('Installed releases and rollback', 'Bản đang dùng và khôi phục phiên bản')}
                                    </span>
                                </span>
                                <span className="flex items-center gap-2">
                                    <Badge variant="default">{installed.length}</Badge>
                                    <ChevronDown className="size-4 text-[var(--text-muted)] transition-transform group-open:rotate-180" />
                                </span>
                            </summary>
                            <div className="border-t border-[var(--border-subtle)] p-3">
                                {installed.length === 0 ? (
                                    <p className="py-2 text-center text-xs text-[var(--text-muted)]">
                                        {t('No active installations.', 'Chưa có bản cài đặt nào.')}
                                    </p>
                                ) : (
                                    <div className="divide-y divide-[var(--border-subtle)]">
                                        {installed.map((b) => (
                                            <div
                                                key={b.installation}
                                                className="flex flex-wrap items-center justify-between gap-2 py-2.5 text-xs first:pt-0 last:pb-0"
                                            >
                                                <div className="flex flex-wrap items-center gap-2">
                                                    <span className="font-medium text-[var(--text-primary)]">
                                                        {t('Organization', 'Tổ chức')} {b.org} / {b.scope || '—'}
                                                    </span>
                                                    <Badge variant="outline" className="font-mono text-[11px]">
                                                        #{b.release}
                                                    </Badge>
                                                    <Badge variant={b.enabled ? 'success' : 'default'}>
                                                        {b.enabled ? t('Enabled', 'Đang bật') : t('Off', 'Tắt')}
                                                    </Badge>
                                                </div>
                                                <div className="flex flex-wrap items-center gap-1.5">
                                                    {b.policy ? (
                                                        <Badge variant="primary">
                                                            {t('Managed by policy', 'Theo chính sách')}
                                                        </Badge>
                                                    ) : (
                                                        releases
                                                            .filter((r) => ready(r) && r.id !== b.release)
                                                            .map((r) => (
                                                                <Button
                                                                    key={r.id}
                                                                    type="button"
                                                                    size="sm"
                                                                    variant="outline"
                                                                    onClick={() =>
                                                                        openConfirm({
                                                                            title: t(
                                                                                'Switch release?',
                                                                                'Chuyển phiên bản?',
                                                                            ),
                                                                            description: t(
                                                                                'Switch release? New rights will require tenant approval.',
                                                                                'Đổi bản? Quyền mới cần tổ chức chấp thuận.',
                                                                            ),
                                                                            confirmLabel: `${t('Switch to', 'Đổi sang')} #${r.id}`,
                                                                            onConfirm: () =>
                                                                                void send({
                                                                                    action: 'switch',
                                                                                    installation: b.installation,
                                                                                    generation: b.generation,
                                                                                    release: r.id,
                                                                                }),
                                                                        })
                                                                    }
                                                                >
                                                                    {t('Switch to', 'Đổi sang')} #{r.id} ·{' '}
                                                                    {r.manifest.version}
                                                                </Button>
                                                            ))
                                                    )}
                                                </div>
                                            </div>
                                        ))}
                                    </div>
                                )}
                            </div>
                        </details>

                        {/* Organization Policy */}
                        <section className="space-y-3 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-4 text-xs">
                            <div className="flex flex-wrap items-center justify-between gap-2">
                                <h3 className="flex items-center gap-2 text-sm font-semibold text-[var(--text-primary)]">
                                    <Shield className="size-4 text-[var(--accent-fg)]" />
                                    <span>{t('Organization policy', 'Chính sách toàn hệ thống')}</span>
                                </h3>
                                {policy && (
                                    <Badge variant={policy.mode === 'required' ? 'primary' : 'default'}>
                                        {releaseState(policy.mode, vi)} · #{policy.release}
                                    </Badge>
                                )}
                            </div>

                            {policy && (
                                <div className="space-y-3 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-elevated)] p-3.5">
                                    <p className="text-[var(--text-secondary)]">
                                        {releaseState(policy.mode, vi)} · #{policy.release} ·{' '}
                                        {t('Approved by', 'Duyệt bởi')} #{policy.actor} · {t('Executor', 'Người chạy')}{' '}
                                        #{policy.executor}
                                    </p>

                                    <div className="flex flex-wrap gap-2">
                                        <Badge variant="success">
                                            {t('Applied', 'Đã áp dụng')}:{' '}
                                            {progress.filter((x) => x.outcome === 'applied').length}
                                        </Badge>
                                        <Badge variant={conflicts.length > 0 ? 'warning' : 'default'}>
                                            {t('Needs a decision', 'Cần quyết định')}: {conflicts.length}
                                        </Badge>
                                        <Badge variant="outline">
                                            {t('Skipped', 'Bỏ qua')}:{' '}
                                            {progress.filter((x) => x.outcome === 'skipped').length}
                                        </Badge>
                                    </div>

                                    {policy.failed_org !== null && (
                                        <p
                                            role="alert"
                                            className="flex items-center gap-2 rounded-md border border-[var(--danger-fg)]/30 bg-[var(--danger-bg)] px-3 py-2 text-[var(--danger-fg)]"
                                        >
                                            <ShieldAlert className="size-3.5 shrink-0" />
                                            <span>
                                                {t('Failed at organization', 'Lỗi tại tổ chức')} #{policy.failed_org}
                                            </span>
                                        </p>
                                    )}

                                    {!policy.done && (
                                        <Button type="button" size="sm" onClick={() => void send({ action: 'resume' })}>
                                            {t('Resume batch', 'Chạy tiếp lô')}
                                        </Button>
                                    )}

                                    {conflicts.length > 0 && (
                                        <div className="space-y-1.5 border-t border-[var(--border-subtle)] pt-2.5">
                                            {conflicts.map((x) => (
                                                <div
                                                    key={x.org}
                                                    className="flex flex-wrap items-center justify-between gap-2 rounded border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 py-2"
                                                >
                                                    <span className="font-medium text-[var(--text-primary)]">
                                                        #{x.org} · {releaseState(x.outcome, vi)}
                                                    </span>
                                                    <Button
                                                        type="button"
                                                        size="sm"
                                                        variant="outline"
                                                        disabled={!p.distributing || !removable || x.revision === null}
                                                        onClick={() =>
                                                            openConfirm({
                                                                title: t('Resolve conflict?', 'Xử lý xung đột?'),
                                                                description: t(
                                                                    'Override the block or adopt the existing app for this organization?',
                                                                    'Bỏ chặn hoặc liên kết bản cài hiện tại của tổ chức này?',
                                                                ),
                                                                confirmLabel: t('Resolve explicitly', 'Áp dụng riêng'),
                                                                onConfirm: () =>
                                                                    void send({
                                                                        action: 'resolve',
                                                                        org: x.org,
                                                                        org_revision: x.revision,
                                                                    }),
                                                            })
                                                        }
                                                    >
                                                        {t('Resolve explicitly', 'Áp dụng riêng')}
                                                    </Button>
                                                </div>
                                            ))}
                                        </div>
                                    )}

                                    {removable && (
                                        <div className="flex flex-wrap gap-2 border-t border-[var(--border-subtle)] pt-3">
                                            {[false, true].map((uninstall) => (
                                                <Button
                                                    key={String(uninstall)}
                                                    type="button"
                                                    size="sm"
                                                    variant="outline"
                                                    className={
                                                        uninstall
                                                            ? 'text-[var(--danger-fg)] hover:border-[var(--danger-fg)]/40 hover:bg-[var(--danger-bg)]'
                                                            : undefined
                                                    }
                                                    onClick={() =>
                                                        openConfirm({
                                                            title: t('Remove policy?', 'Gỡ chính sách?'),
                                                            description: t(
                                                                'Remove this policy? Application data will be retained.',
                                                                'Gỡ chính sách này? Dữ liệu ứng dụng được giữ lại.',
                                                            ),
                                                            confirmLabel: uninstall
                                                                ? t(
                                                                      'Uninstall all linked apps',
                                                                      'Gỡ toàn bộ bản liên kết',
                                                                  )
                                                                : t(
                                                                      'Transfer to organizations',
                                                                      'Chuyển thành bản thường',
                                                                  ),
                                                            destructive: uninstall,
                                                            onConfirm: () =>
                                                                void send({ action: 'remove_policy', uninstall }),
                                                        })
                                                    }
                                                >
                                                    {uninstall
                                                        ? t('Uninstall all linked apps', 'Gỡ toàn bộ bản liên kết')
                                                        : t('Transfer to organizations', 'Chuyển thành bản thường')}
                                                </Button>
                                            ))}
                                        </div>
                                    )}
                                </div>
                            )}

                            {offer &&
                                p.distributing &&
                                p.target_org === null &&
                                ready(offer) &&
                                (!policy || removable) && (
                                    <div className="space-y-3 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-elevated)] p-3.5">
                                        <p className="text-[var(--text-secondary)]">
                                            <span className="font-medium text-[var(--text-primary)]">
                                                {t('Release', 'Phiên bản')} #{offer.id}:
                                            </span>{' '}
                                            {offer.manifest.capabilities.join(', ') || '—'}
                                        </p>

                                        <div className="space-y-2">
                                            <label className="flex cursor-pointer items-center gap-2 text-[var(--text-primary)]">
                                                <input
                                                    type="checkbox"
                                                    className="size-4 rounded border-[var(--border-default)] accent-[var(--accent-primary)]"
                                                    checked={required}
                                                    onChange={(e) => setRequired(e.target.checked)}
                                                />{' '}
                                                {t('Required (configuration only)', 'Bắt buộc (chỉ cấu hình)')}
                                            </label>

                                            <label className="flex cursor-pointer items-start gap-2 text-[var(--text-primary)]">
                                                <input
                                                    type="checkbox"
                                                    className="mt-0.5 size-4 rounded border-[var(--border-default)] accent-[var(--accent-primary)]"
                                                    disabled={!autoAllowed}
                                                    checked={auto && autoAllowed}
                                                    onChange={(e) => setAuto(e.target.checked)}
                                                />{' '}
                                                {t(
                                                    'Approve requested rights. Only app-local data can auto-enable; other rights require tenant consent.',
                                                    'Duyệt quyền yêu cầu. Chỉ tự bật với dữ liệu riêng của app; quyền rộng hơn cần tổ chức duyệt.',
                                                )}
                                            </label>
                                        </div>

                                        <div className="space-y-1.5">
                                            <Label
                                                htmlFor={`policy-defaults-${p.app}`}
                                                className="text-xs text-[var(--text-secondary)]"
                                            >
                                                {t(
                                                    'Default settings: JSON flags and integers only',
                                                    'Cấu hình mặc định: JSON chỉ gồm cờ và số nguyên',
                                                )}
                                            </Label>
                                            <Input
                                                id={`policy-defaults-${p.app}`}
                                                className="font-mono text-xs"
                                                value={defaults}
                                                onChange={(e) => setDefaults(e.target.value)}
                                            />
                                        </div>

                                        <Button type="button" size="sm" onClick={requestSavePolicy}>
                                            {t('Apply to every organization', 'Áp dụng cho mọi tổ chức')}
                                        </Button>
                                    </div>
                                )}

                            {!policy && !(offer && p.distributing && p.target_org === null && ready(offer)) && (
                                <p className="text-[var(--text-muted)]">
                                    {t(
                                        'Distribute a ready release to all organizations to configure a system-wide policy.',
                                        'Phân phối một phiên bản sẵn sàng tới tất cả tổ chức để cấu hình chính sách toàn hệ thống.',
                                    )}
                                </p>
                            )}
                        </section>

                        {/* Schema lifecycle / Danger zone */}
                        <div className="flex flex-wrap items-center justify-between gap-3 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)]/50 px-4 py-3 text-xs">
                            <p className="flex items-center gap-2 text-[var(--text-muted)]">
                                <Database className="size-3.5 shrink-0" />
                                <span>
                                    {t(
                                        'The host verifies requests before changes to the shared schema.',
                                        'Host kiểm tra yêu cầu trước khi thay đổi lược đồ dùng chung.',
                                    )}
                                </span>
                            </p>
                            {p.dropping ? (
                                <div className="flex flex-wrap items-center gap-2">
                                    <Button
                                        type="button"
                                        size="sm"
                                        variant="outline"
                                        onClick={() => void send({ action: 'cancel_drop' })}
                                    >
                                        {t('Cancel pending drop', 'Hủy yêu cầu xóa')}
                                    </Button>
                                    {p.app === 'test-cases' && p.request_id && (
                                        <TestCasesRetention
                                            key={p.request_id}
                                            request={p.request_id}
                                            operation="drop_schema"
                                            label={p.publisher + ' / ' + p.app}
                                            vi={vi}
                                            onDone={() => router.reload()}
                                        />
                                    )}
                                </div>
                            ) : p.app === 'test-cases' ? (
                                <Button
                                    type="button"
                                    size="sm"
                                    variant="outline"
                                    className="text-[var(--danger-fg)] hover:border-[var(--danger-fg)]/40 hover:bg-[var(--danger-bg)]"
                                    disabled={!item.drop_ready}
                                    onClick={() =>
                                        openConfirm({
                                            title: t('Request schema deletion?', 'Yêu cầu xóa lược đồ dùng chung?'),
                                            description:
                                                t(
                                                    'Type this ID to request deleting the entire shared schema: ',
                                                    'Nhập ID này để yêu cầu xóa lược đồ dùng chung: ',
                                                ) + p.app,
                                            confirmLabel: t('Request schema deletion', 'Yêu cầu xóa lược đồ'),
                                            destructive: true,
                                            requireText: p.app,
                                            onConfirm: () => void send({ action: 'drop_schema', confirm_app: p.app }),
                                        })
                                    }
                                >
                                    {t('Request schema deletion', 'Yêu cầu xóa lược đồ')}
                                </Button>
                            ) : null}
                        </div>
                    </CardContent>
                </fieldset>
            </Card>

            <AlertDialog open={confirmDialog !== null} onOpenChange={(open) => !open && setConfirmDialog(null)}>
                <AlertDialogContent>
                    <AlertDialogHeader>
                        <AlertDialogTitle className="flex items-center gap-2">
                            {confirmDialog?.destructive && <Trash2 className="size-4 text-[var(--danger-fg)]" />}
                            <span>{confirmDialog?.title}</span>
                        </AlertDialogTitle>
                        <AlertDialogDescription>{confirmDialog?.description}</AlertDialogDescription>
                    </AlertDialogHeader>
                    {confirmDialog?.requireText && (
                        <Input
                            autoComplete="off"
                            spellCheck={false}
                            placeholder={confirmDialog.requireText}
                            value={confirmInput}
                            onChange={(e) => setConfirmInput(e.target.value)}
                        />
                    )}
                    <AlertDialogFooter>
                        <AlertDialogCancel>{t('Cancel', 'Hủy')}</AlertDialogCancel>
                        <AlertDialogAction
                            disabled={
                                confirmDialog?.requireText !== undefined && confirmInput !== confirmDialog.requireText
                            }
                            className={
                                confirmDialog?.destructive ? 'bg-[#C9372C] text-white hover:bg-[#AE2E24]' : undefined
                            }
                            onClick={() => {
                                if (
                                    confirmDialog?.requireText !== undefined &&
                                    confirmInput !== confirmDialog.requireText
                                )
                                    return;
                                const run = confirmDialog?.onConfirm;
                                setConfirmDialog(null);
                                run?.();
                            }}
                        >
                            {confirmDialog?.confirmLabel}
                        </AlertDialogAction>
                    </AlertDialogFooter>
                </AlertDialogContent>
            </AlertDialog>
        </>
    );
}

export default function SystemApps({
    catalog,
    packages,
}: {
    catalog: { apps: SystemProduct[]; bundled?: { app: string; version: string; digest: string }[] };
    packages?: PackageIndex;
}) {
    const { auth } = usePage<SharedPageProps>().props;
    const { locale } = useTranslation();
    const vi = locale === 'vi';
    const t = local(vi);
    const isSuperAdmin = auth?.user?.is_super_admin === true;
    const title = t('App releases and policies', 'Phiên bản và chính sách ứng dụng');
    const subtitle = t(
        'Review signed app packages, distribute releases across organizations, and manage instance-wide policies.',
        'Duyệt các gói ứng dụng đã ký, phân phối phiên bản tới tổ chức và quản lý chính sách toàn hệ thống.',
    );

    const activeKeysCount = packages ? packages.keys.filter((k) => !k.revoked).length : 0;
    const totalKeysCount = packages ? packages.keys.length : 0;
    const openPackagesCount = packages
        ? packages.entries.filter((e) => e.state === 'pending' || e.state === 'scanned').length
        : 0;
    const distributingAppsCount = catalog.apps.filter((a) => a.product.distributing).length;
    const totalInstallations = catalog.apps.reduce((sum, a) => sum + a.installed.length, 0);

    return (
        <SystemSettingsLayout
            activeSection="system-apps"
            title={title}
            subtitle={subtitle}
            maxWidth="max-w-6xl"
            headerActions={
                <Button type="button" size="sm" variant="outline" onClick={() => router.reload()}>
                    <RefreshCw className="size-3.5" />
                    {t('Reload progress', 'Tải lại tiến độ')}
                </Button>
            }
        >
            <Head title={title} />
            <div className="space-y-6">
                {/* Summary KPI Strip */}
                {isSuperAdmin && (
                    <div className="grid gap-4 sm:grid-cols-2 lg:grid-cols-4">
                        <div className="rounded-lg border border-[var(--border-default)] bg-[var(--bg-elevated)] p-4">
                            <div className="flex items-center justify-between text-xs font-medium text-[var(--text-muted)]">
                                <span>{t('Trusted keys', 'Khóa tin cậy')}</span>
                                <KeyRound className="size-4 text-[var(--accent-fg)]" />
                            </div>
                            <p className="mt-2 text-2xl font-bold text-[var(--text-primary)]">{activeKeysCount}</p>
                            <p className="mt-1 text-[11px] text-[var(--text-muted)]">
                                {totalKeysCount} {t('total registered', 'tổng số khóa')}
                            </p>
                        </div>

                        <div className="rounded-lg border border-[var(--border-default)] bg-[var(--bg-elevated)] p-4">
                            <div className="flex items-center justify-between text-xs font-medium text-[var(--text-muted)]">
                                <span>{t('Packages in review', 'Gói chờ duyệt')}</span>
                                <Box className="size-4 text-[var(--accent-fg)]" />
                            </div>
                            <p className="mt-2 text-2xl font-bold text-[var(--text-primary)]">{openPackagesCount}</p>
                            <p className="mt-1 text-[11px] text-[var(--text-muted)]">
                                {packages?.entries.length ?? 0} {t('submitted total', 'tổng gói đã gửi')}
                            </p>
                        </div>

                        <div className="rounded-lg border border-[var(--border-default)] bg-[var(--bg-elevated)] p-4">
                            <div className="flex items-center justify-between text-xs font-medium text-[var(--text-muted)]">
                                <span>{t('Distributing apps', 'Ứng dụng đang phân phối')}</span>
                                <PackageCheck className="size-4 text-[var(--accent-fg)]" />
                            </div>
                            <p className="mt-2 text-2xl font-bold text-[var(--text-primary)]">
                                {distributingAppsCount}
                            </p>
                            <p className="mt-1 text-[11px] text-[var(--text-muted)]">
                                {catalog.apps.length} {t('approved apps', 'ứng dụng đã duyệt')}
                            </p>
                        </div>

                        <div className="rounded-lg border border-[var(--border-default)] bg-[var(--bg-elevated)] p-4">
                            <div className="flex items-center justify-between text-xs font-medium text-[var(--text-muted)]">
                                <span>{t('Installations', 'Bản cài đặt')}</span>
                                <Layers className="size-4 text-[var(--accent-fg)]" />
                            </div>
                            <p className="mt-2 text-2xl font-bold text-[var(--text-primary)]">{totalInstallations}</p>
                            <p className="mt-1 text-[11px] text-[var(--text-muted)]">
                                {t('Across all organizations', 'Trên tất cả tổ chức')}
                            </p>
                        </div>
                    </div>
                )}

                {isSuperAdmin && packages && <SystemPackages index={packages} vi={vi} />}

                {isSuperAdmin && !!catalog.bundled?.length && (
                    <Card>
                        <CardHeader>
                            <CardTitle className="flex items-center gap-2 text-base">
                                <Box className="size-4 text-[var(--accent-fg)]" />
                                <span>
                                    {t(
                                        'Verified image packages seen by this instance',
                                        'Gói trong image đã được xác minh trên hệ thống này',
                                    )}
                                </span>
                            </CardTitle>
                            <CardDescription>
                                {t(
                                    'Import with app:import, then review separately. No automatic installs.',
                                    'Nhập bằng app:import, sau đó duyệt riêng. Không tự cài.',
                                )}
                            </CardDescription>
                        </CardHeader>
                        <CardContent>
                            <div className="overflow-x-auto rounded-md border border-[var(--border-subtle)]">
                                <table className="w-full text-left text-xs">
                                    <thead className="border-b border-[var(--border-subtle)] bg-[var(--bg-surface)] text-[var(--text-muted)]">
                                        <tr>
                                            <th className="px-3.5 py-2.5 font-medium">{t('App', 'Ứng dụng')}</th>
                                            <th className="px-3.5 py-2.5 font-medium">{t('Version', 'Phiên bản')}</th>
                                            <th className="px-3.5 py-2.5 font-medium">{t('Digest', 'Mã băm')}</th>
                                        </tr>
                                    </thead>
                                    <tbody className="divide-y divide-[var(--border-subtle)]">
                                        {catalog.bundled.map((b) => (
                                            <tr key={b.digest} className="hover:bg-[var(--bg-surface)]/50">
                                                <td className="px-3.5 py-2.5 font-medium text-[var(--text-primary)]">
                                                    {b.app}
                                                </td>
                                                <td className="px-3.5 py-2.5">
                                                    <Badge variant="outline" className="font-mono text-[11px]">
                                                        {b.version}
                                                    </Badge>
                                                </td>
                                                <td className="px-3.5 py-2.5 font-mono text-[11px] break-all text-[var(--text-secondary)]">
                                                    {b.digest}
                                                </td>
                                            </tr>
                                        ))}
                                    </tbody>
                                </table>
                            </div>
                        </CardContent>
                    </Card>
                )}

                <section className="space-y-4">
                    <div className="flex items-center justify-between gap-2">
                        <h2 className="flex items-center gap-2 text-base font-semibold text-[var(--text-primary)]">
                            <Layers className="size-4 text-[var(--accent-fg)]" />
                            <span>{t('Release distribution', 'Phân phối phiên bản')}</span>
                        </h2>
                        <Badge variant="default">{catalog.apps.length}</Badge>
                    </div>
                    {catalog.apps.length === 0 && (
                        <div className="rounded-lg border border-dashed border-[var(--border-default)] bg-[var(--bg-surface)] px-4 py-10 text-center">
                            <PackageCheck className="mx-auto mb-2 size-7 text-[var(--text-muted)]" />
                            <p className="text-sm font-medium text-[var(--text-secondary)]">
                                {t('No approved releases.', 'Chưa có bản phát hành được duyệt.')}
                            </p>
                            <p className="mt-1 text-xs text-[var(--text-muted)]">
                                {t(
                                    'Approve and deploy a signed package above to distribute it to organizations.',
                                    'Duyệt và triển khai gói đã ký ở trên để phân phối tới các tổ chức.',
                                )}
                            </p>
                        </div>
                    )}
                    {isSuperAdmin &&
                        catalog.apps.map((item) => (
                            <SystemCard key={item.product.app + ':' + item.product.revision} item={item} vi={vi} />
                        ))}
                </section>
            </div>
        </SystemSettingsLayout>
    );
}
