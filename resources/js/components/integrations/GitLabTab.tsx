import { router } from '@inertiajs/react';
import { useId, useState } from 'react';
import { toast } from 'sonner';
import { GitLabUserLinksDialog } from '@/components/integrations/GitLabUserLinksDialog';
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
    GitLabAuthMode,
    GitLabConnectionReportDto,
    GitLabEnvDefaultsDto,
    GitLabGroupDto,
    GitLabInstanceDto,
    GitLabProjectDto,
} from '@/types/enterprise-integrations';
import { Download, ExternalLink, FolderGit2, GitBranch, KeyRound, Play, Plus, Users } from 'lucide-react';
import {
    SettingsCard,
    SettingsField,
    SettingsNote,
    SettingsRow,
    SettingsRows,
} from '@/components/settings/SettingsPrimitives';
import {
    AddressLine,
    ConnectionControls,
    ConnectionDetails,
    ConnectionReport,
    FormActions,
    FormSwitch,
    FormSwitches,
    type ConnectionMenuItem,
} from '@/components/integrations/ConnectionParts';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Textarea } from '@/components/ui/textarea';
import { Input } from '@/components/ui/input';
import { EmptyState } from '@/components/empty/EmptyState';

export function GitLabTab({
    instances,
    envDefaults,
}: {
    instances: GitLabInstanceDto[];
    envDefaults: GitLabEnvDefaultsDto | null;
}) {
    const { t } = useTranslation();
    const id = useId();

    const [formOpen, setFormOpen] = useState(false);
    const [editing, setEditing] = useState<GitLabInstanceDto | null>(null);
    const [saving, setSaving] = useState(false);

    const [name, setName] = useState('Enterprise GitLab');
    const [baseUrl, setBaseUrl] = useState('');
    const [authMode, setAuthMode] = useState<GitLabAuthMode>('pat');
    const [token, setToken] = useState('');
    const [webhookSecret, setWebhookSecret] = useState('');
    const [oauthClientId, setOauthClientId] = useState('');
    const [oauthClientSecret, setOauthClientSecret] = useState('');
    const [customCaPem, setCustomCaPem] = useState('');
    const [allowInsecureTls, setAllowInsecureTls] = useState(false);
    const [ssrfAllowlistText, setSsrfAllowlistText] = useState('');
    const [isActive, setIsActive] = useState(true);
    const [useEnvDefaults, setUseEnvDefaults] = useState(false);

    const [busyId, setBusyId] = useState<number | null>(null);
    const [reports, setReports] = useState<Record<number, GitLabConnectionReportDto>>({});
    const [browseData, setBrowseData] = useState<
        Record<number, { groups: GitLabGroupDto[]; projects: GitLabProjectDto[] }>
    >({});
    const [deleteTarget, setDeleteTarget] = useState<GitLabInstanceDto | null>(null);
    const [formError, setFormError] = useState<string | null>(null);
    const [linkTarget, setLinkTarget] = useState<GitLabInstanceDto | null>(null);

    const openCreate = () => {
        setEditing(null);
        setFormError(null);
        setName('Enterprise GitLab');
        setBaseUrl('');
        setAuthMode('pat');
        setToken('');
        setWebhookSecret('');
        setOauthClientId('');
        setOauthClientSecret('');
        setCustomCaPem('');
        setAllowInsecureTls(false);
        setSsrfAllowlistText('');
        setIsActive(true);
        setUseEnvDefaults(false);
        setFormOpen(true);
    };

    const openEdit = (inst: GitLabInstanceDto) => {
        setEditing(inst);
        setFormError(null);
        setName(inst.name);
        setBaseUrl(inst.base_url);
        setAuthMode((inst.auth_mode === 'oauth' ? 'oauth' : 'pat') as GitLabAuthMode);
        setToken('');
        setWebhookSecret('');
        setOauthClientId(inst.oauth_client_id ?? '');
        setOauthClientSecret('');
        setCustomCaPem(inst.custom_ca_pem ?? '');
        setAllowInsecureTls(Boolean(inst.allow_insecure_tls));
        setSsrfAllowlistText((inst.ssrf_allowlist ?? []).join('\n'));
        setIsActive(Boolean(inst.is_active));
        setUseEnvDefaults(false);
        setFormOpen(true);
    };

    const loadEnvDefaults = () => {
        if (!envDefaults || !envDefaults.configured) {
            toast.info(t('enterpriseIntegrations.gitlab.envNotConfigured'));
            return;
        }
        if (envDefaults.base_url) setBaseUrl(envDefaults.base_url);
        if (typeof envDefaults.allow_insecure_tls === 'boolean') {
            setAllowInsecureTls(envDefaults.allow_insecure_tls);
        }
        if (envDefaults.ssrf_allowlist && envDefaults.ssrf_allowlist.length > 0) {
            setSsrfAllowlistText(envDefaults.ssrf_allowlist.join('\n'));
        }
        setUseEnvDefaults(true);
        toast.success(t('enterpriseIntegrations.gitlab.envDefaultsLoaded'));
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
            oauth_client_id: oauthClientId.trim() || null,
            custom_ca_pem: customCaPem.trim() || null,
            allow_insecure_tls: allowInsecureTls,
            ssrf_allowlist: ssrfAllowlist,
            is_active: isActive,
            use_env_defaults: useEnvDefaults,
        };
        if (token !== '') payload.token = token;
        if (webhookSecret !== '') payload.webhook_secret = webhookSecret;
        if (oauthClientSecret !== '') payload.oauth_client_secret = oauthClientSecret;

        setSaving(true);
        setFormError(null);
        const onError = (errors: Record<string, string | undefined>) => {
            const first = Object.values(errors)[0];
            const msg = typeof first === 'string' ? first : t('errors.serverErrorTitle');
            setFormError(msg);
            toast.error(msg);
        };
        if (editing) {
            router.patch(`/admin/gitlab-instances/${editing.id}`, payload as never, {
                preserveScroll: true,
                onFinish: () => setSaving(false),
                onSuccess: () => {
                    setToken('');
                    setWebhookSecret('');
                    setOauthClientSecret('');
                    setFormOpen(false);
                },
                onError,
            });
        } else {
            router.post('/admin/gitlab-instances', payload as never, {
                preserveScroll: true,
                onFinish: () => setSaving(false),
                onSuccess: () => {
                    setToken('');
                    setWebhookSecret('');
                    setOauthClientSecret('');
                    setFormOpen(false);
                },
                onError,
            });
        }
    };

    const testConnection = async (inst: GitLabInstanceDto) => {
        setBusyId(inst.id);
        try {
            const res = await fetch(`/admin/gitlab-instances/${inst.id}/test-connection`, {
                method: 'POST',
                headers: buildJsonHeaders(),
            });
            const data = (await res.json().catch(() => null)) as
                | GitLabConnectionReportDto
                | { message?: string }
                | null;
            if (res.ok && data && 'reachable' in data) {
                setReports((prev) => ({ ...prev, [inst.id]: data }));
                if (data.reachable && data.authenticated) {
                    toast.success(`${inst.name}: ${t('enterpriseIntegrations.gitlab.connectionOk')}`);
                } else {
                    toast.error(`${inst.name}: ${data.message || t('enterpriseIntegrations.gitlab.connectionFailed')}`);
                }
            } else {
                const msg =
                    data && 'message' in data && data.message
                        ? data.message
                        : t('enterpriseIntegrations.gitlab.connectionFailed');
                toast.error(msg);
            }
        } catch {
            toast.error(t('enterpriseIntegrations.gitlab.connectionFailed'));
        } finally {
            setBusyId(null);
        }
    };

    const browseRepos = async (inst: GitLabInstanceDto) => {
        setBusyId(inst.id);
        try {
            const [gRes, pRes] = await Promise.all([
                fetch(`/admin/gitlab-instances/${inst.id}/groups`, { headers: { Accept: 'application/json' } }),
                fetch(`/admin/gitlab-instances/${inst.id}/projects`, { headers: { Accept: 'application/json' } }),
            ]);
            if (!gRes.ok || !pRes.ok) {
                toast.error(t('enterpriseIntegrations.gitlab.connectionFailed'));
                return;
            }
            const gData = (await gRes.json().catch(() => [])) as GitLabGroupDto[] | { groups?: GitLabGroupDto[] };
            const pData = (await pRes.json().catch(() => [])) as GitLabProjectDto[] | { projects?: GitLabProjectDto[] };
            const groups = Array.isArray(gData) ? gData : (gData.groups ?? []);
            const projects = Array.isArray(pData) ? pData : (pData.projects ?? []);
            setBrowseData((prev) => ({ ...prev, [inst.id]: { groups, projects } }));
        } catch {
            toast.error(t('enterpriseIntegrations.gitlab.connectionFailed'));
        } finally {
            setBusyId(null);
        }
    };

    const confirmDelete = () => {
        if (!deleteTarget) return;
        router.delete(`/admin/gitlab-instances/${deleteTarget.id}`, {
            preserveScroll: true,
            onFinish: () => setDeleteTarget(null),
            onError: (errors) => {
                const first = Object.values(errors)[0];
                toast.error(typeof first === 'string' ? first : t('errors.serverErrorTitle'));
            },
        });
    };

    return (
        <div className="space-y-6" data-testid="hub-gitlab-panel">
            {instances.length === 0 ? (
                <EmptyState
                    variant="generic"
                    title={t('enterpriseIntegrations.gitlab.empty')}
                    description={t('integrations.connections.gitlabHint')}
                    actionLabel={t('enterpriseIntegrations.gitlab.addInstance')}
                    onAction={openCreate}
                />
            ) : (
                <SettingsCard
                    title={t('integrations.connections.gitlab')}
                    count={instances.length}
                    action={
                        <Button
                            type="button"
                            size="sm"
                            className="max-sm:h-11"
                            onClick={openCreate}
                            data-testid="add-gitlab-instance-btn"
                        >
                            <Plus className="mr-1.5 h-4 w-4" />
                            {t('enterpriseIntegrations.gitlab.addInstance')}
                        </Button>
                    }
                >
                    <SettingsRows>
                        {instances.map((inst) => {
                            const report = reports[inst.id];
                            const repos = browseData[inst.id];
                            const busy = busyId === inst.id;
                            const oauth = inst.auth_mode === 'oauth';
                            const menu: ConnectionMenuItem[] = [
                                {
                                    key: 'repositories',
                                    label: t('enterpriseIntegrations.gitlab.browseProjects'),
                                    icon: FolderGit2,
                                    testId: `browse-gitlab-repos-btn-${inst.id}`,
                                    onSelect: () => void browseRepos(inst),
                                },
                                {
                                    key: 'people',
                                    label: t('enterpriseIntegrations.gitlab.userLinks'),
                                    icon: Users,
                                    disabled: false,
                                    testId: `gitlab-user-links-btn-${inst.id}`,
                                    onSelect: () => setLinkTarget(inst),
                                },
                            ];
                            if (oauth) {
                                menu.unshift({
                                    key: 'authorize',
                                    label: t('enterpriseIntegrations.gitlab.oauthAuthorize'),
                                    icon: KeyRound,
                                    testId: `gitlab-oauth-authorize-${inst.id}`,
                                    href: `/admin/gitlab-instances/${inst.id}/oauth/authorize`,
                                });
                            }
                            return (
                                <SettingsRow
                                    key={inst.id}
                                    data-testid={`gitlab-instance-card-${inst.id}`}
                                    icon={GitBranch}
                                    title={inst.name}
                                    meta={
                                        <>
                                            <span className="text-xs font-normal text-[var(--text-muted)]">
                                                {oauth
                                                    ? inst.oauth_connected
                                                        ? t('enterpriseIntegrations.gitlab.oauthConnected')
                                                        : t('enterpriseIntegrations.gitlab.authOauth')
                                                    : t('integrations.connections.authPat')}
                                            </span>
                                            {oauth && !inst.oauth_connected && (
                                                <Badge variant="warning">
                                                    {t('enterpriseIntegrations.gitlab.oauthPending')}
                                                </Badge>
                                            )}
                                        </>
                                    }
                                    description={<span className="font-mono">{inst.base_url}</span>}
                                    inactive={!inst.is_active}
                                    actions={
                                        <ConnectionControls
                                            name={inst.name}
                                            active={Boolean(inst.is_active)}
                                            busy={busy}
                                            menu={menu}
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
                                                data-testid={`test-gitlab-btn-${inst.id}`}
                                            >
                                                <Play className="mr-1.5 h-3.5 w-3.5" />
                                                {t('enterpriseIntegrations.gitlab.testConnection')}
                                            </Button>
                                        </ConnectionControls>
                                    }
                                >
                                    {(inst.webhook_url || report || repos) && (
                                        <ConnectionDetails>
                                            {inst.webhook_url && (
                                                <AddressLine
                                                    label={t('enterpriseIntegrations.gitlab.webhookLabel')}
                                                    name={inst.name}
                                                    value={inst.webhook_url}
                                                />
                                            )}
                                            {report && (
                                                <ConnectionReport
                                                    data-testid={`gitlab-report-${inst.id}`}
                                                    ok={report.reachable && report.authenticated}
                                                    message={report.message}
                                                    facts={[
                                                        report.username && `@${report.username}`,
                                                        report.version && `v${report.version}`,
                                                        `${report.latency_ms} ms`,
                                                    ]
                                                        .filter(Boolean)
                                                        .join(' · ')}
                                                />
                                            )}
                                            {repos && (
                                                <div className="grid gap-x-6 gap-y-4 pt-2 md:grid-cols-2">
                                                    <RemoteList
                                                        title={t('enterpriseIntegrations.gitlab.groupsTitle')}
                                                        items={repos.groups.map((g) => ({
                                                            id: g.id,
                                                            url: g.web_url,
                                                            path: g.full_path,
                                                        }))}
                                                    />
                                                    <RemoteList
                                                        title={t('enterpriseIntegrations.gitlab.projectsTitle')}
                                                        items={repos.projects.map((p) => ({
                                                            id: p.id,
                                                            url: p.web_url,
                                                            path: p.path_with_namespace,
                                                            note: p.default_branch,
                                                        }))}
                                                    />
                                                </div>
                                            )}
                                        </ConnectionDetails>
                                    )}
                                </SettingsRow>
                            );
                        })}
                    </SettingsRows>
                </SettingsCard>
            )}

            {linkTarget && (
                <GitLabUserLinksDialog key={linkTarget.id} instance={linkTarget} onClose={() => setLinkTarget(null)} />
            )}
            <Dialog open={formOpen} onOpenChange={setFormOpen}>
                <DialogContent
                    className="max-w-xl"
                    header={
                        <DialogHeader>
                            <DialogTitle>
                                {editing
                                    ? t('enterpriseIntegrations.gitlab.editInstance')
                                    : t('enterpriseIntegrations.gitlab.addInstance')}
                            </DialogTitle>
                        </DialogHeader>
                    }
                >
                    {Boolean(envDefaults?.configured && envDefaults.base_url) && (
                        <div className="pb-4">
                            <Button
                                className="max-sm:h-11"
                                type="button"
                                size="sm"
                                variant="outline"
                                onClick={loadEnvDefaults}
                                data-testid="load-gitlab-env-defaults-btn"
                            >
                                <Download className="mr-1.5 h-3.5 w-3.5" />
                                {t('enterpriseIntegrations.gitlab.loadEnvDefaults')}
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
                            <SettingsField id={`${id}-name`} label={t('enterpriseIntegrations.gitlab.name')}>
                                <Input
                                    id={`${id}-name`}
                                    value={name}
                                    onChange={(e) => setName(e.target.value)}
                                    required
                                />
                            </SettingsField>
                            <SettingsField id={`${id}-baseUrl`} label={t('enterpriseIntegrations.gitlab.baseUrl')}>
                                <Input
                                    id={`${id}-baseUrl`}
                                    value={baseUrl}
                                    onChange={(e) => setBaseUrl(e.target.value)}
                                    placeholder="https://gitlab.example.com/"
                                    required
                                />
                            </SettingsField>
                            <SettingsField id={`${id}-authMode`} label={t('enterpriseIntegrations.gitlab.authMode')}>
                                <Select value={authMode} onValueChange={(v) => setAuthMode(v as GitLabAuthMode)}>
                                    <SelectTrigger id={`${id}-authMode`}>
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        <SelectItem value="pat">
                                            {t('enterpriseIntegrations.gitlab.authPat')}
                                        </SelectItem>
                                        <SelectItem value="oauth">
                                            {t('enterpriseIntegrations.gitlab.authOauth')}
                                        </SelectItem>
                                    </SelectContent>
                                </Select>
                            </SettingsField>
                            <SettingsField
                                id={`${id}-webhookSecret`}
                                label={t('enterpriseIntegrations.gitlab.webhookSecret')}
                            >
                                <Input
                                    id={`${id}-webhookSecret`}
                                    type="password"
                                    value={webhookSecret}
                                    onChange={(e) => setWebhookSecret(e.target.value)}
                                    placeholder={
                                        editing?.has_webhook_secret ||
                                        (useEnvDefaults && envDefaults?.has_webhook_secret)
                                            ? t('enterpriseIntegrations.gitlab.webhookSecretSavedHint')
                                            : 'glwh-...'
                                    }
                                />
                            </SettingsField>
                            {authMode === 'pat' ? (
                                <SettingsField
                                    id={`${id}-token`}
                                    label={t('enterpriseIntegrations.gitlab.token')}
                                    className="sm:col-span-2"
                                >
                                    <Input
                                        id={`${id}-token`}
                                        type="password"
                                        value={token}
                                        onChange={(e) => setToken(e.target.value)}
                                        placeholder={
                                            editing?.has_token || (useEnvDefaults && envDefaults?.has_token)
                                                ? t('enterpriseIntegrations.gitlab.tokenSavedHint')
                                                : 'glpat-...'
                                        }
                                    />
                                </SettingsField>
                            ) : (
                                <>
                                    <SettingsField
                                        id={`${id}-oauthClientId`}
                                        label={t('enterpriseIntegrations.gitlab.oauthClientId')}
                                    >
                                        <Input
                                            id={`${id}-oauthClientId`}
                                            value={oauthClientId}
                                            onChange={(e) => setOauthClientId(e.target.value)}
                                        />
                                    </SettingsField>
                                    <SettingsField
                                        id={`${id}-oauthClientSecret`}
                                        label={t('enterpriseIntegrations.gitlab.oauthClientSecret')}
                                    >
                                        <Input
                                            id={`${id}-oauthClientSecret`}
                                            type="password"
                                            value={oauthClientSecret}
                                            onChange={(e) => setOauthClientSecret(e.target.value)}
                                            placeholder={
                                                editing?.has_oauth_client_secret
                                                    ? t('enterpriseIntegrations.gitlab.tokenSavedHint')
                                                    : 'gloas-...'
                                            }
                                        />
                                    </SettingsField>
                                </>
                            )}
                        </div>

                        <SettingsField
                            id={`${id}-ssrfAllowlist`}
                            label={t('enterpriseIntegrations.gitlab.ssrfAllowlist')}
                        >
                            <Textarea
                                id={`${id}-ssrfAllowlist`}
                                rows={2}
                                value={ssrfAllowlistText}
                                onChange={(e) => setSsrfAllowlistText(e.target.value)}
                                placeholder="gitlab.example.com&#10;10.0.0.0/8"
                                className="font-mono text-xs"
                            />
                        </SettingsField>

                        <SettingsField id={`${id}-customCaPem`} label={t('enterpriseIntegrations.gitlab.customCaPem')}>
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
                                label={t('enterpriseIntegrations.gitlab.allowInsecureTls')}
                                checked={allowInsecureTls}
                                onCheckedChange={setAllowInsecureTls}
                            />
                            <FormSwitch label={t('common.enabled')} checked={isActive} onCheckedChange={setIsActive} />
                        </FormSwitches>

                        <FormActions onCancel={() => setFormOpen(false)}>
                            <Button type="submit" disabled={saving} data-testid="save-gitlab-instance-btn">
                                {saving ? t('common.saving') : t('common.save')}
                            </Button>
                        </FormActions>
                    </form>
                </DialogContent>
            </Dialog>

            <AlertDialog open={Boolean(deleteTarget)} onOpenChange={(o) => !o && setDeleteTarget(null)}>
                <AlertDialogContent>
                    <AlertDialogHeader>
                        <AlertDialogTitle>{t('enterpriseIntegrations.gitlab.deleteTitle')}</AlertDialogTitle>
                        <AlertDialogDescription>
                            {t('enterpriseIntegrations.gitlab.deleteDesc', { name: deleteTarget?.name ?? '' })}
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

function RemoteList({
    title,
    items,
}: {
    title: string;
    items: { id: number; url: string; path: string; note?: string | null }[];
}) {
    return (
        <div className="min-w-0 space-y-1">
            <h3 className="text-xs font-semibold text-[var(--text-secondary)]">
                {title} ({items.length})
            </h3>
            <ul className="max-h-56 space-y-0.5 overflow-y-auto scrollbar-thin">
                {items.map((item) => (
                    <li key={item.id} className="flex min-w-0 items-center gap-2">
                        <a
                            href={item.url}
                            target="_blank"
                            rel="noreferrer"
                            className="inline-flex min-w-0 items-center gap-1.5 font-mono text-[var(--text-secondary)] hover:text-[var(--accent-fg)] hover:underline max-sm:min-h-11"
                        >
                            <span className="min-w-0 break-all">{item.path}</span>
                            <ExternalLink className="h-3 w-3 shrink-0" />
                        </a>
                        {item.note && <span className="shrink-0">{item.note}</span>}
                    </li>
                ))}
            </ul>
        </div>
    );
}
