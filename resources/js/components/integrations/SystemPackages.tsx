import { router } from '@inertiajs/react';
import { useRef, useState } from 'react';
import { OutboundAccess } from './OutboundAccess';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { local, sendAppCommand } from '@/lib/managedApps';
import {
    canTrust,
    canDeploy,
    isRunnableScan,
    decisions,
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

type Prepare = () => Record<string, unknown> | Promise<Record<string, unknown>>;
type Send = (prepare: Prepare, clear?: () => void) => void;

function PublisherKeys({ keys, vi, send }: { keys: SigningKey[]; vi: boolean; send: Send }) {
    const t = local(vi);
    const [publisher, setPublisher] = useState('');
    const [key, setKey] = useState('');
    const [verified, setVerified] = useState(false);
    return (
        <details className="space-y-3 rounded border p-3" open={keys.length === 0}>
            <summary className="cursor-pointer font-semibold">
                {t('Publisher keys', 'Khóa nhà phát hành')} ({keys.length})
            </summary>
            {keys.map((k) => (
                <div key={k.public_key} className="space-y-1 border-t pt-2">
                    <strong>{k.publisher}</strong>
                    <code className="block break-all text-xs">{k.public_key}</code>
                    {k.revoked ? (
                        t('Revoked', 'Đã thu hồi')
                    ) : (
                        <Button
                            type="button"
                            size="sm"
                            variant="outline"
                            onClick={() => {
                                if (
                                    window.confirm(
                                        t(
                                            'Revoke this key and invalidate its packages?',
                                            'Thu hồi khóa và vô hiệu hóa các gói đã ký bằng khóa này?',
                                        ) +
                                            '\n' +
                                            k.publisher +
                                            '\n' +
                                            k.public_key,
                                    )
                                ) {
                                    send(() => ({ action: 'revoke', public_key: k.public_key }));
                                }
                            }}
                        >
                            {t('Revoke key', 'Thu hồi khóa')}
                        </Button>
                    )}
                </div>
            ))}
            <p>
                {t(
                    'Verify the publisher and key independently. Never enter a private key.',
                    'Xác minh riêng nhà phát hành và khóa. Không nhập khóa bí mật.',
                )}
            </p>
            <label className="block">
                {t('Publisher ID (lowercase letters, digits, hyphens)', 'ID nhà phát hành (chữ thường, số, gạch nối)')}
                <Input
                    autoComplete="off"
                    spellCheck={false}
                    value={publisher}
                    onChange={(e) => {
                        setPublisher(e.target.value);
                        setVerified(false);
                    }}
                />
            </label>
            <label className="block">
                {t('Ed25519 public key (64 lowercase hex digits)', 'Khóa công khai Ed25519 (64 ký tự hex viết thường)')}
                <Input
                    className="font-mono"
                    autoComplete="off"
                    spellCheck={false}
                    value={key}
                    onChange={(e) => {
                        setKey(e.target.value);
                        setVerified(false);
                    }}
                />
            </label>
            <label className="block">
                <input type="checkbox" checked={verified} onChange={(e) => setVerified(e.target.checked)} />{' '}
                {t('I verified this identity and public key.', 'Tôi đã xác minh danh tính và khóa công khai này.')}
            </label>
            {verified && !canTrust(publisher, key, verified) && (
                <p role="alert">
                    {t(
                        'Check the ID and public key. The ID must start with a letter, use at most 64 characters and have no repeated or trailing hyphens.',
                        'Kiểm tra ID và khóa công khai. ID bắt đầu bằng chữ, tối đa 64 ký tự, không có gạch nối liền nhau hoặc ở cuối.',
                    )}
                </p>
            )}
            <Button
                type="button"
                size="sm"
                disabled={!canTrust(publisher, key, verified)}
                onClick={() => {
                    if (
                        window.confirm(
                            t('Trust this publisher key?', 'Tin cậy khóa nhà phát hành này?') +
                                '\n' +
                                publisher +
                                '\n' +
                                key,
                        )
                    ) {
                        send(
                            () => ({ action: 'trust', publisher, public_key: key, verified }),
                            () => {
                                setPublisher('');
                                setKey('');
                                setVerified(false);
                            },
                        );
                    }
                }}
            >
                {t('Trust key', 'Tin cậy khóa')}
            </Button>
        </details>
    );
}

function Review({ entry, keys, vi, send }: { entry: PackageEntry; keys: SigningKey[]; vi: boolean; send: Send }) {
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
        <section className="min-w-0 space-y-2 rounded border p-3 [overflow-wrap:anywhere]">
            <h3 className="font-semibold">
                {identity} · {states[state]}
            </h3>
            {reason && (
                <p>
                    {t('Reason', 'Lý do')}: {state === 'rejected' ? reason : (reasons.get(reason) ?? reason)}
                </p>
            )}
            <p>
                {t('Publisher', 'Nhà phát hành')}: {entry.publisher} · {t('Uploaded by', 'Người tải lên')} #
                {entry.uploader}
                {' · '}
                {t('Reviewer', 'Người duyệt')}: {entry.reviewer === null ? '—' : '#' + entry.reviewer}
            </p>
            <p>
                {t('Channel', 'Kênh')}: {entry.channel} · {t('Scanner', 'Bộ quét')}: {entry.scanner}
                {' · '}
                {t('Policy', 'Chính sách')}: {entry.policy}
            </p>
            <p>
                {t('Public key', 'Khóa công khai')}: <code className="break-all text-xs">{entry.public_key}</code>
            </p>
            <code className="block break-all text-xs">{digest}</code>
            <div className="space-y-1 border-t pt-2">
                <p>
                    {t('Requested permissions', 'Quyền yêu cầu')}: {list(manifest.capabilities)}
                </p>
                <p>
                    {t('Added permissions', 'Quyền thêm')}: {list(rights.added)}
                </p>
                <p>
                    {t('Removed permissions', 'Quyền bỏ')}: {list(rights.removed)}
                </p>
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
                <p>
                    {t('UI slot', 'Vị trí giao diện')}: {prior?.slot ?? '—'} → {manifest.slot ?? '—'}
                </p>
                {prior?.database || manifest.database ? (
                    <>
                        <p>
                            Database SDK: {prior?.database?.sdk_version ?? '—'} →{' '}
                            {manifest.database?.sdk_version ?? '—'}
                            {' · '}
                            {t('Schema version', 'Phiên bản lược đồ')}: {prior?.database?.version ?? '—'} →{' '}
                            {manifest.database?.version ?? '—'}
                        </p>
                        <p>
                            {t('New tables', 'Bảng thêm')}: {list(tables.added)} · {t('Changed tables', 'Bảng sửa')}:{' '}
                            {list(changed)} · {t('Removed tables', 'Bảng bỏ')}: {list(tables.removed)}
                        </p>
                        <details>
                            <summary className="cursor-pointer underline">
                                {t('Compare schema and migrations', 'Đối chiếu lược đồ và migration')}
                            </summary>
                            <div className="grid gap-3 sm:grid-cols-2">
                                {[prior, manifest].map((m, i) => (
                                    <div key={i === 0 ? 'prior' : 'submitted'} className="min-w-0">
                                        <h4 className="font-semibold">
                                            {i === 0 ? t('Previous', 'Bản trước') : t('Submitted', 'Bản gửi duyệt')}
                                        </h4>
                                        <pre className="whitespace-pre-wrap break-all text-xs">
                                            {m?.database ? JSON.stringify(m.database, null, 2) : '—'}
                                        </pre>
                                    </div>
                                ))}
                            </div>
                        </details>
                    </>
                ) : (
                    <p>{t('No database schema', 'Không có lược đồ dữ liệu')}</p>
                )}
            </div>
            <div className="flex flex-wrap gap-2">
                {allowed.approve && (
                    <Button
                        type="button"
                        size="sm"
                        onClick={() => {
                            if (
                                window.confirm(
                                    (runnable
                                        ? t(
                                              'Approve this exact Component and its requested permissions for deployment review? This does not install or enable the app.',
                                              'Duyệt đúng Component và quyền yêu cầu để kiểm tra triển khai? Thao tác này không cài đặt hoặc bật app.',
                                          )
                                        : t(
                                              'Approve this digest only for workflow testing? This empty Component cannot run or be deployed.',
                                              'Chỉ duyệt mã băm này để thử quy trình? Component rỗng không thể chạy hoặc triển khai.',
                                          )) +
                                        '\n' +
                                        identity +
                                        '\n' +
                                        digest,
                                )
                            ) {
                                send(() => reviewCommand(entry, keys, 'approve'));
                            }
                        }}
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
                        onClick={() => {
                            if (
                                window.confirm(
                                    [
                                        t(
                                            'Deploy this digest and apply pending schema changes?',
                                            'Triển khai mã băm này và áp dụng thay đổi lược đồ còn thiếu?',
                                        ),
                                        t(
                                            'Verify backup and recovery first. This does not enable the app.',
                                            'Xác minh sao lưu và khôi phục trước. Thao tác này không bật app.',
                                        ),
                                        identity,
                                        digest,
                                    ].join('\n'),
                                )
                            )
                                send(() => reviewCommand(entry, keys, 'deploy'));
                        }}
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
                            if (
                                state !== 'approved' ||
                                window.confirm(
                                    t(
                                        'Rescanning may invalidate approval. Continue?',
                                        'Quét lại có thể hủy duyệt. Tiếp tục?',
                                    ),
                                )
                            ) {
                                send(() => reviewCommand(entry, keys, 'rescan'));
                            }
                        }}
                    >
                        {t('Rescan', 'Quét lại')}
                    </Button>
                )}
            </div>
            {allowed.reject && (
                <details className="space-y-2">
                    <summary className="cursor-pointer">{t('Reject this package', 'Từ chối gói này')}</summary>
                    <label className="block">
                        {t(
                            'Reason (up to 256 UTF-8 bytes, no secrets)',
                            'Lý do (tối đa 256 byte UTF-8, không ghi bí mật)',
                        )}
                        <Input autoComplete="off" value={rejection} onChange={(e) => setRejection(e.target.value)} />
                    </label>
                    <Button
                        type="button"
                        size="sm"
                        variant="destructive"
                        disabled={!validReason(rejection)}
                        onClick={() => {
                            if (
                                window.confirm(
                                    t('Reject this version permanently?', 'Từ chối vĩnh viễn phiên bản này?') +
                                        '\n' +
                                        identity +
                                        '\n' +
                                        digest,
                                )
                            ) {
                                send(() => reviewCommand(entry, keys, 'reject', rejection));
                            }
                        }}
                    >
                        {t('Confirm rejection', 'Xác nhận từ chối')}
                    </Button>
                </details>
            )}
        </section>
    );
}

