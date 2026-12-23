import { router } from '@inertiajs/react';
import {
    CheckCircle2,
    Download,
    ExternalLink,
    FolderGit2,
    GitBranch,
    KeyRound,
    Pencil,
    Play,
    Plus,
    Trash2,
    Users,
    XCircle,
} from 'lucide-react';
import { useState } from 'react';
import { toast } from 'sonner';
import { EmptyState } from '@/components/empty/EmptyState';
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
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { Dialog, DialogContent, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Switch } from '@/components/ui/switch';
import { Textarea } from '@/components/ui/textarea';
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

export function GitLabTab({
    instances,
    envDefaults,
}: {
    instances: GitLabInstanceDto[];
    envDefaults: GitLabEnvDefaultsDto | null;
}) {
    const { t } = useTranslation();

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
        <div className="space-y-4" data-testid="hub-gitlab-panel">
            <div className="flex flex-wrap items-center justify-between gap-3">
                <div>
                    <h2 className="text-base font-semibold text-[var(--text-primary)]">
                        {t('enterpriseIntegrations.gitlab.title')}
                    </h2>
                    <p className="mt-0.5 text-xs text-[var(--text-muted)]">
                        {t('enterpriseIntegrations.gitlab.subtitle')}
                    </p>
                </div>
                <Button type="button" onClick={openCreate} data-testid="add-gitlab-instance-btn">
                    <Plus className="mr-1.5 h-4 w-4" />
                    {t('enterpriseIntegrations.gitlab.addInstance')}
                </Button>
            </div>

            {instances.length === 0 ? (
                <EmptyState
                    variant="generic"
                    title={t('enterpriseIntegrations.gitlab.title')}
                    description={t('enterpriseIntegrations.gitlab.empty')}
                    actionLabel={t('enterpriseIntegrations.gitlab.addInstance')}
                    onAction={openCreate}
                />
            ) : (
                <div className="space-y-3">
                    {instances.map((inst) => {
                        const report = reports[inst.id];
                        const repos = browseData[inst.id];
                        const busy = busyId === inst.id;
                        return (
                            <Card key={inst.id} data-testid={`gitlab-instance-card-${inst.id}`}>
                                <CardHeader className="pb-2">
                                    <div className="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
                                        <div className="space-y-1">
                                            <CardTitle className="flex flex-wrap items-center gap-2 text-base">
                                                <GitBranch className="h-4 w-4 text-[var(--accent-fg)]" />
                                                <span>{inst.name}</span>
                                                <Badge variant="outline" className="text-[10px] uppercase">
                                                    {inst.auth_mode}
                                                </Badge>
                                                {inst.auth_mode === 'oauth' && (
                                                    <Badge
                                                        variant={inst.oauth_connected ? 'success' : 'warning'}
                                                        className="text-[10px]"
                                                    >
                                                        {inst.oauth_connected
                                                            ? t('enterpriseIntegrations.gitlab.oauthConnected')
                                                            : t('enterpriseIntegrations.gitlab.oauthPending')}
                                                    </Badge>
                                                )}
                                                <Badge
                                                    variant={inst.is_active ? 'success' : 'default'}
                                                    className="text-[10px]"
                                                >
                                                    {inst.is_active ? t('common.enabled') : t('common.disabled')}
                                                </Badge>
                                            </CardTitle>
                                            <div className="text-xs font-mono text-[var(--text-muted)]">
                                                {inst.base_url}
                                            </div>
                                            {inst.webhook_url && (
                                                <div className="text-[11px] font-mono text-[var(--text-muted)]">
                                                    {t('enterpriseIntegrations.gitlab.webhookLabel')}:{' '}
                                                    {inst.webhook_url}
                                                </div>
                                            )}
                                        </div>

                                        <div className="flex flex-wrap items-center gap-2">
                                            {inst.auth_mode === 'oauth' && (
                                                <Button type="button" size="sm" variant="outline" asChild>
                                                    <a
                                                        href={`/admin/gitlab-instances/${inst.id}/oauth/authorize`}
                                                        data-testid={`gitlab-oauth-authorize-${inst.id}`}
                                                    >
                                                        <KeyRound className="mr-1 h-3.5 w-3.5" />
                                                        {t('enterpriseIntegrations.gitlab.oauthAuthorize')}
                                                    </a>
                                                </Button>
                                            )}
                                            <Button
                                                type="button"
                                                size="sm"
                                                variant="outline"
                                                disabled={busy}
                                                onClick={() => void testConnection(inst)}
                                                data-testid={`test-gitlab-btn-${inst.id}`}
                                            >
                                                <Play className="mr-1 h-3.5 w-3.5" />
                                                {t('enterpriseIntegrations.gitlab.testConnection')}
                                            </Button>
                                            <Button
                                                type="button"
                                                size="sm"
                                                variant="outline"
                                                disabled={busy}
                                                onClick={() => void browseRepos(inst)}
                                                data-testid={`browse-gitlab-repos-btn-${inst.id}`}
                                            >
                                                <FolderGit2 className="mr-1 h-3.5 w-3.5" />
                                                {t('enterpriseIntegrations.gitlab.browseProjects')}
                                            </Button>
                                            <Button
                                                type="button"
                                                size="sm"
                                                variant="outline"
                                                onClick={() => setLinkTarget(inst)}
                                                data-testid={`gitlab-user-links-btn-${inst.id}`}
                                            >
                                                <Users className="mr-1 h-3.5 w-3.5" />
                                                {t('enterpriseIntegrations.gitlab.userLinks')}
                                            </Button>
                                            <Button
                                                type="button"
                                                size="sm"
                                                variant="ghost"
                                                aria-label={t('common.edit')}
                                                onClick={() => openEdit(inst)}
                                            >
                                                <Pencil className="h-3.5 w-3.5" />
                                            </Button>
                                            <Button
                                                type="button"
                                                size="sm"
                                                variant="ghost"
                                                className="text-[var(--danger-fg)]"
                                                aria-label={t('common.delete')}
                                                onClick={() => setDeleteTarget(inst)}
                                            >
                                                <Trash2 className="h-3.5 w-3.5" />
                                            </Button>
                                        </div>
                                    </div>
                                </CardHeader>

                                {(report || repos) && (
                                    <CardContent className="space-y-3 border-t border-[var(--border-subtle)] pt-3 text-xs">
                                        {report && (
                                            <div
                                                className="rounded-md border border-[var(--border-default)] bg-[var(--bg-subtle)] p-3"
                                                data-testid={`gitlab-report-${inst.id}`}
                                            >
                                                <div className="flex flex-wrap items-center justify-between gap-2">
                                                    <span className="flex items-center gap-1.5 font-semibold text-[var(--text-primary)]">
                                                        {report.reachable && report.authenticated ? (
                                                            <CheckCircle2 className="h-4 w-4 text-[var(--success-fg)]" />
                                                        ) : (
                                                            <XCircle className="h-4 w-4 text-[var(--danger-fg)]" />
                                                        )}
                                                        <span>{report.message}</span>
                                                    </span>
                                                    <span className="font-mono text-[var(--text-muted)]">
                                                        {report.username ? `@${report.username} · ` : ''}
                                                        {report.version ? `v${report.version} · ` : ''}
                                                        {report.latency_ms}ms
                                                    </span>
                                                </div>
                                            </div>
                                        )}

                                        {repos && (
                                            <div className="grid gap-3 md:grid-cols-2">
                                                <div className="space-y-1.5">
                                                    <span className="font-semibold text-[var(--text-secondary)]">
                                                        {t('enterpriseIntegrations.gitlab.groupsTitle')} (
                                                        {repos.groups.length})
                                                    </span>
                                                    <div className="flex flex-wrap gap-1.5">
                                                        {repos.groups.map((g) => (
                                                            <a
                                                                key={g.id}
                                                                href={g.web_url}
                                                                target="_blank"
                                                                rel="noreferrer"
                                                                className="inline-flex items-center gap-1 rounded border border-[var(--border-default)] bg-[var(--bg-surface)] px-2 py-0.5 hover:bg-[var(--bg-hover)]"
                                                            >
                                                                <span className="font-mono">{g.full_path}</span>
                                                                <ExternalLink className="h-3 w-3 text-[var(--text-muted)]" />
                                                            </a>
                                                        ))}
                                                    </div>
                                                </div>
                                                <div className="space-y-1.5">
                                                    <span className="font-semibold text-[var(--text-secondary)]">
                                                        {t('enterpriseIntegrations.gitlab.projectsTitle')} (
                                                        {repos.projects.length})
                                                    </span>
                                                    <div className="flex flex-wrap gap-1.5">
                                                        {repos.projects.map((p) => (
                                                            <a
                                                                key={p.id}
                                                                href={p.web_url}
                                                                target="_blank"
                                                                rel="noreferrer"
                                                                className="inline-flex items-center gap-1 rounded border border-[var(--border-default)] bg-[var(--bg-surface)] px-2 py-0.5 hover:bg-[var(--bg-hover)]"
                                                            >
                                                                <span className="font-mono">
                                                                    {p.path_with_namespace}
                                                                </span>
                                                                <Badge variant="outline" className="text-[9px]">
                                                                    {p.default_branch}
                                                                </Badge>
                                                                <ExternalLink className="h-3 w-3 text-[var(--text-muted)]" />
                                                            </a>
                                                        ))}
                                                    </div>
                                                </div>
                                            </div>
                                        )}
                                    </CardContent>
                                )}
                            </Card>
                        );
                    })}
                </div>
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
                            <div className="rounded-md bg-[var(--danger-bg)] px-3 py-2 text-xs text-[var(--danger-fg)]">
                                {formError}
                            </div>
                        )}
                        <div className="grid gap-3 sm:grid-cols-2">
                            <div className="space-y-1">
                                <Label>{t('enterpriseIntegrations.gitlab.name')}</Label>
                                <Input value={name} onChange={(e) => setName(e.target.value)} required />
                            </div>
                            <div className="space-y-1">
                                <Label>{t('enterpriseIntegrations.gitlab.baseUrl')}</Label>
                                <Input
                                    value={baseUrl}
                                    onChange={(e) => setBaseUrl(e.target.value)}
                                    placeholder="https://gitlab.example.com/"
                                    required
                                />
                            </div>
                            <div className="space-y-1">
                                <Label>{t('enterpriseIntegrations.gitlab.authMode')}</Label>
                                <Select value={authMode} onValueChange={(v) => setAuthMode(v as GitLabAuthMode)}>
                                    <SelectTrigger>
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
                            </div>
                            <div className="space-y-1">
                                <Label>{t('enterpriseIntegrations.gitlab.webhookSecret')}</Label>
                                <Input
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
                            </div>
                            {authMode === 'pat' ? (
                                <div className="space-y-1 sm:col-span-2">
                                    <Label>{t('enterpriseIntegrations.gitlab.token')}</Label>
                                    <Input
                                        type="password"
                                        value={token}
                                        onChange={(e) => setToken(e.target.value)}
                                        placeholder={
                                            editing?.has_token || (useEnvDefaults && envDefaults?.has_token)
                                                ? t('enterpriseIntegrations.gitlab.tokenSavedHint')
                                                : 'glpat-...'
                                        }
                                    />
                                </div>
                            ) : (
                                <>
                                    <div className="space-y-1">
                                        <Label>{t('enterpriseIntegrations.gitlab.oauthClientId')}</Label>
                                        <Input
                                            value={oauthClientId}
                                            onChange={(e) => setOauthClientId(e.target.value)}
                                        />
                                    </div>
                                    <div className="space-y-1">
                                        <Label>{t('enterpriseIntegrations.gitlab.oauthClientSecret')}</Label>
                                        <Input
                                            type="password"
                                            value={oauthClientSecret}
                                            onChange={(e) => setOauthClientSecret(e.target.value)}
                                            placeholder={
                                                editing?.has_oauth_client_secret
                                                    ? t('enterpriseIntegrations.gitlab.tokenSavedHint')
                                                    : 'gloas-...'
                                            }
                                        />
                                    </div>
                                </>
                            )}
                        </div>

                        <div className="space-y-1">
                            <Label>{t('enterpriseIntegrations.gitlab.ssrfAllowlist')}</Label>
                            <Textarea
                                rows={2}
                                value={ssrfAllowlistText}
                                onChange={(e) => setSsrfAllowlistText(e.target.value)}
                                placeholder="gitlab.example.com&#10;10.0.0.0/8"
                                className="font-mono text-xs"
                            />
                        </div>

                        <div className="space-y-1">
                            <Label>{t('enterpriseIntegrations.gitlab.customCaPem')}</Label>
                            <Textarea
                                rows={3}
                                value={customCaPem}
                                onChange={(e) => setCustomCaPem(e.target.value)}
                                placeholder="-----BEGIN CERTIFICATE-----"
                                className="font-mono text-xs"
                            />
                        </div>

                        <div className="flex flex-wrap items-center gap-6">
                            <label className="flex items-center gap-2 text-xs text-[var(--text-primary)]">
                                <Switch checked={allowInsecureTls} onCheckedChange={setAllowInsecureTls} />
                                <span>{t('enterpriseIntegrations.gitlab.allowInsecureTls')}</span>
                            </label>
                            <label className="flex items-center gap-2 text-xs text-[var(--text-primary)]">
                                <Switch checked={isActive} onCheckedChange={setIsActive} />
                                <span>{t('common.enabled')}</span>
                            </label>
                        </div>

                        <div className="flex justify-end gap-2 pt-2">
                            <Button type="button" variant="ghost" onClick={() => setFormOpen(false)}>
                                {t('common.cancel')}
                            </Button>
                            <Button type="submit" disabled={saving} data-testid="save-gitlab-instance-btn">
                                {saving ? t('common.saving') : t('common.save')}
                            </Button>
                        </div>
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
