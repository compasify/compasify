import { router } from '@inertiajs/react';
import { useId, useState } from 'react';
import { toast } from 'sonner';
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
import { Dialog, DialogContent, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { useTranslation } from '@/i18n';
import { buildJsonHeaders } from '@/lib/http';
import type {
    ConfluenceAuthMode,
    ConfluenceConnectionReportDto,
    ConfluenceEnvDefaultsDto,
    ConfluenceInstanceDto,
    ConfluenceSpaceDto,
} from '@/types/enterprise-integrations';
import { BookOpen, Download, FolderGit2, Play, Plus } from 'lucide-react';
import {
    SettingsCard,
    SettingsField,
    SettingsNote,
    SettingsRow,
    SettingsRows,
} from '@/components/settings/SettingsPrimitives';
import {
    ConnectionControls,
    ConnectionDetails,
    ConnectionReport,
    FormActions,
    FormSwitch,
    FormSwitches,
    stateLabel,
} from '@/components/integrations/ConnectionParts';
import { Button } from '@/components/ui/button';
import { Textarea } from '@/components/ui/textarea';
import { Input } from '@/components/ui/input';
import { EmptyState } from '@/components/empty/EmptyState';

export function ConfluenceTab({
    instances,
    envDefaults,
}: {
    instances: ConfluenceInstanceDto[];
    envDefaults: ConfluenceEnvDefaultsDto | null;
}) {
    const { t } = useTranslation();
    const id = useId();

    const [formOpen, setFormOpen] = useState(false);
    const [editing, setEditing] = useState<ConfluenceInstanceDto | null>(null);
    const [saving, setSaving] = useState(false);

    const [name, setName] = useState('Enterprise Confluence');
    const [baseUrl, setBaseUrl] = useState('');
    const [authMode, setAuthMode] = useState<ConfluenceAuthMode>('pat');
    const [username, setUsername] = useState('');
    const [token, setToken] = useState('');
    const [customCaPem, setCustomCaPem] = useState('');
    const [allowInsecureTls, setAllowInsecureTls] = useState(false);
    const [ssrfAllowlistText, setSsrfAllowlistText] = useState('');
    const [isActive, setIsActive] = useState(true);
    const [useEnvDefaults, setUseEnvDefaults] = useState(false);

    const [busyId, setBusyId] = useState<number | null>(null);
    const [reports, setReports] = useState<Record<number, ConfluenceConnectionReportDto>>({});
    const [spacesByInstance, setSpacesByInstance] = useState<Record<number, ConfluenceSpaceDto[]>>({});
    const [deleteTarget, setDeleteTarget] = useState<ConfluenceInstanceDto | null>(null);
    const [formError, setFormError] = useState<string | null>(null);

    const openCreate = () => {
        setEditing(null);
        setFormError(null);
        setName('Enterprise Confluence');
        setBaseUrl('');
        setAuthMode('pat');
        setUsername('');
        setToken('');
        setCustomCaPem('');
        setAllowInsecureTls(false);
        setSsrfAllowlistText('');
        setIsActive(true);
        setUseEnvDefaults(false);
        setFormOpen(true);
    };

    const openEdit = (inst: ConfluenceInstanceDto) => {
        setEditing(inst);
        setFormError(null);
        setName(inst.name);
        setBaseUrl(inst.base_url);
        setAuthMode((inst.auth_mode === 'basic' ? 'basic' : 'pat') as ConfluenceAuthMode);
        setUsername(inst.username ?? '');
        setToken('');
        setCustomCaPem(inst.custom_ca_pem ?? '');
        setAllowInsecureTls(Boolean(inst.allow_insecure_tls));
        setSsrfAllowlistText((inst.ssrf_allowlist ?? []).join('\n'));
        setIsActive(Boolean(inst.is_active));
        setUseEnvDefaults(false);
        setFormOpen(true);
    };

    const loadEnvDefaults = () => {
        if (!envDefaults || !envDefaults.configured) {
            toast.info(t('enterpriseIntegrations.confluence.envNotConfigured'));
            return;
        }
        if (envDefaults.url) setBaseUrl(envDefaults.url);
        if (envDefaults.auth_mode === 'basic' || envDefaults.auth_mode === 'pat') {
            setAuthMode(envDefaults.auth_mode as ConfluenceAuthMode);
        }
        if (envDefaults.username !== undefined) {
            setUsername(envDefaults.username ?? '');
        }
        if (typeof envDefaults.allow_insecure_tls === 'boolean') {
            setAllowInsecureTls(envDefaults.allow_insecure_tls);
        }
        if (envDefaults.ssrf_allowlist && envDefaults.ssrf_allowlist.length > 0) {
            setSsrfAllowlistText(envDefaults.ssrf_allowlist.join('\n'));
        }
        setUseEnvDefaults(true);
        toast.success(t('enterpriseIntegrations.confluence.envDefaultsLoaded'));
    };

    const submitForm = (e: React.FormEvent) => {
        e.preventDefault();
        const ssrfAllowlist = ssrfAllowlistText
            .split(/\r?\n|,/)
            .map((s) => s.trim())
            .filter(Boolean);

        const payload: Record<string, unknown> = {
            name: name.trim(),
            base_url: baseUrl.trim(),
            auth_mode: authMode,
            username: username.trim() || null,
            custom_ca_pem: customCaPem.trim() || null,
            allow_insecure_tls: allowInsecureTls,
            ssrf_allowlist: ssrfAllowlist,
            is_active: isActive,
            use_env_defaults: useEnvDefaults,
        };
        if (token !== '') {
            payload.token = token;
        }

        setSaving(true);
        setFormError(null);
        const onError = (errors: Record<string, string | undefined>) => {
            const first = Object.values(errors)[0];
            const msg = typeof first === 'string' ? first : t('errors.serverErrorTitle');
            setFormError(msg);
            toast.error(msg);
        };
        if (editing) {
            router.patch(`/admin/confluence-instances/${editing.id}`, payload as never, {
                preserveScroll: true,
                onFinish: () => setSaving(false),
                onSuccess: () => {
                    setToken('');
                    setFormOpen(false);
                },
                onError,
            });
        } else {
            router.post('/admin/confluence-instances', payload as never, {
                preserveScroll: true,
                onFinish: () => setSaving(false),
                onSuccess: () => {
                    setToken('');
                    setFormOpen(false);
                },
                onError,
            });
        }
    };

    const testConnection = async (inst: ConfluenceInstanceDto) => {
        setBusyId(inst.id);
        try {
            const res = await fetch(`/admin/confluence-instances/${inst.id}/test-connection`, {
                method: 'POST',
                headers: buildJsonHeaders(),
            });
            const data = (await res.json().catch(() => null)) as
                | ConfluenceConnectionReportDto
                | { message?: string }
                | null;
            if (res.ok && data && 'reachable' in data) {
                setReports((prev) => ({ ...prev, [inst.id]: data }));
                if (data.reachable && data.authenticated) {
                    toast.success(`${inst.name}: ${t('enterpriseIntegrations.confluence.connectionOk')}`);
                } else {
                    toast.error(
                        `${inst.name}: ${data.message || t('enterpriseIntegrations.confluence.connectionFailed')}`,
                    );
                }
            } else {
                const msg =
                    data && 'message' in data && data.message
                        ? data.message
                        : t('enterpriseIntegrations.confluence.connectionFailed');
                toast.error(msg);
            }
        } catch {
            toast.error(t('enterpriseIntegrations.confluence.connectionFailed'));
        } finally {
            setBusyId(null);
        }
    };

    const loadSpaces = async (inst: ConfluenceInstanceDto) => {
        setBusyId(inst.id);
        try {
            const res = await fetch(`/admin/confluence-instances/${inst.id}/spaces`, {
                headers: { Accept: 'application/json' },
            });
            const data = (await res.json().catch(() => null)) as
                | ConfluenceSpaceDto[]
                | { spaces?: ConfluenceSpaceDto[]; message?: string }
                | null;
            if (res.ok && data) {
                const list = Array.isArray(data) ? data : (data.spaces ?? []);
                setSpacesByInstance((prev) => ({ ...prev, [inst.id]: list }));
                toast.success(t('enterpriseIntegrations.confluence.spacesLoaded', { count: list.length }));
            } else {
                const msg =
                    data && !Array.isArray(data) && data.message
                        ? data.message
                        : t('enterpriseIntegrations.confluence.connectionFailed');
                toast.error(msg);
            }
        } catch {
            toast.error(t('enterpriseIntegrations.confluence.connectionFailed'));
        } finally {
            setBusyId(null);
        }
    };

    const confirmDelete = () => {
        if (!deleteTarget) return;
        router.delete(`/admin/confluence-instances/${deleteTarget.id}`, {
            preserveScroll: true,
            onFinish: () => setDeleteTarget(null),
            onError: (errors) => {
                const first = Object.values(errors)[0];
                toast.error(typeof first === 'string' ? first : t('errors.serverErrorTitle'));
            },
        });
    };

    return (
        <div className="space-y-6" data-testid="hub-confluence-panel">
            {instances.length === 0 ? (
                <EmptyState
                    variant="generic"
                    title={t('enterpriseIntegrations.confluence.empty')}
                    description={t('integrations.connections.confluenceHint')}
                    actionLabel={t('enterpriseIntegrations.confluence.addInstance')}
                    onAction={openCreate}
                />
            ) : (
                <SettingsCard
                    title={t('integrations.connections.confluence')}
                    count={instances.length}
                    action={
                        <Button
                            type="button"
                            size="sm"
                            className="max-sm:h-11"
                            onClick={openCreate}
                            data-testid="add-confluence-instance-btn"
                        >
                            <Plus className="mr-1.5 h-4 w-4" />
                            {t('enterpriseIntegrations.confluence.addInstance')}
                        </Button>
                    }
                >
                    <SettingsRows>
                        {instances.map((inst) => {
                            const report = reports[inst.id];
                            const spaces = spacesByInstance[inst.id];
                            const busy = busyId === inst.id;
                            return (
                                <SettingsRow
                                    key={inst.id}
                                    data-testid={`confluence-instance-card-${inst.id}`}
                                    icon={BookOpen}
                                    title={inst.name}
                                    meta={
                                        <span className="text-xs font-normal text-[var(--text-muted)]">
                                            {inst.auth_mode === 'basic'
                                                ? t('integrations.connections.authBasic')
                                                : t('integrations.connections.authPat')}
                                        </span>
                                    }
                                    description={
                                        <>
                                            <span className="font-mono">{inst.base_url}</span>
                                            {inst.username && ` · ${inst.username}`}
                                        </>
                                    }
                                    inactive={!inst.is_active}
                                    actions={
                                        <ConnectionControls
                                            name={inst.name}
                                            active={Boolean(inst.is_active)}
                                            busy={busy}
                                            menu={[
                                                {
                                                    key: 'spaces',
                                                    label: t('enterpriseIntegrations.confluence.browseSpaces'),
                                                    icon: FolderGit2,
                                                    testId: `browse-confluence-spaces-btn-${inst.id}`,
                                                    onSelect: () => void loadSpaces(inst),
                                                },
                                            ]}
                                            onEdit={() => openEdit(inst)}
                                            onDelete={() => setDeleteTarget(inst)}
                                        >
                                            <Button
                                                type="button"
                                                size="sm"
                                                variant="outline"
                                                className="max-sm:h-11"
                                                disabled={busy}
                                                onClick={() => void testConnection(inst)}
                                                data-testid={`test-confluence-btn-${inst.id}`}
                                            >
                                                <Play className="mr-1.5 h-3.5 w-3.5" />
                                                {t('enterpriseIntegrations.confluence.testConnection')}
                                            </Button>
                                        </ConnectionControls>
                                    }
                                >
                                    <ConnectionDetails>
                                        <p>
                                            {t('enterpriseIntegrations.confluence.lastTested')}:{' '}
                                            {inst.last_tested_at
                                                ? new Date(inst.last_tested_at).toLocaleString()
                                                : t('enterpriseIntegrations.confluence.neverTested')}
                                            {inst.last_status && ` · ${stateLabel(t, inst.last_status)}`}
                                        </p>
                                        {report && (
                                            <ConnectionReport
                                                data-testid={`confluence-report-${inst.id}`}
                                                ok={report.reachable && report.authenticated}
                                                message={report.message}
                                                facts={`${report.latency_ms} ms · ${t('enterpriseIntegrations.confluence.spaceCount', { count: report.space_count })}`}
                                            />
                                        )}
                                        {spaces && (
                                            <ul className="flex flex-wrap gap-x-4 gap-y-1 pt-1">
                                                {spaces.map((sp) => (
                                                    <li key={sp.key} className="wrap-anywhere">
                                                        <span className="mr-1.5 font-mono text-[var(--text-secondary)]">
                                                            {sp.key}
                                                        </span>
                                                        {sp.name}
                                                    </li>
                                                ))}
                                            </ul>
                                        )}
                                    </ConnectionDetails>
                                </SettingsRow>
                            );
                        })}
                    </SettingsRows>
                </SettingsCard>
            )}
            <Dialog open={formOpen} onOpenChange={setFormOpen}>
                <DialogContent
                    className="max-w-xl"
                    header={
                        <DialogHeader>
                            <DialogTitle>
                                {editing
                                    ? t('enterpriseIntegrations.confluence.editInstance')
                                    : t('enterpriseIntegrations.confluence.addInstance')}
                            </DialogTitle>
                        </DialogHeader>
                    }
                >
                    {Boolean(envDefaults?.configured && envDefaults.url) && (
                        <div className="pb-4">
                            <Button
                                className="max-sm:h-11"
                                type="button"
                                size="sm"
                                variant="outline"
                                onClick={loadEnvDefaults}
                                data-testid="load-confluence-env-defaults-btn"
                            >
                                <Download className="mr-1.5 h-3.5 w-3.5" />
                                {t('enterpriseIntegrations.confluence.loadEnvDefaults')}
                            </Button>
                        </div>
                    )}

                    <form onSubmit={submitForm} className="space-y-4">
                        {formError && (
                            <SettingsNote role="alert" tone="danger">
                                {formError}
                            </SettingsNote>
                        )}
                        <div className="grid gap-3 sm:grid-cols-2">
                            <SettingsField id={`${id}-name`} label={t('enterpriseIntegrations.confluence.name')}>
                                <Input
                                    id={`${id}-name`}
                                    value={name}
                                    onChange={(e) => setName(e.target.value)}
                                    required
                                />
                            </SettingsField>
                            <SettingsField id={`${id}-baseUrl`} label={t('enterpriseIntegrations.confluence.baseUrl')}>
                                <Input
                                    id={`${id}-baseUrl`}
                                    value={baseUrl}
                                    onChange={(e) => setBaseUrl(e.target.value)}
                                    placeholder="https://confluence.example.com/"
                                    required
                                />
                            </SettingsField>
                            <SettingsField
                                id={`${id}-authMode`}
                                label={t('enterpriseIntegrations.confluence.authMode')}
                            >
                                <Select
                                    value={authMode}
                                    onValueChange={(val) => setAuthMode(val as ConfluenceAuthMode)}
                                >
                                    <SelectTrigger id={`${id}-authMode`}>
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        <SelectItem value="pat">
                                            {t('enterpriseIntegrations.confluence.authPat')}
                                        </SelectItem>
                                        <SelectItem value="basic">
                                            {t('enterpriseIntegrations.confluence.authBasic')}
                                        </SelectItem>
                                    </SelectContent>
                                </Select>
                            </SettingsField>
                            {authMode === 'basic' && (
                                <SettingsField
                                    id={`${id}-username`}
                                    label={t('enterpriseIntegrations.confluence.username')}
                                >
                                    <Input
                                        id={`${id}-username`}
                                        value={username}
                                        onChange={(e) => setUsername(e.target.value)}
                                        placeholder="service-user"
                                    />
                                </SettingsField>
                            )}
                            <SettingsField
                                id={`${id}-token`}
                                label={t('enterpriseIntegrations.confluence.token')}
                                className="sm:col-span-2"
                            >
                                <Input
                                    id={`${id}-token`}
                                    type="password"
                                    value={token}
                                    onChange={(e) => setToken(e.target.value)}
                                    placeholder={
                                        editing?.has_token || (useEnvDefaults && envDefaults?.has_token)
                                            ? t('enterpriseIntegrations.confluence.tokenSavedHint')
                                            : t('enterpriseIntegrations.confluence.tokenPlaceholder')
                                    }
                                />
                            </SettingsField>
                        </div>

                        <SettingsField
                            id={`${id}-ssrfAllowlist`}
                            label={t('enterpriseIntegrations.confluence.ssrfAllowlist')}
                        >
                            <Textarea
                                id={`${id}-ssrfAllowlist`}
                                rows={2}
                                value={ssrfAllowlistText}
                                onChange={(e) => setSsrfAllowlistText(e.target.value)}
                                placeholder="confluence.example.com&#10;10.0.0.0/8"
                                className="font-mono text-xs"
                            />
                        </SettingsField>

                        <SettingsField
                            id={`${id}-customCaPem`}
                            label={t('enterpriseIntegrations.confluence.customCaPem')}
                        >
                            <Textarea
                                id={`${id}-customCaPem`}
                                rows={3}
                                value={customCaPem}
                                onChange={(e) => setCustomCaPem(e.target.value)}
                                placeholder="-----BEGIN CERTIFICATE-----"
                                className="font-mono text-xs"
                            />
                        </SettingsField>

                        <FormSwitches>
                            <FormSwitch
                                label={t('enterpriseIntegrations.confluence.allowInsecureTls')}
                                checked={allowInsecureTls}
                                onCheckedChange={setAllowInsecureTls}
                            />
                            <FormSwitch label={t('common.enabled')} checked={isActive} onCheckedChange={setIsActive} />
                        </FormSwitches>

                        <FormActions onCancel={() => setFormOpen(false)}>
                            <Button type="submit" disabled={saving} data-testid="save-confluence-instance-btn">
                                {saving ? t('common.saving') : t('common.save')}
                            </Button>
                        </FormActions>
                    </form>
                </DialogContent>
            </Dialog>

            <AlertDialog open={Boolean(deleteTarget)} onOpenChange={(o) => !o && setDeleteTarget(null)}>
                <AlertDialogContent>
                    <AlertDialogHeader>
                        <AlertDialogTitle>{t('enterpriseIntegrations.confluence.deleteTitle')}</AlertDialogTitle>
                        <AlertDialogDescription>
                            {t('enterpriseIntegrations.confluence.deleteDesc', { name: deleteTarget?.name ?? '' })}
                        </AlertDialogDescription>
                    </AlertDialogHeader>
                    <AlertDialogFooter>
                        <AlertDialogCancel>{t('common.cancel')}</AlertDialogCancel>
                        <AlertDialogAction onClick={confirmDelete}>{t('common.delete')}</AlertDialogAction>
                    </AlertDialogFooter>
                </AlertDialogContent>
            </AlertDialog>
        </div>
    );
}
