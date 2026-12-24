import { AlertTriangle, RefreshCw, ShieldAlert, Trash2 } from 'lucide-react';
import { type FormEvent, useEffect, useId, useRef, useState } from 'react';
import { SettingsDisclosure, SettingsGroup } from '@/components/admin/SettingsParts';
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
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { useTranslation } from '@/i18n';
import { requestsHttp, tenantHttpAvailable } from '@/lib/appHttp';
import { buildJsonHeaders } from '@/lib/http';
import {
    credentialChanges,
    fieldValue,
    local,
    regionClaim,
    releaseState,
    sendAppCommand,
    tenantPayload,
} from '@/lib/managedApps';
import type { AppCatalog, AppVersion, ManagedApp, Registration } from '@/types/integrations';
import type { Project } from '@/types/org';
import { DevelopmentApps } from './DevelopmentApps';
import { OutboundAccess } from './OutboundAccess';
import { TestCasesRetention } from './TestCasesRetention';

export const MANAGED_APPS_PATH = '/admin/managed-apps';
const path = MANAGED_APPS_PATH;
type Submit = (change: Record<string, unknown>) => void;

type ConfirmState = {
    title: string;
    description: string;
    confirmLabel: string;
    destructive?: boolean;
    requireText?: string;
    onConfirm: () => void;
};

export function useManagedAppCatalog(org: number, project: number | null, epoch: number, pollDevelopment = false) {
    const [data, setData] = useState<AppCatalog>();
    const [loadedEpoch, setLoadedEpoch] = useState(-1);
    const [failed, setFailed] = useState(false);
    useEffect(() => {
        const controller = new AbortController();
        const url = path + '?organization_id=' + org + (project === null ? '' : '&project_id=' + project);
        let nextPoll: number | undefined;
        function load() {
            fetch(url, {
                headers: buildJsonHeaders(),
                cache: 'no-store',
                redirect: 'error',
                signal: AbortSignal.any([controller.signal, AbortSignal.timeout(15_000)]),
            })
                .then(async (res) => {
                    if (!res.ok) throw new Error('catalog');
                    const next = await res.json();
                    if (next.organization_id !== org || next.project_id !== project) throw new Error('scope');
                    if (!controller.signal.aborted) {
                        setData(next);
                        setLoadedEpoch(epoch);
                        setFailed(false);
                        if (pollDevelopment && project === null && Array.isArray(next.development)) {
                            nextPoll = window.setTimeout(load, 10_000);
                        }
                    }
                })
                .catch(() => {
                    if (!controller.signal.aborted) {
                        setData(undefined);
                        setFailed(true);
                    }
                });
        }
        load();
        return () => {
            controller.abort();
            window.clearTimeout(nextPoll);
        };
    }, [org, project, epoch, pollDevelopment]);
    return {
        data: data?.organization_id === org && data.project_id === project ? data : undefined,
        fresh: loadedEpoch === epoch,
        failed,
    };
}

function statusBadgeVariant(state: string): 'success' | 'primary' | 'warning' | 'danger' | 'default' {
    if (state === 'ready' || state === 'ok' || state === 'attached') return 'success';
    if (state === 'deploying' || state === 'running' || state === 'queued') return 'primary';
    if (state === 'approved' || state === 'retained' || state === 'purging') return 'warning';
    if (state === 'failed' || state === 'revoked' || state === 'error' || state === 'blocked') return 'danger';
    return 'default';
}

const runtimeName = (runtime: string) => ({ wasm: 'Wasm', native: 'Native' })[runtime] ?? runtime;

function BooleanFieldSelect({
    id,
    fieldKey,
    initialValue,
    vi,
}: {
    id: string;
    fieldKey: string;
    initialValue: string;
    vi: boolean;
}) {
    const t = local(vi);
    const [value, setValue] = useState(initialValue);
    return (
        <div>
            <input type="hidden" name={'field:' + fieldKey} value={value} />
            <Select
                value={value === '' ? '__unset__' : value}
                onValueChange={(next) => setValue(next === '__unset__' ? '' : next)}
            >
                <SelectTrigger id={id} className="max-w-xs">
                    <SelectValue />
                </SelectTrigger>
                <SelectContent>
                    <SelectItem value="__unset__">{t('— Select —', '— Chọn —')}</SelectItem>
                    <SelectItem value="true">{t('Yes', 'Có')}</SelectItem>
                    <SelectItem value="false">{t('No', 'Không')}</SelectItem>
                </SelectContent>
            </Select>
        </div>
    );
}

