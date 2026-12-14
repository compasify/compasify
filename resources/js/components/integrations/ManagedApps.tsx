import { type FormEvent, useEffect, useState } from 'react';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { useTranslation } from '@/i18n';
import { buildJsonHeaders } from '@/lib/http';
import { fieldValue, local, regionClaim, releaseState, sendAppCommand, tenantPayload } from '@/lib/managedApps';
import type { AppCatalog, AppVersion, ManagedApp, Registration } from '@/types/integrations';
import { TestCasesRetention } from './TestCasesRetention';
import type { Project } from '@/types/org';

const path = '/admin/managed-apps';
type Submit = (change: Record<string, unknown>) => void;

function useCatalog(org: number, project: number | null, epoch: number) {
    const [data, setData] = useState<AppCatalog>();
    const [failed, setFailed] = useState(false);
    useEffect(() => {
        const controller = new AbortController();
        const url = path + '?organization_id=' + org + (project === null ? '' : '&project_id=' + project);
        fetch(url, { headers: buildJsonHeaders(), cache: 'no-store', signal: controller.signal })
            .then(async (res) => {
                if (!res.ok) throw new Error('catalog');
                const next = await res.json();
                if (next.organization_id !== org || next.project_id !== project) throw new Error('scope');
                if (!controller.signal.aborted) {
                    setData(next);
                    setFailed(false);
                }
            })
            .catch(() => {
                if (!controller.signal.aborted) {
                    setData(undefined);
                    setFailed(true);
                }
            });
        return () => controller.abort();
    }, [org, project, epoch]);
    return { data: data?.organization_id === org && data.project_id === project ? data : undefined, failed };
}

function Settings({ v, b, send, vi }: { v: AppVersion; b: Registration; send: Submit; vi: boolean }) {
    const t = local(vi);
    const [invalid, setInvalid] = useState(false);
    function submit(e: FormEvent<HTMLFormElement>) {
        e.preventDefault();
        const values = new FormData(e.currentTarget);
        const read = (key: string) => {
            const value = values.get(key);
            return typeof value === 'string' ? value : '';
        };
        const config: Record<string, unknown> = {};
        const secrets: Record<string, string | null> = {};
        try {
            for (const f of v.config) config[f.key] = fieldValue(f, read('field:' + f.key));
        } catch {
            setInvalid(true);
            return;
        }
        for (const f of v.secrets) {
            const value = read('secret:' + f.key);
            if (values.has('clear:' + f.key)) secrets[f.key] = null;
            else if (value) secrets[f.key] = value;
        }
        send({
            action: 'configure',
            settings: { config, secrets, grants: values.getAll('grant'), activate_required: values.has('activate') },
        });
    }
    return (
        <details className="my-2 rounded border p-3">
            <summary className="cursor-pointer font-medium">
                {t('Configuration and consent', 'Cấu hình và chấp thuận quyền')}
            </summary>
            <form onSubmit={submit} className="mt-3 space-y-3">
                <p>
                    {t(
                        'Review each grant. Changing a destination clears old credentials.',
                        'Xem kỹ từng quyền. Thay đích kết nối sẽ xóa thông tin xác thực cũ.',
                    )}
                </p>
                {v.grants.map((g) => (
                    <label key={g} className="mr-4 inline-flex items-center gap-2">
                        <input type="checkbox" name="grant" value={g} defaultChecked={b.grants.includes(g)} />
                        {g}
                    </label>
                ))}
                {v.config.map((f) => (
                    <label key={f.key} className="block">
                        {f.key} {f.required ? '*' : ''} ({f.kind})
                        {f.kind === 'boolean' ? (
                            <select
                                name={'field:' + f.key}
                                className="ml-2 rounded border bg-background p-1"
                                defaultValue={String(b.config[f.key] ?? '')}
                            >
                                <option value="">—</option>
                                <option value="true">{t('Yes', 'Có')}</option>
                                <option value="false">{t('No', 'Không')}</option>
                            </select>
                        ) : (
                            <Input
                                name={'field:' + f.key}
                                defaultValue={String(b.config[f.key] ?? '')}
                                type={f.kind === 'https_origin' ? 'url' : 'text'}
                            />
                        )}
                    </label>
                ))}
                {v.secrets.map((f) => (
                    <div key={f.key}>
                        <label>
                            {f.key} {f.required ? '*' : ''} ·{' '}
                            {b.secrets.includes(f.key) ? t('Set', 'Đã đặt') : t('Not set', 'Chưa đặt')}
                            <Input name={'secret:' + f.key} type="password" autoComplete="new-password" />
                        </label>
                        {b.secrets.includes(f.key) && (
                            <label>
                                <input type="checkbox" name={'clear:' + f.key} /> {t('Clear', 'Xóa giá trị')}
                            </label>
                        )}
                    </div>
                ))}
                {b.required && !b.enabled && (
                    <label className="block">
                        <input name="activate" type="checkbox" />{' '}
                        {t('Activate after configuration', 'Kích hoạt khi đủ cấu hình')}
                    </label>
                )}
                {invalid && <p role="alert">{t('Enter a safe integer.', 'Nhập số nguyên trong giới hạn an toàn.')}</p>}
                <Button type="submit" size="sm">
                    {t('Save', 'Lưu')}
                </Button>
            </form>
        </details>
    );
}

