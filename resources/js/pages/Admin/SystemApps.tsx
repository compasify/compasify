import { Head, router, usePage } from '@inertiajs/react';
import { AlertTriangle, Box, KeyRound, Layers, PackageCheck, RefreshCw, ShieldAlert, Trash2 } from 'lucide-react';
import { useState } from 'react';
import { SettingsDisclosure, SettingsGroup } from '@/components/admin/SettingsParts';
import { StatTile } from '@/components/admin/StatTile';
import { OutboundAccess } from '@/components/integrations/OutboundAccess';
import { SystemPackages } from '@/components/integrations/SystemPackages';
import { TestCasesRetention } from '@/components/integrations/TestCasesRetention';
import {
    SettingsBody,
    SettingsCard,
    SettingsEmpty,
    SettingsField,
    SettingsNote,
    SettingsRow,
    SettingsRows,
    SettingsTable,
} from '@/components/settings/SettingsPrimitives';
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
import { Input } from '@/components/ui/input';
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

function Rights({ items }: { items: string[] }) {
    return (
        <div className="flex flex-wrap gap-1.5">
            {items.map((item) => (
                <Badge key={item} variant="outline" className="font-mono text-[11px] break-all">
                    {item}
                </Badge>
            ))}
        </div>
    );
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
            <fieldset className="min-w-0 border-0 p-0" disabled={busy}>
                <SettingsCard
                    title={p.name ?? p.app}
                    badges={p.dropping && <Badge variant="danger">{t('Drop pending', 'Đang chờ xóa lược đồ')}</Badge>}
                    description={
                        <>
                            {p.name && p.name !== p.app && (
                                <>
                                    <code className="font-mono text-[11px]">{p.app}</code> ·{' '}
                                </>
                            )}
                            {p.publisher} · {t('Offered release', 'Bản phân phối')}:{' '}
                            {p.distributing ? '#' + p.offered : t('Closed', 'Đã đóng')} ·{' '}
                            {t('Registrations', 'Bản cài')}: {installed.length} · {t('Data regions', 'Vùng dữ liệu')}:{' '}
                            {item.regions}
                        </>
                    }
                    action={
                        p.distributing && (
                            <Button
                                type="button"
                                variant="outline"
                                size="sm"
                                onClick={() => void send({ action: 'withdraw' })}
                            >
                                {t('Close new installs', 'Ngừng phân phối')}
                            </Button>
                        )
                    }
                >
                    {failed && (
                        <SettingsBody>
                            <SettingsNote icon={ShieldAlert} tone="danger" role="alert">
                                {t(
                                    'Check the selection and reload before retrying.',
                                    'Kiểm tra lựa chọn và tải lại trước khi thử lại.',
                                )}
                            </SettingsNote>
                        </SettingsBody>
                    )}

                    {native && !releases.some((r) => r.digest === native.digest) && (
                        <SettingsGroup
                            title={
                                <>
                                    native · {native.version} ·{' '}
                                    {t(
                                        'Self-build, publisher not verified',
                                        'Tự biên dịch, chưa xác minh nhà phát hành',
                                    )}
                                </>
                            }
                            className="space-y-3 text-xs"
                        >
                            <code className="block font-mono text-[11px] break-all text-[var(--text-secondary)]">
                                {native.digest}
                            </code>
                            {native.capabilities.length > 0 && <Rights items={native.capabilities} />}
                            <SettingsNote icon={AlertTriangle} tone="warning">
                                {t(
                                    'Native code runs inside the server process. Review the source before approval.',
                                    'Mã native chạy trong tiến trình máy chủ. Đọc mã nguồn trước khi duyệt.',
                                )}
                            </SettingsNote>
                            {native.supported ? (
                                <Button
                                    size="sm"
                                    type="button"
                                    disabled={p.dropping}
                                    onClick={() =>
                                        openConfirm({
                                            title: t('Approve native self-build?', 'Duyệt bản native tự biên dịch?'),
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
                        </SettingsGroup>
                    )}

                    <SettingsGroup title={t('Releases', 'Các phiên bản')}>
                        <SettingsField
                            id={`target-org-${p.app}`}
                            className="max-w-sm"
                            label={t(
                                'Organization ID for distribution (blank = all)',
                                'ID tổ chức được cài (để trống = tất cả)',
                            )}
                        >
                            <Input
                                id={`target-org-${p.app}`}
                                value={target}
                                onChange={(e) => setTarget(e.target.value)}
                                type="number"
                                min={1}
                                placeholder={t('All organizations', 'Tất cả tổ chức')}
                            />
                        </SettingsField>
                    </SettingsGroup>
                    {releases.length > 0 && (
                        <SettingsRows>
                            {releases.map((r) => (
                                <SettingsRow
                                    key={r.id}
                                    title={`#${r.id} · ${r.manifest.version}`}
                                    meta={
                                        <Badge variant={releaseBadgeVariant(r.state)}>
                                            {releaseState(r.state, vi)}
                                        </Badge>
                                    }
                                    description={
                                        <>
                                            {r.runtime === 'wasm'
                                                ? 'Wasm'
                                                : r.runtime === 'native'
                                                  ? 'Native'
                                                  : r.runtime}{' '}
                                            ·{' '}
                                            {r.origin === 'self'
                                                ? t(
                                                      'Self-build, publisher not verified',
                                                      'Tự biên dịch, chưa xác minh nhà phát hành',
                                                  )
                                                : r.origin === 'package'
                                                  ? t('Signed package', 'Gói đã ký')
                                                  : r.origin}{' '}
                                            · {t('Approved by', 'Duyệt bởi')} #{r.approved_by}
                                        </>
                                    }
                                    actions={
                                        <Button
                                            type="button"
                                            size="sm"
                                            disabled={
                                                !ready(r) ||
                                                p.dropping ||
                                                (target !== '' &&
                                                    (!Number.isSafeInteger(Number(target)) || Number(target) < 1))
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
                                    }
                                >
                                    <div className="mt-3 space-y-3 text-xs">
                                        {r.manifest.capabilities.length > 0 && (
                                            <Rights items={r.manifest.capabilities} />
                                        )}
                                        {r.in_binary === false && (
                                            <SettingsNote icon={AlertTriangle} tone="warning">
                                                {t(
                                                    'Not included in this server build. Data is retained.',
                                                    'Máy chủ thiếu bản native này. Dữ liệu vẫn được giữ.',
                                                )}
                                            </SettingsNote>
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

                                        <code className="block font-mono text-[11px] break-all text-[var(--text-muted)]">
                                            {r.digest}
                                        </code>
                                    </div>
                                </SettingsRow>
                            ))}
                        </SettingsRows>
                    )}

                    <SettingsDisclosure
                        title={t('Installed releases and rollback', 'Bản đang dùng và khôi phục phiên bản')}
                        badges={<Badge>{installed.length}</Badge>}
                    >
                        {installed.length === 0 ? (
                            <SettingsEmpty>{t('No active installations.', 'Chưa có bản cài đặt nào.')}</SettingsEmpty>
                        ) : (
                            <SettingsRows>
                                {installed.map((b) => (
                                    <SettingsRow
                                        key={b.installation}
                                        title={
                                            <>
                                                {t('Organization', 'Tổ chức')} {b.org} / {b.scope || '—'}
                                            </>
                                        }
                                        meta={!b.enabled && <Badge>{t('Off', 'Tắt')}</Badge>}
                                        description={
                                            <>
                                                {t('Release', 'Phiên bản')} #{b.release}
                                                {b.policy && ' · ' + t('Managed by policy', 'Theo chính sách')}
                                            </>
                                        }
                                        actions={
                                            !b.policy &&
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
                                                                title: t('Switch release?', 'Chuyển phiên bản?'),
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
                                                        {t('Switch to', 'Đổi sang')} #{r.id} · {r.manifest.version}
                                                    </Button>
                                                ))
                                        }
                                    />
                                ))}
                            </SettingsRows>
                        )}
                    </SettingsDisclosure>

                    <SettingsGroup title={t('Organization policy', 'Chính sách toàn hệ thống')} className="text-xs">
                        {policy && (
                            <>
                                <p className="text-[var(--text-secondary)]">
                                    {releaseState(policy.mode, vi)} · #{policy.release} · {t('Applied', 'Đã áp dụng')}:{' '}
                                    {progress.filter((x) => x.outcome === 'applied').length} ·{' '}
                                    <span className={conflicts.length > 0 ? 'text-[var(--warning-fg)]' : undefined}>
                                        {t('Needs a decision', 'Cần quyết định')}: {conflicts.length}
                                    </span>{' '}
                                    · {t('Skipped', 'Bỏ qua')}: {progress.filter((x) => x.outcome === 'skipped').length}
                                </p>
                                {policy.failed_org !== null && (
                                    <SettingsNote icon={ShieldAlert} tone="danger" role="alert">
                                        {t('Failed at organization', 'Lỗi tại tổ chức')} #{policy.failed_org}
                                    </SettingsNote>
                                )}
                                {!policy.done && (
                                    <Button type="button" size="sm" onClick={() => void send({ action: 'resume' })}>
                                        {t('Resume batch', 'Chạy tiếp lô')}
                                    </Button>
                                )}

                                {conflicts.length > 0 && (
                                    <ul className="-mx-5 divide-y divide-[var(--border-subtle)] border-y border-[var(--border-subtle)]">
                                        {conflicts.map((x) => (
                                            <li
                                                key={x.org}
                                                className="flex flex-wrap items-center justify-between gap-2 px-5 py-2.5"
                                            >
                                                <span className="font-medium text-[var(--text-primary)]">
                                                    {t('Organization', 'Tổ chức')} #{x.org} ·{' '}
                                                    {releaseState(x.outcome, vi)}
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
                                            </li>
                                        ))}
                                    </ul>
                                )}
                                {removable && (
                                    <div className="flex flex-wrap gap-2">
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
                                                            ? t('Uninstall all linked apps', 'Gỡ toàn bộ bản liên kết')
                                                            : t('Transfer to organizations', 'Chuyển thành bản thường'),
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
                            </>
                        )}

                        {offer && p.distributing && p.target_org === null && ready(offer) && (!policy || removable) && (
                            <>
                                <p className="text-[var(--text-secondary)] wrap-anywhere">
                                    {t('Release', 'Phiên bản')} #{offer.id}:{' '}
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

                                <SettingsField
                                    id={`policy-defaults-${p.app}`}
                                    label={t(
                                        'Default settings: JSON flags and integers only',
                                        'Cấu hình mặc định: JSON chỉ gồm cờ và số nguyên',
                                    )}
                                >
                                    <Input
                                        id={`policy-defaults-${p.app}`}
                                        className="font-mono text-xs"
                                        value={defaults}
                                        onChange={(e) => setDefaults(e.target.value)}
                                    />
                                </SettingsField>
                                <Button type="button" size="sm" onClick={requestSavePolicy}>
                                    {t('Apply to every organization', 'Áp dụng cho mọi tổ chức')}
                                </Button>
                            </>
                        )}

                        {!policy && !(offer && p.distributing && p.target_org === null && ready(offer)) && (
                            <p className="text-[var(--text-muted)]">
                                {t(
                                    'Distribute a ready release to all organizations to configure a system-wide policy.',
                                    'Phân phối một phiên bản sẵn sàng tới tất cả tổ chức để cấu hình chính sách toàn hệ thống.',
                                )}
                            </p>
                        )}
                    </SettingsGroup>

                    {(p.dropping || p.app === 'test-cases') && (
                        <SettingsGroup
                            title={t('Shared schema', 'Lược đồ dùng chung')}
                            description={t(
                                'The host verifies requests before changes to the shared schema.',
                                'Host kiểm tra yêu cầu trước khi thay đổi lược đồ dùng chung.',
                            )}
                        >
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
                        </SettingsGroup>
                    )}
                </SettingsCard>
            </fieldset>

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
                            variant={confirmDialog?.destructive ? 'destructive' : 'default'}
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
            headerActions={
                <Button type="button" size="sm" variant="outline" onClick={() => router.reload()}>
                    <RefreshCw className="size-3.5" />
                    {t('Reload progress', 'Tải lại tiến độ')}
                </Button>
            }
        >
            <Head title={title} />
            <div className="space-y-6">
                {isSuperAdmin && (
                    <div className="grid gap-4 sm:grid-cols-2 lg:grid-cols-4">
                        <StatTile
                            icon={KeyRound}
                            label={t('Trusted keys', 'Khóa tin cậy')}
                            value={activeKeysCount}
                            hint={`${totalKeysCount} ${t('total registered', 'tổng số khóa')}`}
                        />
                        <StatTile
                            icon={Box}
                            label={t('Packages in review', 'Gói chờ duyệt')}
                            value={openPackagesCount}
                            hint={`${packages?.entries.length ?? 0} ${t('submitted total', 'tổng gói đã gửi')}`}
                        />
                        <StatTile
                            icon={PackageCheck}
                            label={t('Distributing apps', 'Ứng dụng đang phân phối')}
                            value={distributingAppsCount}
                            hint={`${catalog.apps.length} ${t('approved apps', 'ứng dụng đã duyệt')}`}
                        />
                        <StatTile
                            icon={Layers}
                            label={t('Installations', 'Bản cài đặt')}
                            value={totalInstallations}
                            hint={t('Across all organizations', 'Trên tất cả tổ chức')}
                        />
                    </div>
                )}

                {isSuperAdmin && packages && <SystemPackages index={packages} vi={vi} />}

                {isSuperAdmin && !!catalog.bundled?.length && (
                    <SettingsCard
                        title={t(
                            'Verified image packages seen by this instance',
                            'Gói trong image đã được xác minh trên hệ thống này',
                        )}
                        count={catalog.bundled.length}
                        description={t(
                            'Import with app:import, then review separately. No automatic installs.',
                            'Nhập bằng app:import, sau đó duyệt riêng. Không tự cài.',
                        )}
                    >
                        <SettingsTable className="[&_table]:min-w-[36rem]">
                            <table>
                                <thead>
                                    <tr>
                                        <th>{t('App', 'Ứng dụng')}</th>
                                        <th>{t('Version', 'Phiên bản')}</th>
                                        <th>{t('Digest', 'Mã băm')}</th>
                                    </tr>
                                </thead>
                                <tbody>
                                    {catalog.bundled.map((b) => (
                                        <tr key={b.digest}>
                                            <td className="font-medium">{b.app}</td>
                                            <td className="font-mono text-xs">{b.version}</td>
                                            <td className="font-mono text-[11px] break-all text-[var(--text-secondary)]">
                                                {b.digest}
                                            </td>
                                        </tr>
                                    ))}
                                </tbody>
                            </table>
                        </SettingsTable>
                    </SettingsCard>
                )}

                {catalog.apps.length === 0 ? (
                    <SettingsCard title={t('Release distribution', 'Phân phối phiên bản')} count={0}>
                        <SettingsEmpty>
                            {t('No approved releases.', 'Chưa có bản phát hành được duyệt.')}{' '}
                            {t(
                                'Approve and deploy a signed package above to distribute it to organizations.',
                                'Duyệt và triển khai gói đã ký ở trên để phân phối tới các tổ chức.',
                            )}
                        </SettingsEmpty>
                    </SettingsCard>
                ) : (
                    <section className="space-y-4">
                        <h2 className="flex items-center gap-2 text-sm font-semibold text-[var(--text-primary)]">
                            {t('Release distribution', 'Phân phối phiên bản')}
                            <Badge>{catalog.apps.length}</Badge>
                        </h2>
                        {isSuperAdmin &&
                            catalog.apps.map((item) => (
                                <SystemCard key={item.product.app + ':' + item.product.revision} item={item} vi={vi} />
                            ))}
                    </section>
                )}
            </div>
        </SystemSettingsLayout>
    );
}