function Settings({
    v,
    b,
    send,
    vi,
    scope,
}: {
    scope: string;
    v: AppVersion;
    b: Registration;
    send: Submit;
    vi: boolean;
}) {
    const t = local(vi);
    const id = useId();
    const [invalid, setInvalid] = useState('');
    const [pendingConfirm, setPendingConfirm] = useState<{
        payload: Record<string, unknown>;
        description: string;
    } | null>(null);
    const formRef = useRef<HTMLFormElement>(null);
    const http = requestsHttp(v.grants, v.outbound);
    function forgetInputs(form: HTMLFormElement | null) {
        for (const field of form?.querySelectorAll<HTMLInputElement>('input[type=password]') ?? []) field.value = '';
    }
    function submit(e: FormEvent<HTMLFormElement>) {
        e.preventDefault();
        const values = new FormData(e.currentTarget);
        const read = (key: string) => {
            const value = values.get(key);
            return typeof value === 'string' ? value : '';
        };
        const config: Record<string, ReturnType<typeof fieldValue>> = {};
        let secrets: Record<string, string | null>;
        try {
            for (const f of v.config) config[f.key] = fieldValue(f, read('field:' + f.key));
            secrets = credentialChanges(v.secrets, values);
        } catch (error) {
            setInvalid(error instanceof Error ? error.message : 'invalid');
            return;
        }
        setInvalid('');
        const payload = {
            action: 'configure',
            settings: { config, secrets, grants: values.getAll('grant'), activate_required: values.has('activate') },
        };
        if (http) {
            if (!tenantHttpAvailable(v)) return;
            const origins = v.config.filter((f) => f.kind === 'https_origin');
            const changed = origins.some((f) => b.config[f.key] !== config[f.key]);
            const summary = origins.map((f) => f.key + ': ' + String(config[f.key] ?? '—'));
            setPendingConfirm({
                payload,
                description: [
                    scope,
                    ...summary,
                    ...(changed
                        ? [
                              t(
                                  'Changing the origin clears existing credentials. Re-enter them for the new origin.',
                                  'Đổi địa chỉ sẽ xóa thông tin xác thực cũ. Hãy nhập lại cho địa chỉ mới.',
                              ),
                          ]
                        : []),
                ].join('\n'),
            });
            return;
        }
        forgetInputs(e.currentTarget);
        send(payload);
    }
    return (
        <SettingsDisclosure title={t('Configuration and consent', 'Cấu hình và chấp thuận quyền')}>
            <form
                ref={formRef}
                method="post"
                autoComplete="off"
                onSubmit={submit}
                className="space-y-4 border-t border-[var(--border-subtle)] px-5 py-4 text-xs"
            >
                <p className="text-[var(--text-secondary)]">
                    {t(
                        'Review each grant. Changing a destination clears old credentials.',
                        'Xem kỹ từng quyền. Thay đích kết nối sẽ xóa thông tin xác thực cũ.',
                    )}
                </p>
                {http && (
                    <SettingsNote>
                        {t(
                            'Enter an HTTPS origin without a path or trailing slash. Enter credentials after the destination. Leave blank to keep a saved credential at the same origin, or select Clear to remove it.',
                            'Nhập địa chỉ HTTPS không có đường dẫn hay dấu / cuối. Nhập thông tin xác thực sau khi chọn đích. Để trống để giữ giá trị đã lưu ở cùng địa chỉ, hoặc chọn Xóa giá trị để gỡ.',
                        )}
                    </SettingsNote>
                )}
                {v.grants.length > 0 && (
                    <div className="flex flex-wrap gap-x-5 gap-y-1">
                        {v.grants.map((g) => (
                            <label
                                key={g}
                                className="inline-flex cursor-pointer items-center gap-2 py-1.5 font-mono text-[11px] text-[var(--text-primary)]"
                            >
                                <input
                                    type="checkbox"
                                    name="grant"
                                    value={g}
                                    defaultChecked={b.grants.includes(g)}
                                    className="size-4 rounded border-[var(--border-default)] accent-[var(--accent-primary)]"
                                />
                                {g}
                            </label>
                        ))}
                    </div>
                )}
                {v.config.map((f) => (
                    <SettingsField
                        key={f.key}
                        id={id + f.key}
                        label={
                            <>
                                {f.key}
                                {f.required && <span className="ml-0.5 text-[var(--danger-fg)]">*</span>}
                            </>
                        }
                    >
                        {f.kind === 'boolean' ? (
                            <BooleanFieldSelect
                                id={id + f.key}
                                fieldKey={f.key}
                                initialValue={String(b.config[f.key] ?? '')}
                                vi={vi}
                            />
                        ) : (
                            <Input
                                id={id + f.key}
                                name={'field:' + f.key}
                                defaultValue={String(b.config[f.key] ?? '')}
                                type={f.kind === 'https_origin' ? 'url' : 'text'}
                                onChange={
                                    f.kind === 'https_origin'
                                        ? (event) => forgetInputs(event.currentTarget.form)
                                        : undefined
                                }
                                placeholder={
                                    f.kind === 'https_origin'
                                        ? 'https://api.example.com'
                                        : f.kind === 'int64'
                                          ? t('Whole number', 'Số nguyên')
                                          : undefined
                                }
                            />
                        )}
                    </SettingsField>
                ))}
                {v.secrets.map((f) => (
                    <div key={f.key} className="space-y-1.5">
                        <label className="block space-y-1.5">
                            <span className="font-semibold tracking-wide text-[var(--text-secondary)]">
                                {f.key} {f.required ? '*' : ''} ·{' '}
                                {b.secrets.includes(f.key) ? t('Set', 'Đã đặt') : t('Not set', 'Chưa đặt')}
                            </span>
                            <Input name={'secret:' + f.key} type="password" autoComplete="new-password" />
                        </label>
                        {b.secrets.includes(f.key) && (
                            <label className="inline-flex cursor-pointer items-center gap-2 py-1 text-[var(--text-secondary)]">
                                <input
                                    type="checkbox"
                                    name={'clear:' + f.key}
                                    className="size-4 rounded border-[var(--border-default)] accent-[var(--accent-primary)]"
                                />{' '}
                                {t('Clear', 'Xóa giá trị')}
                            </label>
                        )}
                    </div>
                ))}
                {b.required && !b.enabled && (
                    <label className="flex cursor-pointer items-center gap-2 py-1 text-[var(--text-primary)]">
                        <input
                            name="activate"
                            type="checkbox"
                            className="size-4 rounded border-[var(--border-default)] accent-[var(--accent-primary)]"
                        />{' '}
                        {t('Activate after configuration', 'Kích hoạt khi đủ cấu hình')}
                    </label>
                )}
                {invalid && (
                    <SettingsNote icon={ShieldAlert} tone="danger" role="alert">
                        {invalid === 'invalid-origin'
                            ? t(
                                  'Use an HTTPS domain without a path, query, credentials, trailing slash or default port :443.',
                                  'Dùng tên miền HTTPS, không kèm đường dẫn, truy vấn, thông tin xác thực, dấu / cuối hoặc cổng mặc định :443.',
                              )
                            : invalid === 'conflicting-secret'
                              ? t(
                                    'Either enter a new credential or choose Clear, not both.',
                                    'Chỉ nhập giá trị mới hoặc chọn xóa, không chọn cả hai.',
                                )
                              : t('Enter a safe integer.', 'Nhập số nguyên trong giới hạn an toàn.')}
                    </SettingsNote>
                )}
                <div className="flex justify-end">
                    <Button type="submit" size="sm">
                        {t('Save', 'Lưu')}
                    </Button>
                </div>
            </form>
            <AlertDialog open={pendingConfirm !== null} onOpenChange={(open) => !open && setPendingConfirm(null)}>
                <AlertDialogContent>
                    <AlertDialogHeader>
                        <AlertDialogTitle>
                            {t(
                                'Save permissions and destination settings for this installation?',
                                'Lưu quyền và cấu hình đích cho bản cài này?',
                            )}
                        </AlertDialogTitle>
                        <AlertDialogDescription className="whitespace-pre-line">
                            {pendingConfirm?.description}
                        </AlertDialogDescription>
                    </AlertDialogHeader>
                    <AlertDialogFooter>
                        <AlertDialogCancel>{t('Cancel', 'Hủy')}</AlertDialogCancel>
                        <AlertDialogAction
                            variant="default"
                            onClick={() => {
                                if (!pendingConfirm) return;
                                const { payload } = pendingConfirm;
                                setPendingConfirm(null);
                                forgetInputs(formRef.current);
                                send(payload);
                            }}
                        >
                            {t('Save', 'Lưu')}
                        </AlertDialogAction>
                    </AlertDialogFooter>
                </AlertDialogContent>
            </AlertDialog>
        </SettingsDisclosure>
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
    const canInstall = offered?.ready && tenantHttpAvailable(offered);
    const canConfigure = v && tenantHttpAvailable(v);
    const [confirmDialog, setConfirmDialog] = useState<ConfirmState | null>(null);
    const [confirmInput, setConfirmInput] = useState('');

    function openConfirm(dialog: ConfirmState) {
        setConfirmInput('');
        setConfirmDialog(dialog);
    }

    const supportsRetention = a.app === 'test-cases';

    function requestUninstall() {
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
            ...(supportsRetention
                ? [t('You can request a host export separately.', 'Có thể yêu cầu host xuất dữ liệu riêng.')]
                : []),
        ].join('\n');
        openConfirm({
            title: t('Uninstall application?', 'Gỡ ứng dụng?'),
            description: warning,
            confirmLabel: t('Uninstall', 'Gỡ'),
            destructive: true,
            onConfirm: () =>
                send({
                    action: 'uninstall',
                    confirm_installation: b.installation,
                    confirm_projects: a.projects,
                    confirm_records: b.records,
                }),
        });
    }

    return (
        <>
            <SettingsCard
                title={a.name ?? `${a.app.startsWith('sync-') ? 'Sync / ' : ''}${a.app}`}
                badges={
                    <>
                        {b?.enabled ? (
                            <Badge variant="success">{t('Enabled', 'Đang bật')}</Badge>
                        ) : (
                            <Badge>
                                {b ? t('Installed, off', 'Đã cài, đang tắt') : t('Not installed', 'Chưa cài')}
                            </Badge>
                        )}
                        {a.inherited ? (
                            <Badge variant="primary">{t('Inherited from organization', 'Kế thừa từ tổ chức')}</Badge>
                        ) : (
                            a.blocked && <Badge variant="danger">{t('Blocked', 'Đã chặn')}</Badge>
                        )}
                    </>
                }
                description={
                    <>
                        {a.name && a.name !== a.app && (
                            <>
                                <code className="font-mono text-[11px]">{a.app}</code> ·{' '}
                            </>
                        )}
                        {a.publisher} · {project ? t('Project', 'Dự án') : t('Organization', 'Tổ chức')}
                    </>
                }
            >
                <SettingsBody className="text-xs wrap-anywhere">
                    <dl className="grid gap-x-4 gap-y-3 sm:grid-cols-2">
                        <div>
                            <dt className="text-[var(--text-muted)]">{t('Distribution', 'Phân phối')}</dt>
                            <dd className="mt-0.5 text-[var(--text-primary)]">
                                {offered
                                    ? [
                                          offered.version,
                                          runtimeName(offered.runtime),
                                          releaseState(offered.state, vi),
                                      ].join(' · ')
                                    : t('Closed', 'Đã đóng')}
                            </dd>
                        </div>
                        {v && (
                            <div>
                                <dt className="text-[var(--text-muted)]">{t('Installed release', 'Bản đã cài')}</dt>
                                <dd className="mt-0.5 text-[var(--text-primary)]">
                                    {[v.version, runtimeName(v.runtime), releaseState(v.state, vi)].join(' · ')}
                                </dd>
                            </div>
                        )}
                        {b && (
                            <div>
                                <dt className="text-[var(--text-muted)]">
                                    {t('Health · last outcome', 'Sức khỏe · kết quả gần nhất')}
                                </dt>
                                <dd className="mt-0.5 text-[var(--text-primary)]">
                                    {a.health ? releaseState(a.health, vi) : t('No data yet', 'Chưa có dữ liệu')}
                                </dd>
                            </div>
                        )}
                        {(v || offered) && (
                            <div>
                                <dt className="text-[var(--text-muted)]">{t('Requested rights', 'Quyền yêu cầu')}</dt>
                                <dd className="mt-0.5 text-[var(--text-primary)]">
                                    <span className="font-mono text-[11px]">
                                        {(v ?? offered)?.grants.join(', ') || '—'}
                                    </span>
                                </dd>
                            </div>
                        )}
                        {b && (
                            <div className="sm:col-span-2">
                                <dt className="text-[var(--text-muted)]">{t('Approved', 'Đã cấp')}</dt>
                                <dd className="mt-0.5 text-[var(--text-primary)]">
                                    {b.grants.join(', ') || '—'} · {t('By', 'Người duyệt')}: {b.approved_by ?? '—'}
                                    {b.policy !== null && ' · ' + releaseState(b.required ? 'required' : 'default', vi)}
                                </dd>
                            </div>
                        )}
                    </dl>

                    {offered && (!b || a.inherited) && (
                        <OutboundAccess
                            label={t('Offered release', 'Bản phân phối') + ' ' + offered.version}
                            vi={vi}
                            rights={offered.grants}
                            rules={offered.outbound}
                            available={tenantHttpAvailable(offered)}
                        />
                    )}
                    {v && b && (
                        <OutboundAccess
                            label={t('Installed release', 'Bản đã cài') + ' ' + v.version}
                            vi={vi}
                            rights={v.grants}
                            rules={v.outbound}
                            available={tenantHttpAvailable(v)}
                            config={a.inherited ? undefined : b.config}
                        />
                    )}

                    {b && !a.complete && (
                        <SettingsNote icon={AlertTriangle} tone="warning" role="status">
                            {t(
                                'Review version, permissions and required settings.',
                                'Kiểm tra phiên bản, quyền và cấu hình bắt buộc.',
                            )}
                        </SettingsNote>
                    )}
                </SettingsBody>

                {editable && canConfigure && (
                    <Settings key={b.installation + ':' + b.generation} v={v} b={b} send={send} vi={vi} scope={label} />
                )}

                <div className="flex flex-wrap items-center gap-2 border-t border-[var(--border-subtle)] px-5 py-3 empty:hidden">
                    {(!b || a.inherited) && !a.required && (
                        <Button
                            type="button"
                            size="sm"
                            disabled={!canInstall}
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
                                disabled={!b.enabled && (!a.complete || !v.ready || !canConfigure)}
                                onClick={() => send({ action: b.enabled ? 'disable' : 'enable' })}
                            >
                                {b.enabled ? t('Disable', 'Tắt') : t('Enable', 'Bật')}
                            </Button>
                            <Button
                                type="button"
                                size="sm"
                                variant="outline"
                                className="text-[var(--danger-fg)] hover:border-[var(--danger-fg)]/40 hover:bg-[var(--danger-bg)]"
                                onClick={requestUninstall}
                            >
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
                    <>
                        <SettingsGroup
                            title={t('Data regions', 'Vùng dữ liệu')}
                            description={
                                supportsRetention
                                    ? t(
                                          'Data is kept until explicitly purged. Backup retention is separate. The host must verify export and purge requests.',
                                          'Dữ liệu được giữ đến khi xác nhận xóa. Bản sao lưu có thời hạn riêng. Host phải kiểm tra yêu cầu xuất và xóa.',
                                      )
                                    : t('Data is retained after uninstall.', 'Dữ liệu được giữ lại sau khi gỡ.')
                            }
                        >
                            {null}
                        </SettingsGroup>
                        <SettingsRows>
                            {a.regions.map((r) => {
                                const region = regionClaim(r);
                                // Mirrors the host’s additive Test Cases v1 ↔ v2 restore rule.
                                const additive =
                                    a.app === 'test-cases' &&
                                    (offered?.schema === 1 || offered?.schema === 2) &&
                                    (r.schema_version === 1 || r.schema_version === 2);
                                return (
                                    <SettingsRow
                                        key={r.id}
                                        title={`#${r.id}`}
                                        meta={
                                            <>
                                                <Badge variant={statusBadgeVariant(r.state)}>
                                                    {releaseState(r.state, vi)}
                                                </Badge>
                                                {r.operation && (
                                                    <Badge variant="warning">{releaseState(r.operation, vi)}</Badge>
                                                )}
                                            </>
                                        }
                                        description={
                                            <>
                                                {r.records} {t('records', 'dòng')} · {t('Schema', 'Lược đồ')}{' '}
                                                {r.schema_version}
                                            </>
                                        }
                                        actions={
                                            <>
                                                {r.operation ? (
                                                    <>
                                                        {a.app === 'test-cases' &&
                                                            r.request_id &&
                                                            r.status === 'pending' &&
                                                            (r.operation === 'export' || r.operation === 'purge') && (
                                                                <TestCasesRetention
                                                                    key={r.request_id}
                                                                    request={r.request_id}
                                                                    operation={r.operation}
                                                                    label={
                                                                        label + ' / #' + r.id + ' (' + r.records + ')'
                                                                    }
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
                                                        {supportsRetention &&
                                                            ['retained', 'attached'].includes(r.state) && (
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
                                                                            !canInstall ||
                                                                            (!additive &&
                                                                                offered.schema !== r.schema_version) ||
                                                                            offered.kv !== r.kv_version
                                                                        }
                                                                        onClick={() =>
                                                                            send({ action: 'install', restore: region })
                                                                        }
                                                                    >
                                                                        {t(
                                                                            'Restore disabled',
                                                                            'Khôi phục ở trạng thái tắt',
                                                                        )}
                                                                    </Button>
                                                                )}
                                                                {supportsRetention && (
                                                                    <Button
                                                                        type="button"
                                                                        size="sm"
                                                                        variant="outline"
                                                                        className="text-[var(--danger-fg)] hover:border-[var(--danger-fg)]/40 hover:bg-[var(--danger-bg)]"
                                                                        onClick={() => {
                                                                            const confirm =
                                                                                label +
                                                                                ' #' +
                                                                                r.id +
                                                                                ' (' +
                                                                                r.records +
                                                                                ')';
                                                                            openConfirm({
                                                                                title: t(
                                                                                    'Request data purge?',
                                                                                    'Yêu cầu xóa dữ liệu?',
                                                                                ),
                                                                                description:
                                                                                    t(
                                                                                        'Export first if needed. To request a purge, type: ',
                                                                                        'Hãy xuất trước nếu cần. Để yêu cầu xóa, nhập: ',
                                                                                    ) + confirm,
                                                                                confirmLabel: t(
                                                                                    'Request purge',
                                                                                    'Yêu cầu xóa dữ liệu',
                                                                                ),
                                                                                destructive: true,
                                                                                requireText: confirm,
                                                                                onConfirm: () =>
                                                                                    send({ action: 'purge', region }),
                                                                            });
                                                                        }}
                                                                    >
                                                                        {t('Request purge', 'Yêu cầu xóa dữ liệu')}
                                                                    </Button>
                                                                )}
                                                            </>
                                                        )}
                                                    </>
                                                )}
                                            </>
                                        }
                                    />
                                );
                            })}
                        </SettingsRows>
                    </>
                )}
            </SettingsCard>

            <AlertDialog open={confirmDialog !== null} onOpenChange={(open) => !open && setConfirmDialog(null)}>
                <AlertDialogContent>
                    <AlertDialogHeader>
                        <AlertDialogTitle className="flex items-center gap-2">
                            {confirmDialog?.destructive && <Trash2 className="size-4 text-[var(--danger-fg)]" />}
                            <span>{confirmDialog?.title}</span>
                        </AlertDialogTitle>
                        <AlertDialogDescription className="whitespace-pre-line">
                            {confirmDialog?.description}
                        </AlertDialogDescription>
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

export function ManagedApps({
    projects,
    org,
    sync = false,
    mode,
    onChanged,
}: {
    projects: Project[];
    org: number;
    sync?: boolean;
    mode?: 'all' | 'apps' | 'sync';
    onChanged?: () => void;
}) {
    const { locale } = useTranslation();
    const vi = locale === 'vi';
    const t = local(vi);
    const resolvedMode = mode ?? (sync ? 'sync' : 'all');
    const [kindFilter, setKindFilter] = useState<'all' | 'apps' | 'sync'>('all');
    const [project, setProject] = useState<number | null>(null);
    const [epoch, setEpoch] = useState(0);
    const [busy, setBusy] = useState(false);
    const [failed, setFailed] = useState(false);
    const catalog = useManagedAppCatalog(org, project, epoch, resolvedMode !== 'sync');
    const data = catalog.data;
    const allApps = data?.apps;
    const syncCount = allApps?.filter((a) => !!a.sync).length ?? 0;
    const privateCount = allApps ? allApps.length - syncCount : 0;
    const activeFilter = resolvedMode === 'all' ? kindFilter : resolvedMode;
    const apps = allApps?.filter((a) => (activeFilter === 'all' ? true : activeFilter === 'sync' ? !!a.sync : !a.sync));
    const showsSync = resolvedMode === 'sync' || (resolvedMode === 'all' && kindFilter !== 'apps');
    async function send(a: ManagedApp, change: Record<string, unknown>) {
        if (!data || busy) return;
        setBusy(true);
        try {
            await sendAppCommand(path, tenantPayload(data, a, change));
            setFailed(false);
            setEpoch((x) => x + 1);
            onChanged?.();
        } catch {
            setFailed(true);
        } finally {
            setBusy(false);
        }
    }
    return (
        <fieldset className="m-0 min-w-0 space-y-6 border-0 p-0" disabled={busy}>
            <SettingsCard
                title={
                    resolvedMode === 'sync'
                        ? 'Sync'
                        : resolvedMode === 'apps'
                          ? t('Private apps', 'Ứng dụng riêng')
                          : t('Managed & Sync Apps', 'Ứng dụng quản lý & Đồng bộ')
                }
                description={
                    resolvedMode === 'sync'
                        ? t(
                              'Check the source and local destination. Install, approve sync:read, set source_verified to Yes, then enable. Reconnect and preview again after access changes.',
                              'Kiểm tra nguồn và đích nội bộ. Cài, cấp sync:read, chọn Có cho source_verified rồi bật. Khi đổi quyền hãy kết nối lại và xem trước lần nữa.',
                          )
                        : resolvedMode === 'apps'
                          ? t(
                                'Install, configure, and manage system-approved private apps for your organization or specific projects.',
                                'Cài đặt, cấu hình và quản lý các ứng dụng riêng đã được hệ thống duyệt theo tổ chức hoặc từng dự án.',
                            )
                          : t(
                                'Install, configure, and manage system-approved apps and sync connectors (Redmine, Jira, etc.) for your organization or specific projects.',
                                'Cài đặt, cấu hình và quản lý các ứng dụng đã duyệt và trình kết nối đồng bộ (Redmine, Jira, …) theo tổ chức hoặc từng dự án.',
                            )
                }
                action={
                    <>
                        <div className="flex items-center gap-2">
                            <Label
                                htmlFor={`managed-scope-${resolvedMode}`}
                                className="text-xs whitespace-nowrap text-[var(--text-muted)]"
                            >
                                {t('Manage scope', 'Phạm vi quản lý')}
                            </Label>
                            <Select
                                value={project === null ? '__org__' : String(project)}
                                onValueChange={(val) => setProject(val === '__org__' ? null : Number(val))}
                                disabled={busy}
                            >
                                <SelectTrigger
                                    id={`managed-scope-${resolvedMode}`}
                                    className="h-8 w-48 max-w-full text-xs"
                                >
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    <SelectItem value="__org__">{t('Organization', 'Tổ chức')}</SelectItem>
                                    {projects.map((p) => (
                                        <SelectItem key={p.id} value={String(p.id)}>
                                            {p.key} · {p.name}
                                        </SelectItem>
                                    ))}
                                </SelectContent>
                            </Select>
                        </div>
                        <Button
                            type="button"
                            size="sm"
                            variant="outline"
                            disabled={busy}
                            onClick={() => setEpoch((x) => x + 1)}
                        >
                            <RefreshCw className="size-3.5" />
                            {t('Reload', 'Tải lại')}
                        </Button>
                    </>
                }
            >
                <SettingsBody className="empty:hidden">
                    {resolvedMode === 'all' && allApps && allApps.length > 0 && syncCount > 0 && (
                        <div className="flex flex-wrap items-center gap-1.5" data-testid="managed-apps-kind-filter">
                            <Button
                                aria-pressed={kindFilter === 'all'}
                                type="button"
                                size="sm"
                                variant={kindFilter === 'all' ? 'default' : 'outline'}
                                onClick={() => setKindFilter('all')}
                            >
                                {t('All', 'Tất cả')} ({allApps.length})
                            </Button>
                            <Button
                                aria-pressed={kindFilter === 'sync'}
                                type="button"
                                size="sm"
                                variant={kindFilter === 'sync' ? 'default' : 'outline'}
                                onClick={() => setKindFilter('sync')}
                            >
                                {t('Sync connectors', 'Đồng bộ (Sync)')} ({syncCount})
                            </Button>
                            {privateCount > 0 && (
                                <Button
                                    aria-pressed={kindFilter === 'apps'}
                                    type="button"
                                    size="sm"
                                    variant={kindFilter === 'apps' ? 'default' : 'outline'}
                                    onClick={() => setKindFilter('apps')}
                                >
                                    {t('Private apps', 'Ứng dụng riêng')} ({privateCount})
                                </Button>
                            )}
                        </div>
                    )}

                    {showsSync && !!data?.unlinked_sync && (
                        <SettingsNote icon={AlertTriangle} tone="warning" role="alert">
                            {t(
                                'Unlinked connections retained. Reconcile before use:',
                                'Kết nối cũ chưa liên kết, cần đối soát trước khi dùng:',
                            )}{' '}
                            {data.unlinked_sync}
                        </SettingsNote>
                    )}
                    {(failed || catalog.failed) && (
                        <SettingsNote icon={ShieldAlert} tone="danger" role="alert">
                            {t(
                                'Check permissions, required fields and current state. Reload before retrying.',
                                'Kiểm tra quyền, thông tin bắt buộc và trạng thái. Tải lại trước khi thử lại.',
                            )}
                        </SettingsNote>
                    )}
                    {data && catalog.fresh && (
                        <DevelopmentApps
                            data={data}
                            org={org}
                            project={project}
                            sync={resolvedMode === 'sync'}
                            vi={vi}
                            reload={() => setEpoch((n) => n + 1)}
                        />
                    )}
                </SettingsBody>
                {apps?.length === 0 && (
                    <SettingsEmpty>
                        {t('No releases are available in this scope.', 'Chưa có phiên bản cho phạm vi này.')}
                    </SettingsEmpty>
                )}
            </SettingsCard>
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
    const { data, failed } = useManagedAppCatalog(org, null, 0);
    return (
        <SettingsCard title={t('Private app activity', 'Lịch sử ứng dụng riêng')} count={data?.runs.length}>
            {failed && (
                <SettingsBody>
                    <SettingsNote icon={ShieldAlert} tone="danger" role="alert">
                        {t('Unable to load activity.', 'Không tải được lịch sử.')}
                    </SettingsNote>
                </SettingsBody>
            )}
            {data?.runs.length === 0 && <SettingsEmpty>{t('No runs yet.', 'Chưa có lượt chạy.')}</SettingsEmpty>}
            {data && data.runs.length > 0 && (
                <SettingsTable className="[&_table]:min-w-[36rem]">
                    <table>
                        <thead>
                            <tr>
                                <th>#</th>
                                <th>{t('App', 'Ứng dụng')}</th>
                                <th>{t('Scope', 'Phạm vi')}</th>
                                <th>{t('Status', 'Trạng thái')}</th>
                                <th className="text-right">{t('Duration', 'Thời gian')}</th>
                                <th className="text-right">{t('Bytes', 'Dung lượng')}</th>
                            </tr>
                        </thead>
                        <tbody>
                            {data.runs.map((r) => (
                                <tr key={r.id}>
                                    <td className="font-mono text-xs text-[var(--text-muted)]">#{r.id}</td>
                                    <td className="font-medium">
                                        {r.app}{' '}
                                        <span className="font-mono text-[11px] text-[var(--text-muted)]">
                                            {r.version}
                                        </span>
                                    </td>
                                    <td className="text-[var(--text-secondary)]">
                                        {r.scope || t('Organization', 'Tổ chức')}
                                    </td>
                                    <td>
                                        <Badge variant={statusBadgeVariant(r.status)}>
                                            {releaseState(r.status, vi)}
                                        </Badge>
                                    </td>
                                    <td className="text-right font-mono text-xs text-[var(--text-secondary)]">
                                        {r.elapsed_ms ?? '—'} ms
                                    </td>
                                    <td className="text-right font-mono text-xs text-[var(--text-secondary)]">
                                        {r.consumed_bytes} B
                                    </td>
                                </tr>
                            ))}
                        </tbody>
                    </table>
                </SettingsTable>
            )}
        </SettingsCard>
    );
}
