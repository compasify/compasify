import { router } from '@inertiajs/react';
import {
    AlertTriangle,
    CheckCircle2,
    ChevronDown,
    Database,
    FileArchive,
    Info,
    KeyRound,
    Package,
    ShieldAlert,
    ShieldCheck,
    Upload,
} from 'lucide-react';
import { useRef, useState } from 'react';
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
import { local, sendAppCommand } from '@/lib/managedApps';
import {
    canDeploy,
    canTrust,
    decisions,
    isRunnableScan,
    packageDelta,
    packageHttpAvailable,
    reviewCommand,
    uploadCommand,
    validReason,
    validUpload,
    type PackageEntry,
    type PackageIndex,
    type SigningKey,
} from '@/lib/systemPackages';
import { OutboundAccess } from './OutboundAccess';

type Prepare = () => Record<string, unknown> | Promise<Record<string, unknown>>;
type Send = (prepare: Prepare, clear?: () => void) => void;

type ConfirmState = {
    title: string;
    description: string;
    detail?: string;
    confirmLabel: string;
    destructive?: boolean;
    onConfirm: () => void;
};

function ConfirmActionDialog({
    dialog,
    onClose,
    vi,
}: {
    dialog: ConfirmState | null;
    onClose: () => void;
    vi: boolean;
}) {
    const t = local(vi);
    return (
        <AlertDialog open={dialog !== null} onOpenChange={(open) => !open && onClose()}>
            <AlertDialogContent>
                <AlertDialogHeader>
                    <AlertDialogTitle>{dialog?.title}</AlertDialogTitle>
                    <AlertDialogDescription>{dialog?.description}</AlertDialogDescription>
                </AlertDialogHeader>
                {dialog?.detail && (
                    <pre className="max-h-32 overflow-auto rounded-md border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-2.5 font-mono text-xs break-all whitespace-pre-wrap text-[var(--text-secondary)]">
                        {dialog.detail}
                    </pre>
                )}
                <AlertDialogFooter>
                    <AlertDialogCancel>{t('Cancel', 'Hủy')}</AlertDialogCancel>
                    <AlertDialogAction
                        className={dialog?.destructive ? 'bg-[#C9372C] text-white hover:bg-[#AE2E24]' : undefined}
                        onClick={() => {
                            const run = dialog?.onConfirm;
                            onClose();
                            run?.();
                        }}
                    >
                        {dialog?.confirmLabel}
                    </AlertDialogAction>
                </AlertDialogFooter>
            </AlertDialogContent>
        </AlertDialog>
    );
}

