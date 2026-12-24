import { router } from '@inertiajs/react';
import {
    AlertTriangle,
    CheckCircle2,
    FileArchive,
    Info,
    KeyRound,
    Plus,
    ShieldAlert,
    ShieldCheck,
    Upload,
} from 'lucide-react';
import { useState } from 'react';
import {
    SettingsBody,
    SettingsCard,
    SettingsEmpty,
    SettingsField,
    SettingsNote,
    SettingsRow,
    SettingsRows,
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
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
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
                    <pre className="max-h-32 overflow-auto rounded-md bg-[var(--bg-subtle)] p-2.5 font-mono text-xs break-all whitespace-pre-wrap text-[var(--text-secondary)]">
                        {dialog.detail}
                    </pre>
                )}
                <AlertDialogFooter>
                    <AlertDialogCancel>{t('Cancel', 'Hủy')}</AlertDialogCancel>
                    <AlertDialogAction
                        variant={dialog?.destructive ? 'destructive' : 'default'}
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

export function PublisherKeyForm({
    vi,
    send,
    askConfirm,
    onDone,
}: {
    vi: boolean;
    send: Send;
    askConfirm: (dialog: ConfirmState) => void;
    onDone: () => void;
}) {
    const t = local(vi);
    const [publisher, setPublisher] = useState('');
    const [key, setKey] = useState('');
    const [verified, setVerified] = useState(false);

    return (
        <div className="space-y-4">
            <SettingsNote icon={ShieldCheck}>
                {t(
                    'Verify the publisher and key independently. Never enter a private key.',
                    'Xác minh riêng nhà phát hành và khóa. Không nhập khóa bí mật.',
                )}
            </SettingsNote>
            <SettingsField
                id="publisher-id-input"
                label={t(
                    'Publisher ID (lowercase letters, digits, hyphens)',
                    'ID nhà phát hành (chữ thường, số, gạch nối)',
                )}
            >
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
            </SettingsField>
            <SettingsField
                id="publisher-key-input"
                label={t(
                    'Ed25519 public key (64 lowercase hex digits)',
                    'Khóa công khai Ed25519 (64 ký tự hex viết thường)',
                )}
            >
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
            </SettingsField>

            <label className="flex cursor-pointer items-center gap-2 py-1 text-xs text-[var(--text-primary)]">
                <input
                    type="checkbox"
                    className="size-4 shrink-0 rounded border-[var(--border-default)] accent-[var(--accent-primary)]"
                    checked={verified}
                    onChange={(e) => setVerified(e.target.checked)}
                />
                <span>
                    {t('I verified this identity and public key.', 'Tôi đã xác minh danh tính và khóa công khai này.')}
                </span>
            </label>

            {verified && !canTrust(publisher, key, verified) && (
                <SettingsNote icon={ShieldAlert} tone="danger" role="alert">
                    {t(
                        'Check the ID and public key. The ID must start with a letter, use at most 64 characters and have no repeated or trailing hyphens.',
                        'Kiểm tra ID và khóa công khai. ID bắt đầu bằng chữ, tối đa 64 ký tự, không có gạch nối liền nhau hoặc ở cuối.',
                    )}
                </SettingsNote>
            )}

            <div className="flex justify-end">
                <Button
                    type="button"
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
                                send(() => ({ action: 'trust', publisher, public_key: key, verified }), onDone),
                        })
                    }
                >
                    {t('Trust key', 'Tin cậy khóa')}
                </Button>
            </div>
        </div>
    );
}

function PackageUploadForm({ vi, send, onDone }: { vi: boolean; send: Send; onDone: () => void }) {
    const t = local(vi);
    const [file, setFile] = useState<File | null>(null);

    return (
        <div className="space-y-4">
            <SettingsField
                id="cpk-upload-input"
                label={t('Signed .cpk file (4 MiB maximum)', 'Tệp .cpk đã ký (tối đa 4 MiB)')}
                error={
                    file && !validUpload(file)
                        ? t('Choose a nonempty .cpk up to 4 MiB.', 'Chọn tệp .cpk không rỗng, tối đa 4 MiB.')
                        : undefined
                }
            >
                <Input
                    id="cpk-upload-input"
                    type="file"
                    accept=".cpk"
                    className="cursor-pointer text-xs file:mr-3 file:rounded file:border-0 file:bg-[var(--bg-subtle)] file:px-2.5 file:py-1 file:text-xs file:font-medium file:text-[var(--text-primary)]"
                    onChange={(e) => setFile(e.target.files?.[0] ?? null)}
                />
            </SettingsField>
            <div className="flex justify-end">
                <Button
                    type="button"
                    disabled={!file || !validUpload(file)}
                    onClick={() => {
                        if (file) send(() => uploadCommand(file), onDone);
                    }}
                >
                    {t('Upload for review', 'Tải lên để duyệt')}
                </Button>
            </div>
        </div>
    );
}