export function RegistrationCard({
    a,
    send,
    project,
    org,
    vi,
    onDone,
}: {
    onDone?: () => void;
    a: ManagedApp;
    send: Submit;
    project: number | null;
    org: number;
    vi: boolean;
}) {
    const t = local(vi);
    const b = a.binding;
    const v = a.current;
    const offered = a.offered;
    const label = a.app + ' / ' + org + (project ? ' / ' + project : '');
    const install = t('Install disabled', 'Cài ở trạng thái tắt');
    const editable = b && v && !a.inherited;
    function uninstall() {
        if (!b) return;
        const warning = [
            label,
            t(
                'Uninstall and revoke credentials? Data will be retained.',
                'Gỡ và thu hồi thông tin xác thực? Dữ liệu sẽ được giữ lại.',
            ),
            t('Records: ', 'Số dòng: ') + b.records,
            t('Inheriting project IDs: ', 'ID dự án kế thừa: ') + (a.projects.join(', ') || '—'),
            offered
                ? t('Reinstall and select this region to restore.', 'Cài lại và chọn vùng này để khôi phục.')
                : t('Distribution closed. Reinstallation unavailable.', 'Đã đóng phân phối. Không thể cài lại.'),
            t('You can request a host export separately.', 'Có thể yêu cầu host xuất dữ liệu riêng.'),
        ].join('\n');
        if (window.confirm(warning))
            send({
                action: 'uninstall',
                confirm_installation: b.installation,
                confirm_projects: a.projects,
                confirm_records: b.records,
            });
    }
    return (
        <article className="space-y-3 rounded-lg border p-4 text-sm">
            <header className="flex flex-wrap items-baseline justify-between gap-1">
                <h3 className="font-semibold">
                    {a.app.startsWith('sync-') ? 'Sync / ' : ''}
                    {a.app} · {a.publisher}
                </h3>
                <span>
                    {a.inherited
                        ? t('Inherited from organization', 'Kế thừa từ tổ chức')
                        : a.blocked
                          ? t('Blocked', 'Đã chặn')
                          : project
                            ? t('Project', 'Dự án')
                            : t('Organization', 'Tổ chức')}
                </span>
            </header>
            <p>
                {t('Distribution', 'Phân phối')}:{' '}
                {offered
                    ? [offered.version, offered.runtime, releaseState(offered.state, vi)].join(' · ')
                    : t('Closed', 'Đã đóng')}
            </p>
            <p>
                {t('Registration', 'Bản cài')}:{' '}
                {b
                    ? b.enabled
                        ? t('Enabled', 'Đang bật')
                        : t('Installed, off', 'Đã cài, đang tắt')
                    : t('Not installed', 'Chưa cài')}
                {v && ' · ' + v.version + ' · ' + v.runtime + ' · ' + releaseState(v.state, vi)}
            </p>
            {b && (
                <p>
                    {t('Health · last outcome', 'Sức khỏe · kết quả gần nhất')}:{' '}
                    {a.health ? releaseState(a.health, vi) : t('No data yet', 'Chưa có dữ liệu')}
                </p>
            )}
            {(v || offered) && (
                <p>
                    {t('Requested rights', 'Quyền yêu cầu')}: {(v ?? offered)?.grants.join(', ')}
                </p>
            )}
            {b && (
                <p>
                    {t('Approved', 'Đã cấp')}: {b.grants.join(', ') || '—'} · {t('By', 'Người duyệt')}:{' '}
                    {b.approved_by ?? '—'}
                    {b.policy !== null && ' · ' + releaseState(b.required ? 'required' : 'default', vi)}
                </p>
            )}
            {b && !a.complete && (
                <p role="status">
                    {t(
                        'Review version, permissions and required settings.',
                        'Kiểm tra phiên bản, quyền và cấu hình bắt buộc.',
                    )}
                </p>
            )}
            {editable && <Settings v={v} b={b} send={send} vi={vi} />}
            <div className="flex flex-wrap gap-2">
                {(!b || a.inherited) && !a.required && (
                    <Button
                        type="button"
                        size="sm"
                        disabled={!offered?.ready}
                        onClick={() => send({ action: 'install', restore: null })}
                    >
                        {install}
                    </Button>
                )}
                {editable && !a.required && (
                    <>
                        <Button
                            type="button"
                            size="sm"
                            disabled={!b.enabled && (!a.complete || !v.ready)}
                            onClick={() => send({ action: b.enabled ? 'disable' : 'enable' })}
                        >
                            {b.enabled ? t('Disable', 'Tắt') : t('Enable', 'Bật')}
                        </Button>
                        <Button type="button" size="sm" variant="outline" onClick={uninstall}>
                            {t('Uninstall', 'Gỡ')}
                        </Button>
                    </>
                )}
                {a.inherited && !a.required && (
                    <Button type="button" variant="outline" size="sm" onClick={() => send({ action: 'block' })}>
                        {t('Block in this project', 'Chặn trong dự án này')}
                    </Button>
                )}
                {project && a.blocked && !a.required && (
                    <Button type="button" size="sm" onClick={() => send({ action: 'inherit' })}>
                        {t('Restore inheritance', 'Kế thừa lại')}
                    </Button>
                )}
            </div>
            {!!a.regions.length && (
                <p className="text-xs">
                    {t(
                        'Data is kept until explicitly purged. Backup retention is separate. The host must verify export and purge requests.',
                        'Dữ liệu được giữ đến khi xác nhận xóa. Bản sao lưu có thời hạn riêng. Host phải kiểm tra yêu cầu xuất và xóa.',
                    )}
                </p>
            )}
            {a.regions.map((r) => {
                const region = regionClaim(r);
                // Mirrors the host’s additive Test Cases v1 ↔ v2 restore rule.
                const additive =
                    a.app === 'test-cases' &&
                    (offered?.schema === 1 || offered?.schema === 2) &&
                    (r.schema_version === 1 || r.schema_version === 2);
                return (
                    <div key={r.id} className="flex flex-wrap items-center gap-2 border-t pt-2">
                        <span>
                            #{r.id} · {r.records} {t('records', 'dòng')} · {releaseState(r.state, vi)} ·{' '}
                            {t('Schema', 'Lược đồ')} {r.schema_version}
                        </span>
                        {r.operation ? (
                            <>
                                <span>{releaseState(r.operation, vi)}</span>
                                {a.app === 'test-cases' &&
                                    r.request_id &&
                                    r.status === 'pending' &&
                                    (r.operation === 'export' || r.operation === 'purge') && (
                                        <TestCasesRetention
                                            key={r.request_id}
                                            request={r.request_id}
                                            operation={r.operation}
                                            label={label + ' / #' + r.id + ' (' + r.records + ')'}
                                            vi={vi}
                                            onDone={onDone}
                                        />
                                    )}
                                {r.status === 'pending' && (
                                    <Button
                                        type="button"
                                        variant="outline"
                                        size="sm"
                                        onClick={() => send({ action: 'cancel', region })}
                                    >
                                        {t('Cancel request', 'Hủy yêu cầu')}
                                    </Button>
                                )}
                            </>
                        ) : (
                            <>
                                {['retained', 'attached'].includes(r.state) && (
                                    <Button
                                        type="button"
                                        variant="outline"
                                        size="sm"
                                        onClick={() => send({ action: 'export', region })}
                                    >
                                        {t('Request export', 'Yêu cầu xuất')}
                                    </Button>
                                )}
                                {r.state === 'retained' && (
                                    <>
                                        {(!b || a.inherited) && !a.required && (
                                            <Button
                                                type="button"
                                                size="sm"
                                                disabled={
                                                    !offered?.ready ||
                                                    (!additive && offered.schema !== r.schema_version) ||
                                                    offered.kv !== r.kv_version
                                                }
                                                onClick={() => send({ action: 'install', restore: region })}
                                            >
                                                {t('Restore disabled', 'Khôi phục ở trạng thái tắt')}
                                            </Button>
                                        )}
                                        <Button
                                            type="button"
                                            size="sm"
                                            variant="outline"
                                            onClick={() => {
                                                const confirm = label + ' #' + r.id + ' (' + r.records + ')';
                                                if (
                                                    window.prompt(
                                                        t(
                                                            'Export first if needed. To request a purge, type: ',
                                                            'Hãy xuất trước nếu cần. Để yêu cầu xóa, nhập: ',
                                                        ) + confirm,
                                                    ) === confirm
                                                )
                                                    send({ action: 'purge', region });
                                            }}
                                        >
                                            {t('Request purge', 'Yêu cầu xóa dữ liệu')}
                                        </Button>
                                    </>
                                )}
                            </>
                        )}
                    </div>
                );
            })}
        </article>
    );
}