function PublisherKeys({
    keys,
    vi,
    send,
    askConfirm,
}: {
    keys: SigningKey[];
    vi: boolean;
    send: Send;
    askConfirm: (dialog: ConfirmState) => void;
}) {
    const t = local(vi);
    const [publisher, setPublisher] = useState('');
    const [key, setKey] = useState('');
    const [verified, setVerified] = useState(false);
    const activeCount = keys.filter((k) => !k.revoked).length;

    return (
        <details
            className="group rounded-lg border border-[var(--border-default)] bg-[var(--bg-surface)]"
            open={keys.length === 0}
        >
            <summary className="flex cursor-pointer list-none items-center justify-between gap-2 px-4 py-3 text-sm font-medium text-[var(--text-primary)] select-none hover:bg-[var(--bg-hover)]/50">
                <span className="flex items-center gap-2">
                    <KeyRound className="size-4 text-[var(--accent-fg)]" />
                    <span>
                        {t('Publisher keys', 'Khóa nhà phát hành')} ({keys.length})
                    </span>
                </span>
                <span className="flex items-center gap-2">
                    <Badge variant={activeCount > 0 ? 'success' : 'warning'}>
                        {activeCount} {t('active', 'đang hoạt động')}
                    </Badge>
                    <ChevronDown className="size-4 text-[var(--text-muted)] transition-transform group-open:rotate-180" />
                </span>
            </summary>

            <div className="space-y-4 border-t border-[var(--border-subtle)] p-4">
                {keys.length > 0 && (
                    <div className="space-y-2">
                        {keys.map((k) => (
                            <div
                                key={k.public_key}
                                className="flex flex-wrap items-start justify-between gap-3 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-elevated)] p-3"
                            >
                                <div className="min-w-0 flex-1 space-y-1">
                                    <div className="flex flex-wrap items-center gap-2">
                                        <strong className="text-sm font-semibold text-[var(--text-primary)]">
                                            {k.publisher}
                                        </strong>
                                        <Badge variant={k.revoked ? 'danger' : 'success'}>
                                            {k.revoked ? t('Revoked', 'Đã thu hồi') : t('Trusted', 'Đang tin cậy')}
                                        </Badge>
                                    </div>
                                    <code className="block break-all rounded bg-[var(--bg-subtle)] px-2 py-1 font-mono text-[11px] text-[var(--text-secondary)]">
                                        {k.public_key}
                                    </code>
                                </div>
                                {!k.revoked && (
                                    <Button
                                        type="button"
                                        size="sm"
                                        variant="outline"
                                        className="shrink-0 text-[var(--danger-fg)] hover:border-[var(--danger-fg)]/40 hover:bg-[var(--danger-bg)]"
                                        onClick={() =>
                                            askConfirm({
                                                title: t('Revoke publisher key?', 'Thu hồi khóa nhà phát hành?'),
                                                description: t(
                                                    'Revoke this key and invalidate its packages?',
                                                    'Thu hồi khóa và vô hiệu hóa các gói đã ký bằng khóa này?',
                                                ),
                                                detail: `${k.publisher}\n${k.public_key}`,
                                                confirmLabel: t('Revoke key', 'Thu hồi khóa'),
                                                destructive: true,
                                                onConfirm: () =>
                                                    send(() => ({ action: 'revoke', public_key: k.public_key })),
                                            })
                                        }
                                    >
                                        {t('Revoke key', 'Thu hồi khóa')}
                                    </Button>
                                )}
                            </div>
                        ))}
                    </div>
                )}

                <div className="space-y-3 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-elevated)] p-3.5">
                    <div className="flex items-start gap-2 text-xs text-[var(--text-muted)]">
                        <ShieldCheck className="mt-0.5 size-4 shrink-0 text-[var(--accent-fg)]" />
                        <p>
                            {t(
                                'Verify the publisher and key independently. Never enter a private key.',
                                'Xác minh riêng nhà phát hành và khóa. Không nhập khóa bí mật.',
                            )}
                        </p>
                    </div>

                    <div className="grid gap-3 sm:grid-cols-2">
                        <div className="space-y-1.5">
                            <Label htmlFor="publisher-id-input" className="text-xs text-[var(--text-secondary)]">
                                {t(
                                    'Publisher ID (lowercase letters, digits, hyphens)',
                                    'ID nhà phát hành (chữ thường, số, gạch nối)',
                                )}
                            </Label>
                            <Input
                                id="publisher-id-input"
                                autoComplete="off"
                                spellCheck={false}
                                placeholder="acme-corp"
                                value={publisher}
                                onChange={(e) => {
                                    setPublisher(e.target.value);
                                    setVerified(false);
                                }}
                            />
                        </div>
                        <div className="space-y-1.5">
                            <Label htmlFor="publisher-key-input" className="text-xs text-[var(--text-secondary)]">
                                {t(
                                    'Ed25519 public key (64 lowercase hex digits)',
                                    'Khóa công khai Ed25519 (64 ký tự hex viết thường)',
                                )}
                            </Label>
                            <Input
                                id="publisher-key-input"
                                className="font-mono text-xs"
                                autoComplete="off"
                                spellCheck={false}
                                placeholder="0123abcd..."
                                value={key}
                                onChange={(e) => {
                                    setKey(e.target.value);
                                    setVerified(false);
                                }}
                            />
                        </div>
                    </div>

                    <label className="flex cursor-pointer items-center gap-2 text-xs text-[var(--text-primary)]">
                        <input
                            type="checkbox"
                            className="size-4 rounded border-[var(--border-default)] accent-[var(--accent-primary)]"
                            checked={verified}
                            onChange={(e) => setVerified(e.target.checked)}
                        />
                        <span>
                            {t(
                                'I verified this identity and public key.',
                                'Tôi đã xác minh danh tính và khóa công khai này.',
                            )}
                        </span>
                    </label>

                    {verified && !canTrust(publisher, key, verified) && (
                        <p
                            role="alert"
                            className="flex items-start gap-2 rounded-md border border-[var(--danger-fg)]/30 bg-[var(--danger-bg)] px-3 py-2 text-xs text-[var(--danger-fg)]"
                        >
                            <ShieldAlert className="mt-0.5 size-3.5 shrink-0" />
                            <span>
                                {t(
                                    'Check the ID and public key. The ID must start with a letter, use at most 64 characters and have no repeated or trailing hyphens.',
                                    'Kiểm tra ID và khóa công khai. ID bắt đầu bằng chữ, tối đa 64 ký tự, không có gạch nối liền nhau hoặc ở cuối.',
                                )}
                            </span>
                        </p>
                    )}

                    <div className="flex justify-end">
                        <Button
                            type="button"
                            size="sm"
                            disabled={!canTrust(publisher, key, verified)}
                            onClick={() =>
                                askConfirm({
                                    title: t('Trust this publisher key?', 'Tin cậy khóa nhà phát hành này?'),
                                    description: t(
                                        'Packages signed with this Ed25519 public key will be eligible for review under this publisher identity.',
                                        'Các gói được ký bằng khóa công khai Ed25519 này sẽ đủ điều kiện duyệt dưới danh tính nhà phát hành này.',
                                    ),
                                    detail: `${publisher}\n${key}`,
                                    confirmLabel: t('Trust key', 'Tin cậy khóa'),
                                    onConfirm: () =>
                                        send(
                                            () => ({ action: 'trust', publisher, public_key: key, verified }),
                                            () => {
                                                setPublisher('');
                                                setKey('');
                                                setVerified(false);
                                            },
                                        ),
                                })
                            }
                        >
                            {t('Trust key', 'Tin cậy khóa')}
                        </Button>
                    </div>
                </div>
            </div>
        </details>
    );
}