export function SystemPackages({ index, vi }: { index: PackageIndex; vi: boolean }) {
    const t = local(vi);
    const [file, setFile] = useState<File | null>(null);
    const input = useRef<HTMLInputElement>(null);
    const [status, setStatus] = useState<'idle' | 'sending' | 'saved' | 'failed' | 'stale'>('idle');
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
        <fieldset disabled={busy || status === 'stale'} className="min-w-0 space-y-3 rounded-lg border p-4 text-sm">
            <legend className="px-2 text-lg font-semibold">{t('Private packages', 'Gói riêng tư')}</legend>
            <p>
                {t(
                    'Only an empty Component may use the workflow-test approval. It has no runnable entry point and cannot be deployed or installed. A runnable package must be scanned and approved again with the runtime validator.',
                    'Chỉ duyệt Component rỗng theo quy trình mẫu thử. Mẫu này không có điểm vào thực thi, không thể triển khai hoặc cài đặt. Gói chạy được phải được quét và duyệt lại bằng bộ kiểm tra của môi trường thực thi.',
                )}
            </p>
            <PublisherKeys keys={index.keys} vi={vi} send={send} />
            <label className="block">
                {t('Signed .cpk file (4 MiB maximum)', 'Tệp .cpk đã ký (tối đa 4 MiB)')}
                <Input ref={input} type="file" accept=".cpk" onChange={(e) => setFile(e.target.files?.[0] ?? null)} />
            </label>
            {file && !validUpload(file) && (
                <p role="alert">
                    {t('Choose a nonempty .cpk up to 4 MiB.', 'Chọn tệp .cpk không rỗng, tối đa 4 MiB.')}
                </p>
            )}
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
            <p role="status" aria-live="polite">
                {busy && t('Processing…', 'Đang xử lý…')}
                {status === 'saved' && t('Package list refreshed.', 'Đã cập nhật danh sách gói.')}
            </p>
            {status === 'failed' && (
                <p role="alert">
                    {t(
                        'Action not confirmed. Reload and check permissions, signature, schema and digest before retrying.',
                        'Chưa xác nhận thao tác. Tải lại và kiểm tra quyền, chữ ký, lược đồ và mã băm trước khi thử lại.',
                    )}
                </p>
            )}
            {status === 'stale' && (
                <p role="alert">
                    {t(
                        'Saved. Reload this page to see the current state.',
                        'Đã lưu. Tải lại trang để xem trạng thái hiện tại.',
                    )}
                </p>
            )}
            {index.entries.length === 0 && <p>{t('No packages submitted.', 'Chưa có gói gửi duyệt.')}</p>}
            {index.entries.map((entry) => (
                <Review key={entry.digest + ':' + entry.state} entry={entry} keys={index.keys} vi={vi} send={send} />
            ))}
        </fieldset>
    );
}
