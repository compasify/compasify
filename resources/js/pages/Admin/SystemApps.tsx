import { Head, router, usePage } from '@inertiajs/react';
import { useState } from 'react';
import { OutboundAccess } from '@/components/integrations/OutboundAccess';
import { httpAvailable, requestsHttp } from '@/lib/appHttp';
import type { HttpDestination } from '@/types/integrations';
import { TestCasesRetention } from '@/components/integrations/TestCasesRetention';
import { SystemPackages } from '@/components/integrations/SystemPackages';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { useTranslation } from '@/i18n';
import { SystemSettingsLayout } from '@/layouts/SystemSettingsLayout';
import { local, releaseState, sendAppCommand } from '@/lib/managedApps';
import type { PackageIndex } from '@/lib/systemPackages';
import type { SharedPageProps } from '@/types/auth';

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
function ready(r: Release) {
    return (
        r.in_binary !== false &&
        r.state === 'ready' &&
        r.reconciled &&
        httpAvailable(r.manifest.capabilities, r.manifest.outbound, r.http_supported)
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
    const conflicts = progress.filter((x) => ['blocked', 'independent'].includes(x.outcome));
    const removable = policy && ['default', 'required'].includes(policy.mode);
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
    function savePolicy() {
        if (
            !offer ||
            !window.confirm(
                t('Apply to all organizations, including future ones?', 'Áp dụng cho mọi tổ chức hiện tại và tạo mới?'),
            )
        )
            return;
        try {
            void send({
                action: 'policy',
                required,
                auto_enable: auto && autoAllowed,
                defaults: JSON.parse(defaults),
                grants: auto && autoAllowed ? offer.manifest.capabilities : [],
            });
        } catch {
            setFailed(true);
        }
    }
    return (
        <fieldset className="min-w-0 space-y-4 rounded-lg border p-4 text-sm" disabled={busy}>
            <legend className="px-2 text-base font-semibold">
                {p.app} · {p.publisher}
            </legend>
            {failed && (
                <p role="alert">
                    {t(
                        'Check the selection and reload before retrying.',
                        'Kiểm tra lựa chọn và tải lại trước khi thử lại.',
                    )}
                </p>
            )}
            <p>
                {t('Offered release', 'Bản phân phối')}: {p.distributing ? '#' + p.offered : t('Closed', 'Đã đóng')} ·{' '}
                {t('Registrations', 'Bản cài')}: {installed.length} · {t('Data regions', 'Vùng dữ liệu')}:{' '}
                {item.regions}
            </p>
            <label className="block max-w-sm">
                {t('Organization ID for distribution (blank = all)', 'ID tổ chức được cài (để trống = tất cả)')}
                <Input value={target} onChange={(e) => setTarget(e.target.value)} type="number" min={1} />
            </label>
            {native && !releases.some((r) => r.digest === native.digest) && (
                <section className="space-y-1 border-t pt-3">
                    <h3 className="font-semibold">
                        native · {native.version} ·{' '}
                        {t('Self-build, publisher not verified', 'Tự biên dịch, chưa xác minh nhà phát hành')}
                    </h3>
                    <code className="block break-all text-xs">{native.digest}</code>
                    <p>{native.capabilities.join(', ')}</p>
                    <p>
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
                            onClick={() => {
                                if (
                                    window.confirm(
                                        t(
                                            'Approve only this build? Schema deployment still requires compasify migrate.',
                                            'Chỉ duyệt bản này? Để triển khai lược đồ vẫn cần chạy compasify migrate.',
                                        ),
                                    )
                                )
                                    void send({ action: 'approve_native', digest: native.digest });
                            }}
                        >
                            {t('Approve this build', 'Duyệt bản này')}
                        </Button>
                    ) : (
                        <p>{t('Unsupported host profile', 'Host chưa hỗ trợ cấu hình này')}</p>
                    )}
                </section>
            )}
            {releases.map((r) => (
                <section key={r.id} className="space-y-1 border-t pt-3">
                    <h3 className="font-semibold">
                        #{r.id} · {r.manifest.version} · {r.runtime} · {r.origin} · {releaseState(r.state, vi)}
                    </h3>
                    <p>
                        {t('Approved by', 'Duyệt bởi')} #{r.approved_by} · {r.manifest.capabilities.join(', ')}
                    </p>
                    {r.in_binary === false && (
                        <p>
                            {t(
                                'Not included in this server build. Data is retained.',
                                'Máy chủ thiếu bản native này. Dữ liệu vẫn được giữ.',
                            )}
                        </p>
                    )}
                    {r.origin === 'self' && (
                        <p>{t('Self-build, publisher not verified', 'Tự biên dịch, chưa xác minh nhà phát hành')}</p>
                    )}
                    {r.in_binary && r.state === 'approved' && (
                        <p>{t('Awaiting deployment: compasify migrate', 'Chờ triển khai: compasify migrate')}</p>
                    )}
                    <OutboundAccess
                        label={'#' + r.id}
                        vi={vi}
                        rights={r.manifest.capabilities}
                        rules={r.manifest.outbound}
                        available={httpAvailable(r.manifest.capabilities, r.manifest.outbound, r.http_supported)}
                    />
                    <code className="block break-all text-xs">{r.digest}</code>
                    <Button
                        type="button"
                        size="sm"
                        disabled={
                            !ready(r) ||
                            p.dropping ||
                            (target !== '' && (!Number.isSafeInteger(Number(target)) || Number(target) < 1))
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
                </section>
            ))}
            {p.distributing && (
                <Button type="button" variant="outline" size="sm" onClick={() => void send({ action: 'withdraw' })}>
                    {t('Close new installs', 'Ngừng phân phối')}
                </Button>
            )}
            <details className="rounded border p-3">
                <summary className="cursor-pointer">
                    {t('Installed releases and rollback', 'Bản đang dùng và khôi phục phiên bản')}
                </summary>
                {installed.map((b) => (
                    <div key={b.installation} className="mt-2 flex flex-wrap items-center gap-2">
                        <span>
                            {t('Organization', 'Tổ chức')} {b.org} / {b.scope || '—'} · #{b.release} ·{' '}
                            {b.enabled ? t('Enabled', 'Đang bật') : t('Off', 'Tắt')}
                        </span>
                        {b.policy
                            ? t('Managed by policy', 'Theo chính sách')
                            : releases
                                  .filter((r) => ready(r) && r.id !== b.release)
                                  .map((r) => (
                                      <Button
                                          key={r.id}
                                          type="button"
                                          size="sm"
                                          variant="outline"
                                          onClick={() => {
                                              if (
                                                  window.confirm(
                                                      t(
                                                          'Switch release? New rights will require tenant approval.',
                                                          'Đổi bản? Quyền mới cần tổ chức chấp thuận.',
                                                      ),
                                                  )
                                              )
                                                  void send({
                                                      action: 'switch',
                                                      installation: b.installation,
                                                      generation: b.generation,
                                                      release: r.id,
                                                  });
                                          }}
                                      >
                                          {t('Switch to', 'Đổi sang')} #{r.id} · {r.manifest.version}
                                      </Button>
                                  ))}
                    </div>
                ))}
            </details>
            <h3 className="font-semibold">{t('Organization policy', 'Chính sách toàn hệ thống')}</h3>
            {policy && (
                <>
                    <p>
                        {releaseState(policy.mode, vi)} · #{policy.release} · {t('Approved by', 'Duyệt bởi')} #
                        {policy.actor} · {t('Executor', 'Người chạy')} #{policy.executor}
                    </p>
                    <p>
                        {t('Applied', 'Đã áp dụng')}: {progress.filter((x) => x.outcome === 'applied').length} ·{' '}
                        {t('Needs a decision', 'Cần quyết định')}: {conflicts.length} · {t('Skipped', 'Bỏ qua')}:{' '}
                        {progress.filter((x) => x.outcome === 'skipped').length}
                    </p>
                    {policy.failed_org !== null && (
                        <p role="alert">
                            {t('Failed at organization', 'Lỗi tại tổ chức')} #{policy.failed_org}
                        </p>
                    )}
                    {!policy.done && (
                        <Button type="button" size="sm" onClick={() => void send({ action: 'resume' })}>
                            {t('Resume batch', 'Chạy tiếp lô')}
                        </Button>
                    )}
                    {conflicts.map((x) => (
                        <div key={x.org} className="flex flex-wrap gap-2">
                            <span>
                                #{x.org} · {releaseState(x.outcome, vi)}
                            </span>
                            <Button
                                type="button"
                                size="sm"
                                variant="outline"
                                disabled={!p.distributing || !removable || x.revision === null}
                                onClick={() => {
                                    if (
                                        window.confirm(
                                            t(
                                                'Override the block or adopt the existing app for this organization?',
                                                'Bỏ chặn hoặc liên kết bản cài hiện tại của tổ chức này?',
                                            ),
                                        )
                                    )
                                        void send({ action: 'resolve', org: x.org, org_revision: x.revision });
                                }}
                            >
                                {t('Resolve explicitly', 'Áp dụng riêng')}
                            </Button>
                        </div>
                    ))}
                    {removable && (
                        <div className="flex flex-wrap gap-2">
                            {[false, true].map((uninstall) => (
                                <Button
                                    key={String(uninstall)}
                                    type="button"
                                    size="sm"
                                    variant="outline"
                                    onClick={() => {
                                        if (
                                            window.confirm(
                                                t(
                                                    'Remove this policy? Application data will be retained.',
                                                    'Gỡ chính sách này? Dữ liệu ứng dụng được giữ lại.',
                                                ),
                                            )
                                        )
                                            void send({ action: 'remove_policy', uninstall });
                                    }}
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
                    <p>
                        {t('Release', 'Phiên bản')} #{offer.id}: {offer.manifest.capabilities.join(', ')}
                    </p>
                    <label className="block">
                        <input type="checkbox" checked={required} onChange={(e) => setRequired(e.target.checked)} />{' '}
                        {t('Required (configuration only)', 'Bắt buộc (chỉ cấu hình)')}
                    </label>
                    <label className="block">
                        <input
                            type="checkbox"
                            disabled={!autoAllowed}
                            checked={auto && autoAllowed}
                            onChange={(e) => setAuto(e.target.checked)}
                        />{' '}
                        {t(
                            'Approve requested rights. Only app-local data can auto-enable; other rights require tenant consent.',
                            'Duyệt quyền yêu cầu. Chỉ tự bật với dữ liệu riêng của app; quyền rộng hơn cần tổ chức duyệt.',
                        )}
                    </label>
                    <label className="block">
                        {t(
                            'Default settings: JSON flags and integers only',
                            'Cấu hình mặc định: JSON chỉ gồm cờ và số nguyên',
                        )}
                        <Input value={defaults} onChange={(e) => setDefaults(e.target.value)} />
                    </label>
                    <Button type="button" size="sm" onClick={savePolicy}>
                        {t('Apply to every organization', 'Áp dụng cho mọi tổ chức')}
                    </Button>
                </>
            )}
            <p>
                {t(
                    'The host verifies requests before changes to the shared schema.',
                    'Host kiểm tra yêu cầu trước khi thay đổi lược đồ dùng chung.',
                )}
            </p>
            {p.dropping ? (
                <div className="flex flex-wrap gap-2">
                    <Button type="button" variant="outline" onClick={() => void send({ action: 'cancel_drop' })}>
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
            ) : (
                <Button
                    type="button"
                    size="sm"
                    variant="outline"
                    disabled={!item.drop_ready}
                    onClick={() => {
                        if (
                            window.prompt(
                                t(
                                    'Type this ID to request deleting the entire shared schema: ',
                                    'Nhập ID này để yêu cầu xóa lược đồ dùng chung: ',
                                ) + p.app,
                            ) === p.app
                        )
                            void send({ action: 'drop_schema', confirm_app: p.app });
                    }}
                >
                    {t('Request schema deletion', 'Yêu cầu xóa lược đồ')}
                </Button>
            )}
        </fieldset>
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
    const title = t('App releases and policies', 'Phiên bản và chính sách ứng dụng');
    const subtitle = t(
        'Review signed app packages, distribute releases across organizations, and manage instance-wide policies.',
        'Duyệt các gói ứng dụng đã ký, phân phối phiên bản tới tổ chức và quản lý chính sách toàn hệ thống.',
    );
    return (
        <SystemSettingsLayout
            activeSection="system-apps"
            title={title}
            subtitle={subtitle}
            headerActions={
                <Button type="button" size="sm" variant="outline" onClick={() => router.reload()}>
                    {t('Reload progress', 'Tải lại tiến độ')}
                </Button>
            }
        >
            <Head title={title} />
            <div className="space-y-6">
                {auth?.user?.is_super_admin === true && packages && <SystemPackages index={packages} vi={vi} />}
                {auth?.user?.is_super_admin === true && !!catalog.bundled?.length && (
                    <section className="space-y-2 rounded-lg border border-[var(--border-default)] bg-[var(--bg-elevated)] p-5">
                        <h2 className="text-base font-semibold">
                            {t(
                                'Verified image packages seen by this instance',
                                'Gói trong image đã được xác minh trên hệ thống này',
                            )}
                        </h2>
                        <p className="text-sm text-[var(--text-muted)]">
                            {t(
                                'Import with app:import, then review separately. No automatic installs.',
                                'Nhập bằng app:import, sau đó duyệt riêng. Không tự cài.',
                            )}
                        </p>
                        <div className="space-y-1 pt-1 font-mono text-xs text-[var(--text-secondary)]">
                            {catalog.bundled.map((b) => (
                                <p className="break-all" key={b.digest}>
                                    {b.app} · {b.version} · {b.digest}
                                </p>
                            ))}
                        </div>
                    </section>
                )}
                <section className="space-y-4">
                    <h2 className="text-base font-semibold text-[var(--text-primary)]">
                        {t('Release distribution', 'Phân phối phiên bản')}
                    </h2>
                    {catalog.apps.length === 0 && (
                        <p className="rounded-lg border border-dashed border-[var(--border-default)] bg-[var(--bg-surface)] px-4 py-6 text-center text-sm text-[var(--text-muted)]">
                            {t('No approved releases.', 'Chưa có bản phát hành được duyệt.')}
                        </p>
                    )}
                    {auth?.user?.is_super_admin === true &&
                        catalog.apps.map((item) => (
                            <SystemCard key={item.product.app + ':' + item.product.revision} item={item} vi={vi} />
                        ))}
                </section>
            </div>
        </SystemSettingsLayout>
    );
}