function stateBadgeVariant(
    state: PackageEntry['state'],
    supported: boolean,
    runnable: boolean,
): 'warning' | 'primary' | 'success' | 'danger' | 'default' {
    if (state === 'rejected' || state === 'revoked') return 'danger';
    if (state === 'pending') return 'warning';
    if (!supported) return 'warning';
    if (state === 'approved') return runnable ? 'success' : 'warning';
    return runnable ? 'primary' : 'default';
}

function Review({
    entry,
    keys,
    vi,
    send,
    askConfirm,
}: {
    entry: PackageEntry;
    keys: SigningKey[];
    vi: boolean;
    send: Send;
    askConfirm: (dialog: ConfirmState) => void;
}) {
    const t = local(vi);
    const { app, version, state, manifest, prior, reason } = entry;
    const runnable = isRunnableScan(entry);
    const supported = packageHttpAvailable(entry);
    const states = {
        pending: t('Pending checks', 'Chờ kiểm tra'),
        scanned: !supported
            ? t('Scanned; outbound approval blocked', 'Đã quét; chưa cho phép duyệt kết nối')
            : runnable
              ? t('Runtime checks complete; review required', 'Đã kiểm tra Component, cần xét duyệt')
              : t('Scanned for workflow testing only', 'Đã quét để thử quy trình'),
        approved: !supported
            ? t('Previously approved; deployment blocked', 'Đã duyệt trước đây; đang chặn triển khai')
            : runnable
              ? t('Approved digest', 'Đã duyệt mã băm')
              : t('Approved for testing only, cannot be deployed', 'Chỉ duyệt mẫu thử, không thể triển khai'),
        rejected: t('Rejected', 'Đã từ chối'),
        revoked: t('Revoked', 'Đã thu hồi'),
    };
    const reasons = new Map([
        [
            'validator_unavailable',
            t(
                'A required check is unavailable. Rescan when it is ready.',
                'Thiếu bộ kiểm tra bắt buộc. Quét lại khi sẵn sàng.',
            ),
        ],
        [
            'http_unsupported',
            t(
                'Outbound HTTP is not supported. Rescan after verification.',
                'Chưa hỗ trợ HTTP gửi ra ngoài. Quét lại sau khi xác minh.',
            ),
        ],
        ['awaiting_review', t('Awaiting review', 'Chờ xét duyệt')],
        [
            'ready_to_deploy',
            t('Ready for deployment checks. Not yet deployed.', 'Sẵn sàng kiểm tra triển khai. Chưa triển khai.'),
        ],
        [
            'deployed',
            t(
                'Deployed. Installation and activation are separate.',
                'Đã triển khai. Cài đặt và bật là các bước riêng.',
            ),
        ],
        ['runtime_unavailable', t('Runtime unavailable', 'Môi trường thực thi chưa sẵn sàng')],
        ['key_revoked', t('Signing key revoked', 'Khóa ký đã bị thu hồi')],
        ['verification_failed', t('Package verification failed', 'Xác minh gói thất bại')],
    ]);
    const { rights, tables, changed } = packageDelta(entry);
    const allowed = decisions(entry, keys);
    const [rejection, setRejection] = useState('');
    const identity = app + '@' + version;
    const digest = 'sha256:' + entry.digest;
    const list = (items: string[]) => items.join(', ') || '—';

    return (
        <section className="min-w-0 overflow-hidden rounded-lg border border-[var(--border-default)] bg-[var(--bg-elevated)] [overflow-wrap:anywhere]">
            {/* Package header */}
            <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border-subtle)] bg-[var(--bg-surface)] px-4 py-3">
                <div className="flex min-w-0 flex-wrap items-center gap-2">
                    <FileArchive className="size-4 shrink-0 text-[var(--accent-fg)]" />
                    <h3 className="text-sm font-semibold text-[var(--text-primary)]">{identity}</h3>
                    <Badge variant={stateBadgeVariant(state, supported, runnable)}>{states[state]}</Badge>
                </div>
                <div className="flex flex-wrap items-center gap-1.5">
                    <Badge variant="outline">{entry.channel}</Badge>
                    <Badge variant="default" className="font-mono text-[11px]">
                        {entry.scanner}
                    </Badge>
                </div>
            </div>

            <div className="space-y-4 p-4 text-xs">
                {/* Reason banner */}
                {reason && (
                    <div
                        className={`flex items-start gap-2 rounded-md border px-3 py-2 text-xs ${
                            state === 'rejected' || state === 'revoked'
                                ? 'border-[var(--danger-fg)]/30 bg-[var(--danger-bg)] text-[var(--danger-fg)]'
                                : state === 'pending' || !supported
                                  ? 'border-[var(--warning-fg)]/25 bg-[var(--warning-bg)] text-[var(--warning-fg)]'
                                  : 'border-[var(--border-subtle)] bg-[var(--bg-surface)] text-[var(--text-secondary)]'
                        }`}
                    >
                        <Info className="mt-0.5 size-3.5 shrink-0" />
                        <p>
                            {t('Reason', 'Lý do')}: {state === 'rejected' ? reason : (reasons.get(reason) ?? reason)}
                        </p>
                    </div>
                )}

                {/* Metadata grid */}
                <dl className="grid gap-x-4 gap-y-2 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-3 sm:grid-cols-2 lg:grid-cols-3">
                    <div>
                        <dt className="text-[11px] font-medium text-[var(--text-muted)]">
                            {t('Publisher', 'Nhà phát hành')}
                        </dt>
                        <dd className="font-medium text-[var(--text-primary)]">{entry.publisher}</dd>
                    </div>
                    <div>
                        <dt className="text-[11px] font-medium text-[var(--text-muted)]">
                            {t('Uploaded by', 'Người tải lên')} / {t('Reviewer', 'Người duyệt')}
                        </dt>
                        <dd className="text-[var(--text-primary)]">
                            #{entry.uploader} · {entry.reviewer === null ? '—' : '#' + entry.reviewer}
                        </dd>
                    </div>
                    <div>
                        <dt className="text-[11px] font-medium text-[var(--text-muted)]">
                            {t('Policy', 'Chính sách')}
                        </dt>
                        <dd className="font-mono text-[var(--text-primary)]">{entry.policy}</dd>
                    </div>
                    <div className="sm:col-span-2 lg:col-span-3">
                        <dt className="text-[11px] font-medium text-[var(--text-muted)]">
                            {t('Public key', 'Khóa công khai')}
                        </dt>
                        <dd className="mt-0.5">
                            <code className="block break-all rounded bg-[var(--bg-subtle)] px-2 py-1 font-mono text-[11px] text-[var(--text-secondary)]">
                                {entry.public_key}
                            </code>
                        </dd>
                    </div>
                    <div className="sm:col-span-2 lg:col-span-3">
                        <dt className="text-[11px] font-medium text-[var(--text-muted)]">
                            {t('Package digest', 'Mã băm gói')}
                        </dt>
                        <dd className="mt-0.5">
                            <code className="block break-all rounded bg-[var(--bg-subtle)] px-2 py-1 font-mono text-[11px] text-[var(--text-secondary)]">
                                {digest}
                            </code>
                        </dd>
                    </div>
                </dl>

                {/* Permissions & Schema Delta */}
                <div className="space-y-2.5 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-3.5">
                    <div className="grid gap-1.5 text-xs text-[var(--text-secondary)]">
                        <p>
                            <span className="font-medium text-[var(--text-primary)]">
                                {t('Requested permissions', 'Quyền yêu cầu')}:{' '}
                            </span>
                            {list(manifest.capabilities)}
                        </p>
                        <div className="flex flex-wrap gap-x-4 gap-y-1">
                            <p className={rights.added.length > 0 ? 'text-[var(--warning-fg)]' : undefined}>
                                {t('Added permissions', 'Quyền thêm')}: {list(rights.added)}
                            </p>
                            <p>
                                {t('Removed permissions', 'Quyền bỏ')}: {list(rights.removed)}
                            </p>
                        </div>
                        <p>
                            <span className="font-medium text-[var(--text-primary)]">
                                {t('UI slot', 'Vị trí giao diện')}:{' '}
                            </span>
                            {prior?.slot ?? '—'} → {manifest.slot ?? '—'}
                        </p>
                    </div>

                    {prior && (
                        <OutboundAccess
                            vi={vi}
                            label={t('Previous', 'Bản trước')}
                            rights={prior.capabilities}
                            rules={prior.outbound}
                        />
                    )}
                    <OutboundAccess
                        vi={vi}
                        label={t('Submitted', 'Bản gửi duyệt')}
                        rights={manifest.capabilities}
                        rules={manifest.outbound}
                        available={supported}
                    />

                    {prior?.database || manifest.database ? (
                        <div className="space-y-1.5 border-t border-[var(--border-subtle)] pt-2.5 text-[var(--text-secondary)]">
                            <p className="flex items-center gap-1.5 font-medium text-[var(--text-primary)]">
                                <Database className="size-3.5 text-[var(--accent-fg)]" />
                                <span>
                                    Database SDK: {prior?.database?.sdk_version ?? '—'} →{' '}
                                    {manifest.database?.sdk_version ?? '—'} · {t('Schema version', 'Phiên bản lược đồ')}
                                    : {prior?.database?.version ?? '—'} → {manifest.database?.version ?? '—'}
                                </span>
                            </p>
                            <p>
                                {t('New tables', 'Bảng thêm')}: {list(tables.added)} · {t('Changed tables', 'Bảng sửa')}
                                : {list(changed)} · {t('Removed tables', 'Bảng bỏ')}: {list(tables.removed)}
                            </p>
                            <details className="rounded-md border border-[var(--border-subtle)] bg-[var(--bg-elevated)] p-2.5">
                                <summary className="cursor-pointer font-medium text-[var(--accent-fg)] hover:underline">
                                    {t('Compare schema and migrations', 'Đối chiếu lược đồ và migration')}
                                </summary>
                                <div className="mt-2.5 grid gap-3 sm:grid-cols-2">
                                    {[prior, manifest].map((m, i) => (
                                        <div key={i === 0 ? 'prior' : 'submitted'} className="min-w-0 space-y-1">
                                            <h4 className="font-semibold text-[var(--text-primary)]">
                                                {i === 0 ? t('Previous', 'Bản trước') : t('Submitted', 'Bản gửi duyệt')}
                                            </h4>
                                            <pre className="max-h-60 overflow-auto rounded border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-2 font-mono text-[11px] break-all whitespace-pre-wrap text-[var(--text-secondary)]">
                                                {m?.database ? JSON.stringify(m.database, null, 2) : '—'}
                                            </pre>
                                        </div>
                                    ))}
                                </div>
                            </details>
                        </div>
                    ) : (
                        <p className="border-t border-[var(--border-subtle)] pt-2 text-[var(--text-muted)]">
                            {t('No database schema', 'Không có lược đồ dữ liệu')}
                        </p>
                    )}
                </div>

                {/* Actions */}
                {(allowed.approve || canDeploy(entry, keys) || allowed.rescan) && (
                    <div className="flex flex-wrap items-center gap-2 pt-1">
                        {allowed.approve && (
                            <Button
                                type="button"
                                size="sm"
                                onClick={() =>
                                    askConfirm({
                                        title: runnable
                                            ? t('Approve Component?', 'Duyệt Component?')
                                            : t('Approve test digest?', 'Duyệt mã băm mẫu?'),
                                        description: runnable
                                            ? t(
                                                  'Approve this exact Component and its requested permissions for deployment review? This does not install or enable the app.',
                                                  'Duyệt đúng Component và quyền yêu cầu để kiểm tra triển khai? Thao tác này không cài đặt hoặc bật app.',
                                              )
                                            : t(
                                                  'Approve this digest only for workflow testing? This empty Component cannot run or be deployed.',
                                                  'Chỉ duyệt mã băm này để thử quy trình? Component rỗng không thể chạy hoặc triển khai.',
                                              ),
                                        detail: `${identity}\n${digest}`,
                                        confirmLabel: runnable
                                            ? t('Approve Component', 'Duyệt Component')
                                            : t('Approve test digest', 'Duyệt mã băm mẫu'),
                                        onConfirm: () => send(() => reviewCommand(entry, keys, 'approve')),
                                    })
                                }
                            >
                                {runnable
                                    ? t('Approve Component', 'Duyệt Component')
                                    : t('Approve test digest', 'Duyệt mã băm mẫu')}
                            </Button>
                        )}
                        {canDeploy(entry, keys) && (
                            <Button
                                type="button"
                                size="sm"
                                onClick={() =>
                                    askConfirm({
                                        title: t('Deploy package?', 'Triển khai gói?'),
                                        description: [
                                            t(
                                                'Deploy this digest and apply pending schema changes?',
                                                'Triển khai mã băm này và áp dụng thay đổi lược đồ còn thiếu?',
                                            ),
                                            t(
                                                'Verify backup and recovery first. This does not enable the app.',
                                                'Xác minh sao lưu và khôi phục trước. Thao tác này không bật app.',
                                            ),
                                        ].join(' '),
                                        detail: `${identity}\n${digest}`,
                                        confirmLabel: t('Deploy', 'Triển khai'),
                                        onConfirm: () => send(() => reviewCommand(entry, keys, 'deploy')),
                                    })
                                }
                            >
                                {t('Deploy', 'Triển khai')}
                            </Button>
                        )}
                        {allowed.rescan && (
                            <Button
                                type="button"
                                size="sm"
                                variant="outline"
                                onClick={() => {
                                    if (state !== 'approved') {
                                        send(() => reviewCommand(entry, keys, 'rescan'));
                                        return;
                                    }
                                    askConfirm({
                                        title: t('Rescan approved package?', 'Quét lại gói đã duyệt?'),
                                        description: t(
                                            'Rescanning may invalidate approval. Continue?',
                                            'Quét lại có thể hủy duyệt. Tiếp tục?',
                                        ),
                                        detail: `${identity}\n${digest}`,
                                        confirmLabel: t('Rescan', 'Quét lại'),
                                        onConfirm: () => send(() => reviewCommand(entry, keys, 'rescan')),
                                    });
                                }}
                            >
                                {t('Rescan', 'Quét lại')}
                            </Button>
                        )}
                    </div>
                )}

                {allowed.reject && (
                    <details className="rounded-md border border-[var(--danger-fg)]/25 bg-[var(--danger-bg)]/40 p-3">
                        <summary className="cursor-pointer font-medium text-[var(--danger-fg)]">
                            {t('Reject this package', 'Từ chối gói này')}
                        </summary>
                        <div className="mt-3 space-y-2.5">
                            <div className="space-y-1">
                                <Label
                                    htmlFor={`reject-reason-${entry.digest}`}
                                    className="text-xs text-[var(--text-secondary)]"
                                >
                                    {t(
                                        'Reason (up to 256 UTF-8 bytes, no secrets)',
                                        'Lý do (tối đa 256 byte UTF-8, không ghi bí mật)',
                                    )}
                                </Label>
                                <Input
                                    id={`reject-reason-${entry.digest}`}
                                    autoComplete="off"
                                    value={rejection}
                                    onChange={(e) => setRejection(e.target.value)}
                                />
                            </div>
                            <Button
                                type="button"
                                size="sm"
                                variant="destructive"
                                disabled={!validReason(rejection)}
                                onClick={() =>
                                    askConfirm({
                                        title: t(
                                            'Reject this version permanently?',
                                            'Từ chối vĩnh viễn phiên bản này?',
                                        ),
                                        description: t(
                                            'This package digest will be permanently marked as rejected.',
                                            'Mã băm của gói này sẽ bị đánh dấu từ chối vĩnh viễn.',
                                        ),
                                        detail: `${identity}\n${digest}`,
                                        confirmLabel: t('Confirm rejection', 'Xác nhận từ chối'),
                                        destructive: true,
                                        onConfirm: () => send(() => reviewCommand(entry, keys, 'reject', rejection)),
                                    })
                                }
                            >
                                {t('Confirm rejection', 'Xác nhận từ chối')}
                            </Button>
                        </div>
                    </details>
                )}
            </div>
        </section>
    );
}