function PublisherKeys({
    keys,
    vi,
    send,
    askConfirm,
    onAdd,
}: {
    keys: SigningKey[];
    vi: boolean;
    send: Send;
    askConfirm: (dialog: ConfirmState) => void;
    onAdd: () => void;
}) {
    const t = local(vi);

    return (
        <SettingsCard
            title={t('Publisher keys', 'Khóa nhà phát hành')}
            count={keys.length}
            description={t(
                'Only packages signed with a trusted key can be reviewed.',
                'Chỉ gói được ký bằng khóa tin cậy mới được xét duyệt.',
            )}
            action={
                <Button type="button" size="sm" variant="outline" onClick={onAdd}>
                    <Plus className="size-4" />
                    {t('Add key', 'Thêm khóa')}
                </Button>
            }
        >
            {keys.length === 0 ? (
                <SettingsEmpty>{t('No publisher keys yet.', 'Chưa có khóa nhà phát hành.')}</SettingsEmpty>
            ) : (
                <SettingsRows>
                    {keys.map((k) => (
                        <SettingsRow
                            key={k.public_key}
                            icon={KeyRound}
                            title={k.publisher}
                            meta={k.revoked && <Badge variant="danger">{t('Revoked', 'Đã thu hồi')}</Badge>}
                            description={<code className="font-mono text-[11px] break-all">{k.public_key}</code>}
                            inactive={k.revoked}
                            actions={
                                !k.revoked && (
                                    <Button
                                        type="button"
                                        size="sm"
                                        variant="ghost"
                                        className="hover:text-[var(--danger-fg)]"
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
                                )
                            }
                        />
                    ))}
                </SettingsRows>
            )}
        </SettingsCard>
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
        <SettingsRow
            icon={FileArchive}
            title={identity}
            meta={<Badge variant={stateBadgeVariant(state, supported, runnable)}>{states[state]}</Badge>}
            className="hover:bg-transparent"
        >
            <div className="mt-3 space-y-4 text-xs text-[var(--text-secondary)] wrap-anywhere">
                {reason && (
                    <SettingsNote
                        icon={Info}
                        tone={
                            state === 'rejected' || state === 'revoked'
                                ? 'danger'
                                : state === 'pending' || !supported
                                  ? 'warning'
                                  : 'neutral'
                        }
                    >
                        {t('Reason', 'Lý do')}: {state === 'rejected' ? reason : (reasons.get(reason) ?? reason)}
                    </SettingsNote>
                )}

                <dl className="grid gap-x-4 gap-y-3 sm:grid-cols-2 lg:grid-cols-4">
                    <div>
                        <dt className="text-[var(--text-muted)]">{t('Publisher', 'Nhà phát hành')}</dt>
                        <dd className="mt-0.5 text-[var(--text-primary)]">{entry.publisher}</dd>
                    </div>
                    <div>
                        <dt className="text-[var(--text-muted)]">
                            {t('Uploaded by', 'Người tải lên')} / {t('Reviewer', 'Người duyệt')}
                        </dt>
                        <dd className="mt-0.5 text-[var(--text-primary)]">
                            #{entry.uploader} · {entry.reviewer === null ? '—' : '#' + entry.reviewer}
                        </dd>
                    </div>
                    <div>
                        <dt className="text-[var(--text-muted)]">{t('Policy', 'Chính sách')}</dt>
                        <dd className="mt-0.5 text-[var(--text-primary)]">
                            <code className="font-mono text-[11px] break-all">{entry.policy}</code>
                        </dd>
                    </div>
                    <div>
                        <dt className="text-[var(--text-muted)]">{t('Scanner', 'Bộ quét')}</dt>
                        <dd className="mt-0.5 text-[var(--text-primary)]">
                            <code className="font-mono text-[11px] break-all">{entry.scanner}</code>
                        </dd>
                    </div>
                    <div className="sm:col-span-2 lg:col-span-4">
                        <dt className="text-[var(--text-muted)]">{t('Public key', 'Khóa công khai')}</dt>
                        <dd className="mt-0.5 text-[var(--text-primary)]">
                            <code className="font-mono text-[11px] break-all">{entry.public_key}</code>
                        </dd>
                    </div>
                    <div className="sm:col-span-2 lg:col-span-4">
                        <dt className="text-[var(--text-muted)]">{t('Package digest', 'Mã băm gói')}</dt>
                        <dd className="mt-0.5 text-[var(--text-primary)]">
                            <code className="font-mono text-[11px] break-all">{digest}</code>
                        </dd>
                    </div>
                    <div className="sm:col-span-2 lg:col-span-4">
                        <dt className="text-[var(--text-muted)]">{t('Requested permissions', 'Quyền yêu cầu')}</dt>
                        <dd className="mt-0.5 text-[var(--text-primary)]">
                            {list(manifest.capabilities)}
                            <span className="mt-1 flex flex-wrap gap-x-4 gap-y-1 text-[var(--text-secondary)]">
                                <span className={rights.added.length > 0 ? 'text-[var(--warning-fg)]' : undefined}>
                                    {t('Added permissions', 'Quyền thêm')}: {list(rights.added)}
                                </span>
                                <span>
                                    {t('Removed permissions', 'Quyền bỏ')}: {list(rights.removed)}
                                </span>
                            </span>
                        </dd>
                    </div>
                    <div>
                        <dt className="text-[var(--text-muted)]">{t('UI slot', 'Vị trí giao diện')}</dt>
                        <dd className="mt-0.5 text-[var(--text-primary)]">
                            {prior?.slot ?? '—'} → {manifest.slot ?? '—'}
                        </dd>
                    </div>
                    <div className="lg:col-span-3">
                        <dt className="text-[var(--text-muted)]">{t('Database', 'Cơ sở dữ liệu')}</dt>
                        <dd className="mt-0.5 text-[var(--text-primary)]">
                            {prior?.database || manifest.database ? (
                                <>
                                    SDK {prior?.database?.sdk_version ?? '—'} → {manifest.database?.sdk_version ?? '—'}{' '}
                                    · {t('Schema version', 'Phiên bản lược đồ')} {prior?.database?.version ?? '—'} →{' '}
                                    {manifest.database?.version ?? '—'}
                                    <span className="mt-1 flex flex-wrap gap-x-4 gap-y-1 text-[var(--text-secondary)]">
                                        <span>
                                            {t('New tables', 'Bảng thêm')}: {list(tables.added)}
                                        </span>
                                        <span>
                                            {t('Changed tables', 'Bảng sửa')}: {list(changed)}
                                        </span>
                                        <span>
                                            {t('Removed tables', 'Bảng bỏ')}: {list(tables.removed)}
                                        </span>
                                    </span>
                                </>
                            ) : (
                                t('No database schema', 'Không có lược đồ dữ liệu')
                            )}
                        </dd>
                    </div>
                </dl>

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

                {(prior?.database || manifest.database) && (
                    <details>
                        <summary className="cursor-pointer py-1 font-medium text-[var(--accent-fg)] hover:underline">
                            {t('Compare schema and migrations', 'Đối chiếu lược đồ và migration')}
                        </summary>
                        <div className="mt-2 grid gap-3 sm:grid-cols-2">
                            {[prior, manifest].map((m, i) => (
                                <div key={i === 0 ? 'prior' : 'submitted'} className="min-w-0 space-y-1">
                                    <h4 className="font-semibold text-[var(--text-primary)]">
                                        {i === 0 ? t('Previous', 'Bản trước') : t('Submitted', 'Bản gửi duyệt')}
                                    </h4>
                                    <pre className="max-h-60 overflow-auto rounded-md bg-[var(--bg-subtle)] p-2 font-mono text-[11px] break-all whitespace-pre-wrap">
                                        {m?.database ? JSON.stringify(m.database, null, 2) : '—'}
                                    </pre>
                                </div>
                            ))}
                        </div>
                    </details>
                )}

                {(allowed.approve || canDeploy(entry, keys) || allowed.rescan) && (
                    <div className="flex flex-wrap items-center gap-2">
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
                    <details>
                        <summary className="cursor-pointer py-1 font-medium text-[var(--danger-fg)]">
                            {t('Reject this package', 'Từ chối gói này')}
                        </summary>
                        <div className="mt-2 max-w-lg space-y-3">
                            <SettingsField
                                id={`reject-reason-${entry.digest}`}
                                label={t(
                                    'Reason (up to 256 UTF-8 bytes, no secrets)',
                                    'Lý do (tối đa 256 byte UTF-8, không ghi bí mật)',
                                )}
                            >
                                <Input
                                    id={`reject-reason-${entry.digest}`}
                                    autoComplete="off"
                                    value={rejection}
                                    onChange={(e) => setRejection(e.target.value)}
                                />
                            </SettingsField>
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
        </SettingsRow>
    );
}

export function SystemPackages({ index, vi }: { index: PackageIndex; vi: boolean }) {
    const t = local(vi);
    const [adding, setAdding] = useState<'key' | 'package' | null>(null);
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

    const locked = busy || status === 'stale';
    const failure = status === 'failed' && (
        <SettingsNote icon={ShieldAlert} tone="danger" role="alert">
            {t(
                'Action not confirmed. Reload and check permissions, signature, schema and digest before retrying.',
                'Chưa xác nhận thao tác. Tải lại và kiểm tra quyền, chữ ký, lược đồ và mã băm trước khi thử lại.',
            )}
        </SettingsNote>
    );

    function openForm(form: 'key' | 'package') {
        setStatus((current) => (current === 'failed' ? 'idle' : current));
        setAdding(form);
    }

    return (
        <>
            <fieldset disabled={locked} className="min-w-0 space-y-6 border-0 p-0">
                <SettingsCard
                    title={t('Private packages', 'Gói riêng tư')}
                    count={index.entries.length}
                    description={t(
                        'Review the permissions and schema of each signed package before deploying it.',
                        'Xét duyệt quyền và lược đồ của từng gói đã ký trước khi triển khai.',
                    )}
                    action={
                        <Button type="button" size="sm" onClick={() => openForm('package')}>
                            <Upload className="size-3.5" />
                            {t('Upload for review', 'Tải lên để duyệt')}
                        </Button>
                    }
                >
                    <div role="status" aria-live="polite">
                        {busy && (
                            <SettingsBody>
                                <SettingsNote>{t('Processing…', 'Đang xử lý…')}</SettingsNote>
                            </SettingsBody>
                        )}
                        {status === 'saved' && (
                            <SettingsBody>
                                <SettingsNote icon={CheckCircle2} tone="success">
                                    {t('Package list refreshed.', 'Đã cập nhật danh sách gói.')}
                                </SettingsNote>
                            </SettingsBody>
                        )}
                    </div>
                    {failure && adding === null && <SettingsBody>{failure}</SettingsBody>}
                    {status === 'stale' && (
                        <SettingsBody>
                            <SettingsNote icon={AlertTriangle} tone="warning" role="alert">
                                {t(
                                    'Saved. Reload this page to see the current state.',
                                    'Đã lưu. Tải lại trang để xem trạng thái hiện tại.',
                                )}
                            </SettingsNote>
                        </SettingsBody>
                    )}
                    {index.entries.some((entry) => !isRunnableScan(entry)) && (
                        <SettingsBody>
                            <SettingsNote icon={Info}>
                                {t(
                                    'Only an empty Component may use the workflow-test approval. It has no runnable entry point and cannot be deployed or installed. A runnable package must be scanned and approved again with the runtime validator.',
                                    'Chỉ duyệt Component rỗng theo quy trình mẫu thử. Mẫu này không có điểm vào thực thi, không thể triển khai hoặc cài đặt. Gói chạy được phải được quét và duyệt lại bằng bộ kiểm tra của môi trường thực thi.',
                                )}
                            </SettingsNote>
                        </SettingsBody>
                    )}
                    {index.entries.length === 0 ? (
                        <SettingsEmpty>{t('No packages submitted.', 'Chưa có gói gửi duyệt.')}</SettingsEmpty>
                    ) : (
                        <SettingsRows>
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
                        </SettingsRows>
                    )}
                </SettingsCard>

                <PublisherKeys
                    keys={index.keys}
                    vi={vi}
                    send={send}
                    askConfirm={setConfirmDialog}
                    onAdd={() => openForm('key')}
                />
            </fieldset>

            {adding && (
                <Dialog open onOpenChange={(open) => !open && setAdding(null)}>
                    <DialogContent
                        header={
                            <DialogHeader>
                                <DialogTitle>
                                    {adding === 'key'
                                        ? t('Add publisher key', 'Thêm khóa nhà phát hành')
                                        : t('Upload a package', 'Tải gói lên')}
                                </DialogTitle>
                                <DialogDescription>
                                    {adding === 'key'
                                        ? t(
                                              'Packages signed with this key can then be reviewed.',
                                              'Gói được ký bằng khóa này sẽ được phép xét duyệt.',
                                          )
                                        : t(
                                              'The package is scanned first. Nothing is deployed or installed.',
                                              'Gói sẽ được quét trước. Chưa triển khai hoặc cài đặt gì.',
                                          )}
                                </DialogDescription>
                            </DialogHeader>
                        }
                    >
                        {/* The dialog is outside the page's own fieldset, so it needs the same lock. */}
                        <fieldset disabled={locked} className="m-0 min-w-0 space-y-4 border-0 p-0">
                            {failure}
                            {adding === 'key' ? (
                                <PublisherKeyForm
                                    vi={vi}
                                    send={send}
                                    askConfirm={setConfirmDialog}
                                    onDone={() => setAdding(null)}
                                />
                            ) : (
                                <PackageUploadForm vi={vi} send={send} onDone={() => setAdding(null)} />
                            )}
                        </fieldset>
                    </DialogContent>
                </Dialog>
            )}

            <ConfirmActionDialog dialog={confirmDialog} onClose={() => setConfirmDialog(null)} vi={vi} />
        </>
    );
}