export function ManagedApps({ projects, org, sync = false }: { projects: Project[]; org: number; sync?: boolean }) {
    const { locale } = useTranslation();
    const vi = locale === 'vi';
    const t = local(vi);
    const [project, setProject] = useState<number | null>(null);
    const [epoch, setEpoch] = useState(0);
    const [busy, setBusy] = useState(false);
    const [failed, setFailed] = useState(false);
    const catalog = useCatalog(org, project, epoch);
    const data = catalog.data;
    const apps = data?.apps.filter((a) => !!a.sync === sync);
    async function send(a: ManagedApp, change: Record<string, unknown>) {
        if (!data || busy) return;
        setBusy(true);
        try {
            await sendAppCommand(path, tenantPayload(data, a, change));
            setFailed(false);
            setEpoch((x) => x + 1);
        } catch {
            setFailed(true);
        } finally {
            setBusy(false);
        }
    }
    return (
        <fieldset className="space-y-3" disabled={busy}>
            <legend className="text-lg font-semibold">{sync ? 'Sync' : t('Private apps', 'Ứng dụng riêng')}</legend>
            {sync && (
                <p className="text-sm">
                    {t(
                        'Check the source and local destination. Install, approve sync:read, set source_verified to Yes, then enable. Reconnect and preview again after access changes.',
                        'Kiểm tra nguồn và đích nội bộ. Cài, cấp sync:read, chọn Có cho source_verified rồi bật. Khi đổi quyền hãy kết nối lại và xem trước lần nữa.',
                    )}
                </p>
            )}
            {sync && !!data?.unlinked_sync && (
                <p role="alert">
                    {t(
                        'Unlinked connections retained. Reconcile before use:',
                        'Kết nối cũ chưa liên kết, cần đối soát trước khi dùng:',
                    )}{' '}
                    {data.unlinked_sync}
                </p>
            )}
            <label>
                {t('Manage scope', 'Phạm vi quản lý')}
                <select
                    value={project ?? ''}
                    onChange={(e) => setProject(Number(e.target.value) || null)}
                    className="ml-2 rounded border bg-background p-2"
                >
                    <option value="">{t('Organization', 'Tổ chức')}</option>
                    {projects.map((p) => (
                        <option key={p.id} value={p.id}>
                            {p.key} · {p.name}
                        </option>
                    ))}
                </select>
            </label>
            <Button type="button" size="sm" variant="outline" onClick={() => setEpoch((x) => x + 1)}>
                {t('Reload', 'Tải lại')}
            </Button>
            {(failed || catalog.failed) && (
                <p role="alert">
                    {t(
                        'Check permissions, required fields and current state. Reload before retrying.',
                        'Kiểm tra quyền, thông tin bắt buộc và trạng thái. Tải lại trước khi thử lại.',
                    )}
                </p>
            )}
            {apps?.length === 0 && (
                <p>{t('No releases are available in this scope.', 'Chưa có phiên bản cho phạm vi này.')}</p>
            )}
            {data &&
                apps?.map((a) => (
                    <RegistrationCard
                        key={[
                            data.organization_id,
                            project,
                            a.app,
                            a.revision,
                            a.org_revision,
                            a.catalog_revision,
                        ].join(':')}
                        a={a}
                        send={(change) => void send(a, change)}
                        onDone={() => setEpoch((n) => n + 1)}
                        project={project}
                        org={data.organization_id}
                        vi={vi}
                    />
                ))}
        </fieldset>
    );
}

export function AppRunLog({ org }: { org: number }) {
    const { locale } = useTranslation();
    const vi = locale === 'vi';
    const t = local(vi);
    const { data, failed } = useCatalog(org, null, 0);
    return (
        <section className="space-y-2 rounded border p-4 text-sm">
            <h3 className="font-semibold">{t('Private app activity', 'Lịch sử ứng dụng riêng')}</h3>
            {failed && <p role="alert">{t('Unable to load activity.', 'Không tải được lịch sử.')}</p>}
            {data?.runs.length === 0 && <p>{t('No runs yet.', 'Chưa có lượt chạy.')}</p>}
            {data?.runs.map((r) => (
                <p key={r.id}>
                    #{r.id} · {r.app} {r.version} · {r.scope || t('Organization', 'Tổ chức')} ·{' '}
                    {releaseState(r.status, vi)} · {r.elapsed_ms ?? '—'} ms · {r.consumed_bytes} B
                </p>
            ))}
        </section>
    );
}