export function SystemPackages({ index, vi }: { index: PackageIndex; vi: boolean }) {
    const t = local(vi);
    const [file, setFile] = useState<File | null>(null);
    const input = useRef<HTMLInputElement>(null);
    const [status, setStatus] = useState<'idle' | 'sending' | 'saved' | 'failed' | 'stale'>('idle');
    const [confirmDialog, setConfirmDialog] = useState<ConfirmState | null>(null);
    const busy = status === 'sending';

    async function submit(prepare: Prepare, clear?: () => void) {
        if (busy || status === 'stale') return;
        setStatus('sending');
        try {
            await sendAppCommand('/admin/system-apps/packages', await prepare());
            clear?.();
            router.reload({
                onSuccess: () => setStatus('saved'),
                onFinish: () => setStatus((s) => (s === 'sending' ? 'stale' : s)),
            });
        } catch {
            setStatus('failed');
        }
    }
    const send: Send = (prepare, clear) => void submit(prepare, clear);

    return (
        <>
            <Card>
                <CardHeader>
                    <div className="flex flex-wrap items-center justify-between gap-2">
                        <CardTitle className="flex items-center gap-2 text-base">
                            <Package className="size-4 text-[var(--accent-fg)]" />
                            <span>{t('Private packages', 'Gói riêng tư')}</span>
                        </CardTitle>
                        <Badge variant="default">
                            {index.entries.length} {t('packages', 'gói')}
                        </Badge>
                    </div>
                    <CardDescription>
                        {t(
                            'Manage trusted publisher keys, upload signed .cpk archives, and review package permissions before deployment.',
                            'Quản lý khóa nhà phát hành tin cậy, tải lên gói .cpk đã ký và xét duyệt quyền trước khi triển khai.',
                        )}
                    </CardDescription>
                </CardHeader>

                <CardContent>
                    <fieldset disabled={busy || status === 'stale'} className="m-0 min-w-0 space-y-5 border-0 p-0">
                        <div className="flex items-start gap-2.5 rounded-md border border-[var(--border-default)] bg-[var(--bg-subtle)] px-3.5 py-2.5 text-xs leading-relaxed text-[var(--text-secondary)]">
                            <Info className="mt-0.5 size-4 shrink-0 text-[var(--text-muted)]" />
                            <p>
                                {t(
                                    'Only an empty Component may use the workflow-test approval. It has no runnable entry point and cannot be deployed or installed. A runnable package must be scanned and approved again with the runtime validator.',
                                    'Chỉ duyệt Component rỗng theo quy trình mẫu thử. Mẫu này không có điểm vào thực thi, không thể triển khai hoặc cài đặt. Gói chạy được phải được quét và duyệt lại bằng bộ kiểm tra của môi trường thực thi.',
                                )}
                            </p>
                        </div>

                        <PublisherKeys keys={index.keys} vi={vi} send={send} askConfirm={setConfirmDialog} />

                        {/* Signed .cpk upload panel */}
                        <div className="space-y-3 rounded-lg border border-dashed border-[var(--border-default)] bg-[var(--bg-surface)] p-4">
                            <div className="flex flex-wrap items-end justify-between gap-3">
                                <div className="min-w-0 flex-1 space-y-1.5">
                                    <Label
                                        htmlFor="cpk-upload-input"
                                        className="flex items-center gap-1.5 text-xs font-medium text-[var(--text-primary)]"
                                    >
                                        <Upload className="size-3.5 text-[var(--accent-fg)]" />
                                        <span>
                                            {t('Signed .cpk file (4 MiB maximum)', 'Tệp .cpk đã ký (tối đa 4 MiB)')}
                                        </span>
                                    </Label>
                                    <Input
                                        id="cpk-upload-input"
                                        ref={input}
                                        type="file"
                                        accept=".cpk"
                                        className="cursor-pointer bg-[var(--bg-elevated)] text-xs file:mr-3 file:rounded file:border-0 file:bg-[var(--bg-subtle)] file:px-2.5 file:py-1 file:text-xs file:font-medium file:text-[var(--text-primary)]"
                                        onChange={(e) => setFile(e.target.files?.[0] ?? null)}
                                    />
                                </div>
                                <Button
                                    type="button"
                                    size="sm"
                                    disabled={!file || !validUpload(file)}
                                    onClick={() => {
                                        if (file)
                                            send(
                                                () => uploadCommand(file),
                                                () => {
                                                    setFile(null);
                                                    if (input.current) input.current.value = '';
                                                },
                                            );
                                    }}
                                >
                                    {t('Upload for review', 'Tải lên để duyệt')}
                                </Button>
                            </div>
                            {file && !validUpload(file) && (
                                <p
                                    role="alert"
                                    className="flex items-center gap-2 rounded-md border border-[var(--danger-fg)]/30 bg-[var(--danger-bg)] px-3 py-2 text-xs text-[var(--danger-fg)]"
                                >
                                    <AlertTriangle className="size-3.5 shrink-0" />
                                    <span>
                                        {t(
                                            'Choose a nonempty .cpk up to 4 MiB.',
                                            'Chọn tệp .cpk không rỗng, tối đa 4 MiB.',
                                        )}
                                    </span>
                                </p>
                            )}
                        </div>

                        {/* Live status & error banners */}
                        <div role="status" aria-live="polite">
                            {busy && (
                                <p className="rounded-md border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3.5 py-2 text-xs text-[var(--text-secondary)]">
                                    {t('Processing…', 'Đang xử lý…')}
                                </p>
                            )}
                            {status === 'saved' && (
                                <p className="flex items-center gap-2 rounded-md border border-[var(--status-done-fg)]/25 bg-[var(--status-done-bg)] px-3.5 py-2 text-xs text-[var(--status-done-fg)]">
                                    <CheckCircle2 className="size-4 shrink-0" />
                                    <span>{t('Package list refreshed.', 'Đã cập nhật danh sách gói.')}</span>
                                </p>
                            )}
                        </div>
                        {status === 'failed' && (
                            <p
                                role="alert"
                                className="flex items-start gap-2 rounded-md border border-[var(--danger-fg)]/30 bg-[var(--danger-bg)] px-3.5 py-2.5 text-xs text-[var(--danger-fg)]"
                            >
                                <ShieldAlert className="mt-0.5 size-4 shrink-0" />
                                <span>
                                    {t(
                                        'Action not confirmed. Reload and check permissions, signature, schema and digest before retrying.',
                                        'Chưa xác nhận thao tác. Tải lại và kiểm tra quyền, chữ ký, lược đồ và mã băm trước khi thử lại.',
                                    )}
                                </span>
                            </p>
                        )}
                        {status === 'stale' && (
                            <p
                                role="alert"
                                className="flex items-start gap-2 rounded-md border border-[var(--warning-fg)]/25 bg-[var(--warning-bg)] px-3.5 py-2.5 text-xs text-[var(--warning-fg)]"
                            >
                                <AlertTriangle className="mt-0.5 size-4 shrink-0" />
                                <span>
                                    {t(
                                        'Saved. Reload this page to see the current state.',
                                        'Đã lưu. Tải lại trang để xem trạng thái hiện tại.',
                                    )}
                                </span>
                            </p>
                        )}

                        {/* Submitted packages */}
                        {index.entries.length === 0 ? (
                            <div className="rounded-lg border border-dashed border-[var(--border-default)] bg-[var(--bg-surface)] px-4 py-8 text-center">
                                <Package className="mx-auto mb-2 size-6 text-[var(--text-muted)]" />
                                <p className="text-sm text-[var(--text-muted)]">
                                    {t('No packages submitted.', 'Chưa có gói gửi duyệt.')}
                                </p>
                            </div>
                        ) : (
                            <div className="space-y-3">
                                {index.entries.map((entry) => (
                                    <Review
                                        key={entry.digest + ':' + entry.state}
                                        entry={entry}
                                        keys={index.keys}
                                        vi={vi}
                                        send={send}
                                        askConfirm={setConfirmDialog}
                                    />
                                ))}
                            </div>
                        )}
                    </fieldset>
                </CardContent>
            </Card>

            <ConfirmActionDialog dialog={confirmDialog} onClose={() => setConfirmDialog(null)} vi={vi} />
        </>
    );
}
