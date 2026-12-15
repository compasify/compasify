import { router } from '@inertiajs/react';
import { BookOpen, CheckCircle2, Download, FolderGit2, Pencil, Play, Plus, Trash2, XCircle } from 'lucide-react';
import { useState } from 'react';
import { toast } from 'sonner';
import { EmptyState } from '@/components/empty/EmptyState';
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
    ConfluenceAuthMode,
    ConfluenceConnectionReportDto,
    ConfluenceEnvDefaultsDto,
    ConfluenceInstanceDto,
    ConfluenceSpaceDto,
} from '@/types/enterprise-integrations';

export function ConfluenceTab({
    instances,
    envDefaults,
}: {
    instances: ConfluenceInstanceDto[];
    envDefaults: ConfluenceEnvDefaultsDto | null;
}) {
    const { t } = useTranslation();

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
        <div className="space-y-4" data-testid="hub-confluence-panel">
            <div className="flex flex-wrap items-center justify-between gap-3">
                <div>
                    <h2 className="text-base font-semibold text-[var(--text-primary)]">
                        {t('enterpriseIntegrations.confluence.title')}
                    </h2>
                    <p className="mt-0.5 text-xs text-[var(--text-muted)]">
                        {t('enterpriseIntegrations.confluence.subtitle')}
                    </p>
                </div>
                <Button type="button" onClick={openCreate} data-testid="add-confluence-instance-btn">
                    <Plus className="mr-1.5 h-4 w-4" />
                    {t('enterpriseIntegrations.confluence.addInstance')}
                </Button>
            </div>

            {instances.length === 0 ? (
                <EmptyState
                    variant="generic"
                    title={t('enterpriseIntegrations.confluence.title')}
                    description={t('enterpriseIntegrations.confluence.empty')}
                    actionLabel={t('enterpriseIntegrations.confluence.addInstance')}
                    onAction={openCreate}
                />
            ) : (
                <div className="space-y-3">
                    {instances.map((inst) => {
                        const report = reports[inst.id];
                        const spaces = spacesByInstance[inst.id];
                        const busy = busyId === inst.id;
                        return (
                            <Card key={inst.id} data-testid={`confluence-instance-card-${inst.id}`}>
                                <CardHeader className="pb-2">
                                    <div className="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
                                        <div className="space-y-1">
                                            <CardTitle className="flex flex-wrap items-center gap-2 text-base">
                                                <BookOpen className="h-4 w-4 text-[var(--accent-fg)]" />
                                                <span>{inst.name}</span>
                                                <Badge variant="outline" className="text-[10px] uppercase">
                                                    {inst.auth_mode}
                                                </Badge>
                                                <Badge
                                                    variant={inst.is_active ? 'success' : 'default'}
                                                    className="text-[10px]"
                                                >
                                                    {inst.is_active ? t('common.enabled') : t('common.disabled')}
                                                </Badge>
                                            </CardTitle>
                                            <div className="flex flex-wrap items-center gap-2 text-xs text-[var(--text-muted)] font-mono">
                                                <span>{inst.base_url}</span>
                                                {inst.username && (
                                                    <>
                                                        <span>·</span>
                                                        <span>{inst.username}</span>
                                                    </>
                                                )}
                                            </div>
                                            <p className="text-[11px] text-[var(--text-muted)]">
                                                {t('enterpriseIntegrations.confluence.lastTested')}:{' '}
                                                {inst.last_tested_at
                                                    ? new Date(inst.last_tested_at).toLocaleString()
                                                    : t('enterpriseIntegrations.confluence.neverTested')}
                                                {inst.last_status ? ` (${inst.last_status})` : ''}
                                            </p>
                                        </div>
                                        <div className="flex flex-wrap items-center gap-2">
                                            <Button
                                                type="button"
                                                size="sm"
                                                variant="outline"
                                                disabled={busy}
                                                onClick={() => void testConnection(inst)}
                                                data-testid={`test-confluence-btn-${inst.id}`}
                                            >
                                                <Play className="mr-1 h-3.5 w-3.5" />
                                                {t('enterpriseIntegrations.confluence.testConnection')}
                                            </Button>
                                            <Button
                                                type="button"
                                                size="sm"
                                                variant="outline"
                                                disabled={busy}
                                                onClick={() => void loadSpaces(inst)}
                                                data-testid={`browse-confluence-spaces-btn-${inst.id}`}
                                            >
                                                <FolderGit2 className="mr-1 h-3.5 w-3.5" />
                                                {t('enterpriseIntegrations.confluence.browseSpaces')}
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

                                {(report || spaces) && (
                                    <CardContent className="space-y-3 border-t border-[var(--border-subtle)] pt-3 text-xs">
                                        {report && (
                                            <div
                                                className="rounded-md border border-[var(--border-default)] bg-[var(--bg-subtle)] p-3 space-y-1.5"
                                                data-testid={`confluence-report-${inst.id}`}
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
                                                        {report.latency_ms}ms ·{' '}
                                                        {t('enterpriseIntegrations.confluence.spaceCount', {
                                                            count: report.space_count,
                                                        })}
                                                    </span>
                                                </div>
                                            </div>
                                        )}

                                        {spaces && (
                                            <div className="flex flex-wrap gap-1.5">
                                                {spaces.map((sp) => (
                                                    <Badge key={sp.key} variant="outline" className="text-[11px]">
                                                        <span className="font-mono font-semibold mr-1">{sp.key}</span>
                                                        <span>{sp.name}</span>
                                                    </Badge>
                                                ))}
                                            </div>
                                        )}
                                    </CardContent>
                                )}
                            </Card>
                        );
                    })}
                </div>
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
                            <div className="rounded-md bg-[var(--danger-bg)] px-3 py-2 text-xs text-[var(--danger-fg)]">
                                {formError}
                            </div>
                        )}
                        <div className="grid gap-3 sm:grid-cols-2">
                            <div className="space-y-1">
                                <Label>{t('enterpriseIntegrations.confluence.name')}</Label>
                                <Input value={name} onChange={(e) => setName(e.target.value)} required />
                            </div>
                            <div className="space-y-1">
                                <Label>{t('enterpriseIntegrations.confluence.baseUrl')}</Label>
                                <Input
                                    value={baseUrl}
                                    onChange={(e) => setBaseUrl(e.target.value)}
                                    placeholder="https://confluence.example.com/"
                                    required
                                />
                            </div>
                            <div className="space-y-1">
                                <Label>{t('enterpriseIntegrations.confluence.authMode')}</Label>
                                <Select
                                    value={authMode}
                                    onValueChange={(val) => setAuthMode(val as ConfluenceAuthMode)}
                                >
                                    <SelectTrigger>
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
                            </div>
                            {authMode === 'basic' && (
                                <div className="space-y-1">
                                    <Label>{t('enterpriseIntegrations.confluence.username')}</Label>
                                    <Input
                                        value={username}
                                        onChange={(e) => setUsername(e.target.value)}
                                        placeholder="service-user"
                                    />
                                </div>
                            )}
                            <div className="space-y-1 sm:col-span-2">
                                <Label>{t('enterpriseIntegrations.confluence.token')}</Label>
                                <Input
                                    type="password"
                                    value={token}
                                    onChange={(e) => setToken(e.target.value)}
                                    placeholder={
                                        editing?.has_token || (useEnvDefaults && envDefaults?.has_token)
                                            ? t('enterpriseIntegrations.confluence.tokenSavedHint')
                                            : t('enterpriseIntegrations.confluence.tokenPlaceholder')
                                    }
                                />
                            </div>
                        </div>

                        <div className="space-y-1">
                            <Label>{t('enterpriseIntegrations.confluence.ssrfAllowlist')}</Label>
                            <Textarea
                                rows={2}
                                value={ssrfAllowlistText}
                                onChange={(e) => setSsrfAllowlistText(e.target.value)}
                                placeholder="confluence.example.com&#10;10.0.0.0/8"
                                className="font-mono text-xs"
                            />
                        </div>

                        <div className="space-y-1">
                            <Label>{t('enterpriseIntegrations.confluence.customCaPem')}</Label>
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
                                <span>{t('enterpriseIntegrations.confluence.allowInsecureTls')}</span>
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
                            <Button type="submit" disabled={saving} data-testid="save-confluence-instance-btn">
                                {saving ? t('common.saving') : t('common.save')}
                            </Button>
                        </div>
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
