import { router } from '@inertiajs/react';
import {
    Activity,
    AlertTriangle,
    CheckCircle2,
    Layers,
    Package,
    Plus,
    RefreshCw,
    Search,
    Settings2,
    ShieldAlert,
    Trash2,
} from 'lucide-react';
import { useMemo, useState } from 'react';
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
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Switch } from '@/components/ui/switch';
import { Textarea } from '@/components/ui/textarea';
import { useTranslation } from '@/i18n';
import { buildJsonHeaders } from '@/lib/http';
import { isOneStepSyncApp, sendAppCommand, tenantPayload, turnOnSyncApp } from '@/lib/managedApps';
import type {
    ManagedApp,
    PluginCategory,
    PluginDescriptor,
    PluginHealthStatusDto,
    PluginInstallationDto,
} from '@/types/integrations';
import type { Project } from '@/types/org';
import { DevelopmentApps } from './DevelopmentApps';
import { MANAGED_APPS_PATH, RegistrationCard, useManagedAppCatalog } from './ManagedApps';
import { PluginIcon } from './PluginUiSlotRenderer';

const CATEGORIES: PluginCategory[] = ['identity', 'wiki', 'scm_cicd', 'chat_ops', 'email', 'monitoring'];

function formatManagedAppName(app: ManagedApp): string {
    const raw = app.app.startsWith('sync-') ? app.app.slice(5) : app.app;
    const pretty = raw
        .split(/[-_]+/)
        .filter(Boolean)
        .map((part) => part.charAt(0).toUpperCase() + part.slice(1))
        .join(' ');
    return app.sync ? `${pretty} Sync` : pretty;
}

function managedAppVersion(app: ManagedApp): string {
    return app.current?.version ?? app.offered?.version ?? '1.0.0';
}

function isManagedAppInstalled(app: ManagedApp): boolean {
    return Boolean(app.binding || app.current);
}

function healthBadgeVariant(status: string): 'success' | 'warning' | 'danger' | 'default' {
    switch (status.toLowerCase()) {
        case 'healthy':
            return 'success';
        case 'degraded':
            return 'warning';
        case 'unhealthy':
            return 'danger';
        default:
            return 'default';
    }
}

export function CatalogAndAppsTab({
    catalog,
    installations,
    projects,
    org,
    onManagedAppsChanged,
}: {
    catalog: PluginDescriptor[];
    installations: PluginInstallationDto[];
    projects: Project[];
    org: number;
    onManagedAppsChanged?: () => void;
}) {
    const { t, locale } = useTranslation();
    const vi = locale === 'vi';
    const [search, setSearch] = useState('');
    const [categoryFilter, setCategoryFilter] = useState<string>('all');
    const [checkingId, setCheckingId] = useState<number | null>(null);
    const [uninstallTarget, setUninstallTarget] = useState<PluginInstallationDto | null>(null);

    // Managed & Sync apps state (unified into Installed Apps + Available Catalog)
    const [managedProjectScope, setManagedProjectScope] = useState<number | null>(null);
    const [managedEpoch, setManagedEpoch] = useState(0);
    const [managedBusy, setManagedBusy] = useState(false);
    const [managedError, setManagedError] = useState(false);
    const [activeManagedAppId, setActiveManagedAppId] = useState<string | null>(() =>
        new URLSearchParams(window.location.search).get('app'),
    );
    const managedCatalog = useManagedAppCatalog(org, managedProjectScope, managedEpoch, true);
    const managedData = managedCatalog.data;
    const managedApps = managedData?.apps ?? [];
    const hasSyncApps = managedApps.some((a) => !!a.sync);
    const hasPrivateApps = managedApps.some((a) => !a.sync);
    const activeManagedApp = activeManagedAppId
        ? (managedApps.find((a) => a.app === activeManagedAppId) ?? null)
        : null;

    const sendManagedCommand = async (a: ManagedApp, change: Record<string, unknown>) => {
        if (!managedData || managedBusy) return;
        setManagedBusy(true);
        try {
            await sendAppCommand(MANAGED_APPS_PATH, tenantPayload(managedData, a, change));
            setManagedError(false);
            setManagedEpoch((x) => x + 1);
            onManagedAppsChanged?.();
        } catch {
            setManagedError(true);
        } finally {
            setManagedBusy(false);
        }
    };

    const turnOnManagedApp = async (app: string) => {
        if (managedBusy) return;
        setManagedBusy(true);
        try {
            await turnOnSyncApp(MANAGED_APPS_PATH, org, managedProjectScope, app);
            setManagedError(false);
        } catch {
            setManagedError(true);
        } finally {
            setManagedEpoch((x) => x + 1);
            onManagedAppsChanged?.();
            setManagedBusy(false);
        }
    };

    // Install / Configure dialog state
    const [modalOpen, setModalOpen] = useState(false);
    const [editingInst, setEditingInst] = useState<PluginInstallationDto | null>(null);
    const [activeDescriptor, setActiveDescriptor] = useState<PluginDescriptor | null>(null);
    const [displayName, setDisplayName] = useState('');
    const [scopeProjectId, setScopeProjectId] = useState<string>('__org__');
    const [configText, setConfigText] = useState('{}');
    const [secretValues, setSecretValues] = useState<Record<string, string>>({});
    const [allowlistText, setAllowlistText] = useState('');
    const [customCaPem, setCustomCaPem] = useState('');
    const [removeCustomCa, setRemoveCustomCa] = useState(false);
    const [allowInsecureTls, setAllowInsecureTls] = useState(false);
    const [enabled, setEnabled] = useState(true);
    const [submitting, setSubmitting] = useState(false);
    const [formError, setFormError] = useState<string | null>(null);

    const descriptorById = useMemo(() => {
        const map = new Map<string, PluginDescriptor>();
        for (const d of catalog) map.set(d.id, d);
        return map;
    }, [catalog]);

    const filteredCatalog = useMemo(() => {
        const q = search.trim().toLowerCase();
        return catalog.filter((item) => {
            if (categoryFilter !== 'all' && item.category !== categoryFilter) return false;
            if (!q) return true;
            return (
                item.name.toLowerCase().includes(q) ||
                item.id.toLowerCase().includes(q) ||
                item.description.toLowerCase().includes(q)
            );
        });
    }, [catalog, search, categoryFilter]);

    const filteredInstallations = useMemo(() => {
        const q = search.trim().toLowerCase();
        return installations.filter((inst) => {
            if (categoryFilter !== 'all' && inst.category !== categoryFilter) return false;
            if (!q) return true;
            return inst.display_name.toLowerCase().includes(q) || inst.plugin_id.toLowerCase().includes(q);
        });
    }, [installations, search, categoryFilter]);

    const filteredManagedApps = useMemo(() => {
        const q = search.trim().toLowerCase();
        return managedApps.filter((app) => {
            const appCat = app.sync ? 'sync' : 'managed';
            if (categoryFilter !== 'all' && categoryFilter !== appCat) return false;
            if (!q) return true;
            const name = formatManagedAppName(app).toLowerCase();
            return name.includes(q) || app.app.toLowerCase().includes(q) || app.publisher.toLowerCase().includes(q);
        });
    }, [managedApps, search, categoryFilter]);

    const filteredInstalledManagedApps = useMemo(
        () => filteredManagedApps.filter((app) => isManagedAppInstalled(app)),
        [filteredManagedApps],
    );

    const totalInstalledCount = filteredInstallations.length + filteredInstalledManagedApps.length;
    const totalCatalogCount = filteredCatalog.length + filteredManagedApps.length;

    const openInstallModal = (desc: PluginDescriptor) => {
        setEditingInst(null);
        setActiveDescriptor(desc);
        setDisplayName(desc.name);
        setScopeProjectId('__org__');
        setConfigText('{}');
        setSecretValues({});
        setAllowlistText('');
        setCustomCaPem('');
        setAllowInsecureTls(false);
        setEnabled(true);
        setFormError(null);
        setModalOpen(true);
    };

    const openConfigureModal = (inst: PluginInstallationDto) => {
        const desc = descriptorById.get(inst.plugin_id) ?? null;
        setEditingInst(inst);
        setActiveDescriptor(desc);
        setDisplayName(inst.display_name);
        setScopeProjectId(inst.project_id ? String(inst.project_id) : '__org__');
        setConfigText('{}');
        setSecretValues({});
        setAllowlistText((inst.ssrf_allowlist ?? []).join('\n'));
        setCustomCaPem('');
        setRemoveCustomCa(false);
        setAllowInsecureTls(Boolean(inst.allow_insecure_tls));
        setEnabled(Boolean(inst.enabled));
        setFormError(null);
        setModalOpen(true);
    };

    const submitModal = (e: React.FormEvent) => {
        e.preventDefault();
        setFormError(null);
        let parsedConfig: Record<string, unknown> = {};
        try {
            const raw = configText.trim() || '{}';
            const parsed = JSON.parse(raw) as unknown;
            if (!parsed || typeof parsed !== 'object' || Array.isArray(parsed)) {
                setFormError(t('integrations.marketplace.errConfigNotObject'));
                return;
            }
            parsedConfig = parsed as Record<string, unknown>;
        } catch {
            setFormError(t('integrations.marketplace.errConfigInvalidJson'));
            return;
        }

        const ssrfAllowlist = allowlistText
            .split(/\r?\n|,/)
            .map((s) => s.trim())
            .filter(Boolean);

        const secretsPayload: Record<string, string> = {};
        for (const [k, v] of Object.entries(secretValues)) {
            if (v.trim() !== '') {
                secretsPayload[k] = v;
            }
        }

        setSubmitting(true);
        if (editingInst) {
            const name = displayName.trim();
            const savedAllowlist = editingInst.ssrf_allowlist ?? [];
            const allowlistChanged =
                ssrfAllowlist.length !== savedAllowlist.length ||
                ssrfAllowlist.some((entry, index) => entry !== savedAllowlist[index]);
            router.patch(
                `/admin/apps/${editingInst.id}`,
                {
                    expected_updated_at: editingInst.updated_at,
                    display_name: name && name !== editingInst.display_name ? name : undefined,
                    enabled: enabled === editingInst.enabled ? undefined : enabled,
                    config_json: Object.keys(parsedConfig).length > 0 ? parsedConfig : undefined,
                    secrets: Object.keys(secretsPayload).length > 0 ? secretsPayload : undefined,
                    ssrf_allowlist: allowlistChanged ? ssrfAllowlist : undefined,
                    custom_ca_pem: customCaPem.trim() || (removeCustomCa ? null : undefined),
                    allow_insecure_tls:
                        allowInsecureTls === editingInst.allow_insecure_tls ? undefined : allowInsecureTls,
                } as never,
                {
                    preserveScroll: true,
                    onFinish: () => setSubmitting(false),
                    onSuccess: () => setModalOpen(false),
                    onError: (errors) =>
                        setFormError(
                            errors.expected_updated_at
                                ? t('integrations.marketplace.staleInstallation')
                                : (Object.values(errors)[0] ?? t('errors.serverErrorTitle')),
                        ),
                },
            );
        } else if (activeDescriptor) {
            router.post(
                '/admin/apps/install',
                {
                    plugin_id: activeDescriptor.id,
                    display_name: displayName.trim() || activeDescriptor.name,
                    project_id: scopeProjectId !== '__org__' ? Number(scopeProjectId) : null,
                    enabled,
                    config_json: parsedConfig,
                    secrets: secretsPayload,
                    ssrf_allowlist: ssrfAllowlist,
                    custom_ca_pem: customCaPem.trim() || null,
                    allow_insecure_tls: allowInsecureTls,
                } as never,
                {
                    preserveScroll: true,
                    onFinish: () => setSubmitting(false),
                    onSuccess: () => setModalOpen(false),
                },
            );
        } else {
            setSubmitting(false);
        }
    };

    const toggleEnabled = (inst: PluginInstallationDto) => {
        router.patch(
            `/admin/apps/${inst.id}`,
            { enabled: !inst.enabled, expected_updated_at: inst.updated_at },
            {
                preserveScroll: true,
                onError: () => toast.error(t('integrations.marketplace.staleInstallation')),
            },
        );
    };

    const runHealthCheck = async (inst: PluginInstallationDto) => {
        setCheckingId(inst.id);
        try {
            const res = await fetch(`/admin/apps/${inst.id}/health-check`, {
                method: 'POST',
                headers: buildJsonHeaders(),
            });
            if (res.ok) {
                const status = (await res.json().catch(() => null)) as PluginHealthStatusDto | null;
                if (status) {
                    const resolvedState = status.state ?? status.health_status ?? 'unknown';
                    const resolvedMessage = status.message ?? status.health_message;
                    toast.success(
                        `${inst.display_name}: ${resolvedState}${resolvedMessage ? ` — ${resolvedMessage}` : ''}`,
                    );
                }
                router.reload({ only: ['installations'] });
            } else {
                const body = (await res.json().catch(() => ({}))) as { message?: string };
                toast.error(body.message || t('errors.serverErrorTitle'));
            }
        } finally {
            setCheckingId(null);
        }
    };

    const confirmUninstall = () => {
        if (!uninstallTarget) return;
        router.delete(`/admin/apps/${uninstallTarget.id}`, {
            preserveScroll: true,
            onFinish: () => setUninstallTarget(null),
        });
    };

    const categoryLabel = (cat: string): string => {
        switch (cat) {
            case 'identity':
                return t('integrations.marketplace.categories.identity');
            case 'wiki':
                return t('integrations.marketplace.categories.wiki');
            case 'scm_cicd':
                return t('integrations.marketplace.categories.scm_cicd');
            case 'chat_ops':
                return t('integrations.marketplace.categories.chat_ops');
            case 'email':
                return t('integrations.marketplace.categories.email');
            case 'monitoring':
                return t('integrations.marketplace.categories.monitoring');
            default:
                return cat;
        }
    };

    const healthLabel = (state: string): string => {
        switch (state.toLowerCase()) {
            case 'healthy':
                return t('integrations.marketplace.healthStates.healthy');
            case 'degraded':
                return t('integrations.marketplace.healthStates.degraded');
            case 'unhealthy':
                return t('integrations.marketplace.healthStates.unhealthy');
            case 'unknown':
                return t('integrations.marketplace.healthStates.unknown');
            default:
                return state;
        }
    };

    const secretFields = activeDescriptor?.secret_fields ?? ['api_token', 'webhook_secret'];

    return (
        <div className="space-y-6" data-testid="hub-marketplace-panel">
            {!!managedData?.unlinked_sync && (
                <p
                    role="alert"
                    className="flex items-start gap-2 rounded-md border border-[var(--warning-fg)]/25 bg-[var(--warning-bg)] px-3.5 py-2.5 text-xs text-[var(--warning-fg)]"
                >
                    <AlertTriangle className="mt-0.5 size-4 shrink-0" />
                    <span>
                        {vi
                            ? 'Kết nối đồng bộ cũ chưa liên kết, cần đối soát trước khi dùng:'
                            : 'Unlinked sync connections retained. Reconcile before use:'}{' '}
                        {managedData.unlinked_sync}
                    </span>
                </p>
            )}

            {managedData && managedCatalog.fresh && (
                <DevelopmentApps
                    data={managedData}
                    org={org}
                    project={managedProjectScope}
                    sync={false}
                    vi={vi}
                    reload={() => setManagedEpoch((n) => n + 1)}
                />
            )}

            {/* Search & Category Filter */}
            <div className="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
                <div className="relative flex-1 max-w-md">
                    <Search className="pointer-events-none absolute left-2.5 top-2.5 h-4 w-4 text-[var(--text-muted)]" />
                    <Input
                        value={search}
                        onChange={(e) => setSearch(e.target.value)}
                        placeholder={t('integrations.marketplace.searchPlaceholder')}
                        className="pl-9"
                        data-testid="marketplace-search-input"
                    />
                </div>
                <div className="flex flex-wrap items-center gap-1.5">
                    <Button
                        type="button"
                        size="sm"
                        variant={categoryFilter === 'all' ? 'default' : 'outline'}
                        onClick={() => setCategoryFilter('all')}
                    >
                        {t('integrations.marketplace.allCategories')}
                    </Button>
                    {hasSyncApps && (
                        <Button
                            type="button"
                            size="sm"
                            variant={categoryFilter === 'sync' ? 'default' : 'outline'}
                            onClick={() => setCategoryFilter('sync')}
                            data-testid="marketplace-filter-sync"
                        >
                            {vi ? 'Đồng bộ (Sync)' : 'Sync'}
                        </Button>
                    )}
                    {hasPrivateApps && (
                        <Button
                            type="button"
                            size="sm"
                            variant={categoryFilter === 'managed' ? 'default' : 'outline'}
                            onClick={() => setCategoryFilter('managed')}
                            data-testid="marketplace-filter-managed"
                        >
                            {vi ? 'Ứng dụng riêng' : 'Private apps'}
                        </Button>
                    )}
                    {CATEGORIES.map((cat) => (
                        <Button
                            key={cat}
                            type="button"
                            size="sm"
                            variant={categoryFilter === cat ? 'default' : 'outline'}
                            onClick={() => setCategoryFilter(cat)}
                        >
                            {categoryLabel(cat)}
                        </Button>
                    ))}
                </div>
            </div>

            {/* Installed Apps */}
            <div className="space-y-3">
                <h2 className="text-sm font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                    {t('integrations.marketplace.installedApps')} ({totalInstalledCount})
                </h2>

                {totalInstalledCount === 0 ? (
                    <EmptyState
                        variant="generic"
                        title={t('integrations.marketplace.installedApps')}
                        description={t('integrations.marketplace.noInstalled')}
                    />
                ) : (
                    <div className="grid gap-3 md:grid-cols-2">
                        {filteredInstallations.map((inst) => {
                            const proj = inst.project_id ? projects.find((p) => p.id === inst.project_id) : null;
                            return (
                                <Card key={inst.id} data-testid={`installed-app-card-${inst.id}`}>
                                    <CardContent className="p-4 space-y-3">
                                        <div className="flex items-start justify-between gap-2">
                                            <div className="min-w-0 space-y-1">
                                                <div className="flex flex-wrap items-center gap-2">
                                                    <PluginIcon
                                                        icon={inst.category}
                                                        className="h-4 w-4 text-[var(--accent-fg)] shrink-0"
                                                    />
                                                    <span className="font-semibold text-[var(--text-primary)] truncate">
                                                        {inst.display_name}
                                                    </span>
                                                    <Badge variant="outline" className="text-[10px]">
                                                        {categoryLabel(inst.category)}
                                                    </Badge>
                                                </div>
                                                <div className="flex flex-wrap items-center gap-1.5 text-xs text-[var(--text-muted)]">
                                                    <span className="font-mono text-[11px]">{inst.plugin_id}</span>
                                                    <span>·</span>
                                                    <Badge variant="outline" className="text-[10px]">
                                                        {proj
                                                            ? `${proj.key} — ${proj.name}`
                                                            : t('integrations.marketplace.orgScopeBadge')}
                                                    </Badge>
                                                    <Badge
                                                        variant={healthBadgeVariant(inst.health_status)}
                                                        className="text-[10px]"
                                                        data-testid={`app-health-badge-${inst.id}`}
                                                    >
                                                        {healthLabel(inst.health_status)}
                                                    </Badge>
                                                </div>
                                            </div>
                                            <Switch
                                                checked={inst.enabled}
                                                onCheckedChange={() => toggleEnabled(inst)}
                                                aria-label={t('common.enabled')}
                                            />
                                        </div>

                                        <div className="flex flex-wrap items-center justify-between gap-2 border-t border-[var(--border-subtle)] pt-2.5">
                                            <Button
                                                type="button"
                                                size="sm"
                                                variant="outline"
                                                disabled={checkingId === inst.id}
                                                onClick={() => void runHealthCheck(inst)}
                                                data-testid={`health-check-btn-${inst.id}`}
                                            >
                                                <Activity className="mr-1.5 h-3.5 w-3.5" />
                                                {t('integrations.marketplace.healthCheck')}
                                            </Button>
                                            <div className="flex items-center gap-1.5">
                                                <Button
                                                    type="button"
                                                    size="sm"
                                                    variant="ghost"
                                                    onClick={() => openConfigureModal(inst)}
                                                    data-testid={`configure-app-btn-${inst.id}`}
                                                >
                                                    <Settings2 className="mr-1 h-3.5 w-3.5" />
                                                    {t('integrations.marketplace.configureApp')}
                                                </Button>
                                                <Button
                                                    type="button"
                                                    size="sm"
                                                    variant="ghost"
                                                    className="text-[var(--danger-fg)]"
                                                    aria-label={t('common.delete')}
                                                    onClick={() => setUninstallTarget(inst)}
                                                >
                                                    <Trash2 className="h-3.5 w-3.5" />
                                                </Button>
                                            </div>
                                        </div>
                                    </CardContent>
                                </Card>
                            );
                        })}
                        {filteredInstalledManagedApps.map((app) => {
                            const isEnabled = Boolean(app.binding?.enabled);
                            const scopeLabel =
                                managedProjectScope !== null
                                    ? (() => {
                                          const p = projects.find((item) => item.id === managedProjectScope);
                                          return p ? `${p.key} — ${p.name}` : `#${managedProjectScope}`;
                                      })()
                                    : t('integrations.marketplace.orgScopeBadge');
                            return (
                                <Card key={`managed-${app.app}`} data-testid={`installed-managed-app-${app.app}`}>
                                    <CardContent className="p-4 space-y-3">
                                        <div className="flex items-start justify-between gap-2">
                                            <div className="min-w-0 space-y-1">
                                                <div className="flex flex-wrap items-center gap-2">
                                                    {app.sync ? (
                                                        <RefreshCw className="h-4 w-4 text-[var(--accent-fg)] shrink-0" />
                                                    ) : (
                                                        <Package className="h-4 w-4 text-[var(--accent-fg)] shrink-0" />
                                                    )}
                                                    <span className="font-semibold text-[var(--text-primary)] truncate">
                                                        {formatManagedAppName(app)}
                                                    </span>
                                                    <Badge variant="outline" className="text-[10px]">
                                                        {app.sync
                                                            ? vi
                                                                ? 'Đồng bộ (Sync)'
                                                                : 'Sync'
                                                            : vi
                                                              ? 'Ứng dụng riêng'
                                                              : 'Private app'}
                                                    </Badge>
                                                </div>
                                                <div className="flex flex-wrap items-center gap-1.5 text-xs text-[var(--text-muted)]">
                                                    <span className="font-mono text-[11px]">{app.app}</span>
                                                    <span>·</span>
                                                    <Badge variant="outline" className="text-[10px]">
                                                        {scopeLabel}
                                                    </Badge>
                                                    <Badge
                                                        variant={
                                                            app.blocked ? 'danger' : isEnabled ? 'success' : 'warning'
                                                        }
                                                        className="text-[10px]"
                                                    >
                                                        {app.blocked
                                                            ? vi
                                                                ? 'Bị chặn'
                                                                : 'Blocked'
                                                            : isEnabled
                                                              ? vi
                                                                  ? 'Đang bật'
                                                                  : 'Enabled'
                                                              : vi
                                                                ? 'Đã cài · Chưa bật'
                                                                : 'Installed · Disabled'}
                                                    </Badge>
                                                </div>
                                            </div>
                                            <Badge variant="outline" className="font-mono text-[10px] shrink-0">
                                                v{managedAppVersion(app)}
                                            </Badge>
                                        </div>

                                        <div className="flex flex-wrap items-center justify-between gap-2 border-t border-[var(--border-subtle)] pt-2.5">
                                            <span className="text-xs text-[var(--text-muted)]">
                                                {app.projects.length > 0
                                                    ? vi
                                                        ? `${app.projects.length} dự án đang dùng`
                                                        : `${app.projects.length} project(s) scoped`
                                                    : app.publisher}
                                            </span>
                                            <Button
                                                type="button"
                                                size="sm"
                                                variant="outline"
                                                onClick={() => {
                                                    setManagedError(false);
                                                    setActiveManagedAppId(app.app);
                                                }}
                                                data-testid={`configure-managed-app-btn-${app.app}`}
                                            >
                                                <Settings2 className="mr-1 h-3.5 w-3.5" />
                                                {t('integrations.marketplace.configureApp')}
                                            </Button>
                                        </div>
                                    </CardContent>
                                </Card>
                            );
                        })}
                    </div>
                )}
            </div>

            {/* Catalog */}
            <div className="space-y-3">
                <h2 className="text-sm font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                    {t('integrations.marketplace.catalogTitle')} ({totalCatalogCount})
                </h2>

                {totalCatalogCount === 0 ? (
                    <EmptyState
                        variant="generic"
                        title={t('integrations.marketplace.catalogTitle')}
                        description={t('integrations.marketplace.noCatalogMatch')}
                    />
                ) : (
                    <div className="grid gap-3 md:grid-cols-2 lg:grid-cols-3">
                        {filteredCatalog.map((desc) => {
                            const isInstalledOrg = installations.some(
                                (inst) => inst.plugin_id === desc.id && inst.project_id === null,
                            );
                            return (
                                <Card key={desc.id} className="flex flex-col" data-testid={`catalog-card-${desc.id}`}>
                                    <CardHeader className="pb-2">
                                        <div className="flex items-start justify-between gap-2">
                                            <CardTitle className="flex items-center gap-2 text-sm">
                                                <PluginIcon
                                                    icon={desc.category}
                                                    className="h-4 w-4 text-[var(--accent-fg)] shrink-0"
                                                />
                                                <span>{desc.name}</span>
                                            </CardTitle>
                                            <Badge variant="outline" className="font-mono text-[10px] shrink-0">
                                                {t('integrations.marketplace.versionLabel', { version: desc.version })}
                                            </Badge>
                                        </div>
                                    </CardHeader>
                                    <CardContent className="flex flex-1 flex-col justify-between gap-3 pt-0">
                                        <div className="space-y-2">
                                            <p className="text-xs text-[var(--text-muted)]">{desc.description}</p>
                                            <div className="flex flex-wrap gap-1">
                                                <Badge variant="default" className="text-[10px]">
                                                    {categoryLabel(desc.category)}
                                                </Badge>
                                                {desc.supports_org_scope && (
                                                    <Badge variant="outline" className="text-[10px]">
                                                        {t('integrations.marketplace.supportsOrg')}
                                                    </Badge>
                                                )}
                                                {desc.supports_project_scope && (
                                                    <Badge variant="outline" className="text-[10px]">
                                                        <Layers className="mr-1 h-2.5 w-2.5" />
                                                        {t('integrations.marketplace.supportsProject')}
                                                    </Badge>
                                                )}
                                                {desc.ui_slots.length > 0 && (
                                                    <Badge variant="outline" className="text-[10px]">
                                                        {t('integrations.marketplace.uiSlotsCount', {
                                                            count: desc.ui_slots.length,
                                                        })}
                                                    </Badge>
                                                )}
                                                {desc.automation_actions.length > 0 && (
                                                    <Badge variant="outline" className="text-[10px]">
                                                        {t('integrations.marketplace.actionsCount', {
                                                            count: desc.automation_actions.length,
                                                        })}
                                                    </Badge>
                                                )}
                                            </div>
                                        </div>

                                        <div className="flex items-center justify-between pt-2 border-t border-[var(--border-subtle)]">
                                            {isInstalledOrg ? (
                                                <span className="inline-flex items-center gap-1 text-xs font-medium text-[var(--success-fg)]">
                                                    <CheckCircle2 className="h-3.5 w-3.5" />
                                                    {t('integrations.marketplace.orgScopeBadge')}
                                                </span>
                                            ) : (
                                                <span className="text-[11px] font-mono text-[var(--text-muted)]">
                                                    {desc.id}
                                                </span>
                                            )}
                                            <Button
                                                type="button"
                                                size="sm"
                                                onClick={() => openInstallModal(desc)}
                                                data-testid={`install-app-btn-${desc.id}`}
                                            >
                                                <Plus className="mr-1 h-3.5 w-3.5" />
                                                {t('integrations.marketplace.installApp')}
                                            </Button>
                                        </div>
                                    </CardContent>
                                </Card>
                            );
                        })}

                        {filteredManagedApps.map((app) => {
                            const installed = isManagedAppInstalled(app);
                            const enabledInScope = Boolean(app.binding?.enabled);
                            const prettyName = formatManagedAppName(app);
                            return (
                                <Card
                                    key={`catalog-managed-${app.app}`}
                                    className="flex flex-col"
                                    data-testid={`catalog-card-${app.app}`}
                                >
                                    <CardHeader className="pb-2">
                                        <div className="flex items-start justify-between gap-2">
                                            <CardTitle className="flex items-center gap-2 text-sm">
                                                {app.sync ? (
                                                    <RefreshCw className="h-4 w-4 text-[var(--accent-fg)] shrink-0" />
                                                ) : (
                                                    <Package className="h-4 w-4 text-[var(--accent-fg)] shrink-0" />
                                                )}
                                                <span>{prettyName}</span>
                                            </CardTitle>
                                            <Badge variant="outline" className="font-mono text-[10px] shrink-0">
                                                v{managedAppVersion(app)}
                                            </Badge>
                                        </div>
                                    </CardHeader>
                                    <CardContent className="flex flex-1 flex-col justify-between gap-3 pt-0">
                                        <div className="space-y-2">
                                            <p className="text-xs text-[var(--text-muted)]">
                                                {app.sync
                                                    ? vi
                                                        ? `Đồng bộ và nhập dữ liệu từ ${prettyName.replace(/ Sync$/, '')} vào tổ chức hoặc dự án.`
                                                        : `Sync and import projects, issues, and history from ${prettyName.replace(/ Sync$/, '')}.`
                                                    : vi
                                                      ? `Ứng dụng được hệ thống duyệt phát hành bởi ${app.publisher}.`
                                                      : `System-approved managed app published by ${app.publisher}.`}
                                            </p>
                                            <div className="flex flex-wrap gap-1">
                                                <Badge variant="default" className="text-[10px]">
                                                    {app.sync
                                                        ? vi
                                                            ? 'Đồng bộ (Sync)'
                                                            : 'Sync'
                                                        : vi
                                                          ? 'Ứng dụng riêng'
                                                          : 'Private app'}
                                                </Badge>
                                                <Badge variant="outline" className="text-[10px]">
                                                    {t('integrations.marketplace.supportsOrg')}
                                                </Badge>
                                                <Badge variant="outline" className="text-[10px]">
                                                    <Layers className="mr-1 h-2.5 w-2.5" />
                                                    {t('integrations.marketplace.supportsProject')}
                                                </Badge>
                                            </div>
                                        </div>

                                        <div className="flex items-center justify-between pt-2 border-t border-[var(--border-subtle)]">
                                            {installed ? (
                                                <span
                                                    className={`inline-flex items-center gap-1 text-xs font-medium ${
                                                        enabledInScope
                                                            ? 'text-[var(--success-fg)]'
                                                            : 'text-[var(--text-muted)]'
                                                    }`}
                                                >
                                                    <CheckCircle2 className="h-3.5 w-3.5" />
                                                    {enabledInScope
                                                        ? vi
                                                            ? 'Đang bật'
                                                            : 'Enabled'
                                                        : vi
                                                          ? 'Đã cài'
                                                          : 'Installed'}
                                                </span>
                                            ) : (
                                                <span className="text-[11px] font-mono text-[var(--text-muted)]">
                                                    {app.app}
                                                </span>
                                            )}
                                            <Button
                                                type="button"
                                                size="sm"
                                                variant={installed ? 'outline' : 'default'}
                                                onClick={() => {
                                                    setManagedError(false);
                                                    setActiveManagedAppId(app.app);
                                                }}
                                                data-testid={`install-app-btn-${app.app}`}
                                            >
                                                {installed ? (
                                                    <>
                                                        <Settings2 className="mr-1 h-3.5 w-3.5" />
                                                        {t('integrations.marketplace.configureApp')}
                                                    </>
                                                ) : (
                                                    <>
                                                        <Plus className="mr-1 h-3.5 w-3.5" />
                                                        {t('integrations.marketplace.installApp')}
                                                    </>
                                                )}
                                            </Button>
                                        </div>
                                    </CardContent>
                                </Card>
                            );
                        })}
                    </div>
                )}
            </div>

            {/* Install / Configure Modal */}
            <Dialog open={modalOpen} onOpenChange={setModalOpen}>
                <DialogContent
                    className="max-h-[85dvh] max-w-xl"
                    header={
                        <DialogHeader>
                            <DialogTitle>
                                {editingInst
                                    ? t('integrations.marketplace.configureApp')
                                    : t('integrations.marketplace.installApp')}
                                {activeDescriptor ? ` — ${activeDescriptor.name}` : ''}
                            </DialogTitle>
                            <DialogDescription>
                                {activeDescriptor?.description || editingInst?.plugin_id}
                            </DialogDescription>
                        </DialogHeader>
                    }
                >
                    <form onSubmit={submitModal} className="space-y-4">
                        <div className="grid gap-3 sm:grid-cols-2">
                            <div className="space-y-1">
                                <Label className="text-xs">{t('integrations.marketplace.displayName')}</Label>
                                <Input value={displayName} onChange={(e) => setDisplayName(e.target.value)} required />
                            </div>
                            {!editingInst && activeDescriptor?.supports_project_scope && (
                                <div className="space-y-1">
                                    <Label className="text-xs">{t('integrations.marketplace.scopeLabel')}</Label>
                                    <Select value={scopeProjectId} onValueChange={setScopeProjectId}>
                                        <SelectTrigger>
                                            <SelectValue />
                                        </SelectTrigger>
                                        <SelectContent>
                                            {activeDescriptor.supports_org_scope && (
                                                <SelectItem value="__org__">
                                                    {t('integrations.marketplace.scopeOrg')}
                                                </SelectItem>
                                            )}
                                            {projects.map((p) => (
                                                <SelectItem key={p.id} value={String(p.id)}>
                                                    {p.key} — {p.name}
                                                </SelectItem>
                                            ))}
                                        </SelectContent>
                                    </Select>
                                </div>
                            )}
                        </div>

                        <div className="space-y-1">
                            <Label className="text-xs">{t('integrations.marketplace.configJson')}</Label>
                            {editingInst && (
                                <p className="text-xs text-[var(--text-muted)]">
                                    {t('integrations.marketplace.configPatchHint')}
                                </p>
                            )}
                            <Textarea
                                rows={4}
                                value={configText}
                                onChange={(e) => setConfigText(e.target.value)}
                                className="font-mono text-xs"
                            />
                        </div>

                        {secretFields.length > 0 && (
                            <div className="rounded-md border border-[var(--border-default)] bg-[var(--bg-subtle)] p-3 space-y-2.5">
                                <div>
                                    <p className="text-xs font-semibold text-[var(--text-primary)]">
                                        {t('integrations.marketplace.secretsTitle')}
                                    </p>
                                    <p className="text-[11px] text-[var(--text-muted)]">
                                        {t('integrations.marketplace.secretsHint')}
                                    </p>
                                </div>
                                <div className="grid gap-2 sm:grid-cols-2">
                                    {secretFields.map((fieldKey) => (
                                        <div key={fieldKey} className="space-y-1">
                                            <Label className="font-mono text-[11px]">{fieldKey}</Label>
                                            <Input
                                                type="password"
                                                autoComplete="new-password"
                                                value={secretValues[fieldKey] ?? ''}
                                                onChange={(e) =>
                                                    setSecretValues((prev) => ({
                                                        ...prev,
                                                        [fieldKey]: e.target.value,
                                                    }))
                                                }
                                                placeholder={
                                                    editingInst
                                                        ? t('integrations.marketplace.secretsUnchangedPlaceholder')
                                                        : fieldKey
                                                }
                                            />
                                        </div>
                                    ))}
                                </div>
                            </div>
                        )}

                        <div className="space-y-1">
                            <Label className="text-xs">{t('integrations.marketplace.ssrfAllowlist')}</Label>
                            <Textarea
                                rows={2}
                                value={allowlistText}
                                onChange={(e) => setAllowlistText(e.target.value)}
                                placeholder={'10.0.0.0/8\n*.corp.local\ngitlab.internal'}
                                className="font-mono text-xs"
                            />
                            <p className="text-[11px] text-[var(--text-muted)]">
                                {t('integrations.marketplace.ssrfAllowlistHint')}
                            </p>
                        </div>

                        <div className="space-y-1">
                            <Label className="text-xs">{t('integrations.marketplace.customCaPem')}</Label>
                            <Textarea
                                rows={3}
                                value={customCaPem}
                                onChange={(e) => setCustomCaPem(e.target.value)}
                                placeholder="-----BEGIN CERTIFICATE-----"
                                className="font-mono text-xs"
                            />
                            {editingInst?.has_custom_ca_pem && !customCaPem.trim() && (
                                <label className="flex items-center gap-2 text-xs">
                                    <Switch checked={removeCustomCa} onCheckedChange={setRemoveCustomCa} />
                                    {t('integrations.marketplace.removeCustomCa')}
                                </label>
                            )}
                        </div>

                        <div className="flex flex-col gap-2 rounded-md border border-[var(--border-subtle)] p-2.5">
                            <label className="flex items-center justify-between gap-2 text-xs">
                                <span>
                                    <span className="font-medium text-[var(--text-primary)]">
                                        {t('integrations.marketplace.allowInsecureTls')}
                                    </span>
                                    <span className="block text-[11px] text-[var(--text-muted)]">
                                        {t('integrations.marketplace.allowInsecureTlsHint')}
                                    </span>
                                </span>
                                <Switch checked={allowInsecureTls} onCheckedChange={setAllowInsecureTls} />
                            </label>
                            <label className="flex items-center justify-between gap-2 text-xs">
                                <span className="font-medium text-[var(--text-primary)]">{t('common.enabled')}</span>
                                <Switch checked={enabled} onCheckedChange={setEnabled} />
                            </label>
                        </div>

                        {formError && (
                            <p className="flex items-center gap-1.5 text-xs text-[var(--danger-fg)]">
                                <ShieldAlert className="h-3.5 w-3.5 shrink-0" />
                                <span>{formError}</span>
                            </p>
                        )}

                        <div className="flex justify-end gap-2">
                            <Button type="button" variant="ghost" onClick={() => setModalOpen(false)}>
                                {t('common.cancel')}
                            </Button>
                            <Button type="submit" disabled={submitting}>
                                {t('common.save')}
                            </Button>
                        </div>
                    </form>
                </DialogContent>
            </Dialog>

            {/* Managed & Sync App Install / Configure Modal */}
            <Dialog open={Boolean(activeManagedAppId)} onOpenChange={(open) => !open && setActiveManagedAppId(null)}>
                <DialogContent
                    className="max-h-[85dvh] max-w-2xl"
                    header={
                        <DialogHeader>
                            <DialogTitle>
                                {activeManagedApp
                                    ? `${isManagedAppInstalled(activeManagedApp) ? t('integrations.marketplace.configureApp') : t('integrations.marketplace.installApp')} — ${formatManagedAppName(activeManagedApp)}`
                                    : t('integrations.marketplace.configureApp')}
                            </DialogTitle>
                            <DialogDescription>
                                {activeManagedApp?.sync
                                    ? t('integrations.marketplace.syncAppIntro')
                                    : vi
                                      ? 'Chọn phạm vi áp dụng (Tổ chức hoặc Dự án) để cài đặt và cấu hình ứng dụng.'
                                      : 'Choose organization or project scope to install and configure this app.'}
                            </DialogDescription>
                        </DialogHeader>
                    }
                >
                    <div className="space-y-4">
                        <div className="flex flex-wrap items-center justify-between gap-2 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 py-2">
                            <Label htmlFor="managed-modal-scope" className="text-xs text-[var(--text-muted)]">
                                {vi ? 'Phạm vi quản lý' : 'Manage scope'}
                            </Label>
                            <Select
                                value={managedProjectScope === null ? '__org__' : String(managedProjectScope)}
                                onValueChange={(val) => setManagedProjectScope(val === '__org__' ? null : Number(val))}
                                disabled={managedBusy}
                            >
                                <SelectTrigger id="managed-modal-scope" className="h-8 w-[240px] text-xs">
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    <SelectItem value="__org__">{vi ? 'Tổ chức' : 'Organization'}</SelectItem>
                                    {projects.map((p) => (
                                        <SelectItem key={p.id} value={String(p.id)}>
                                            {p.key} · {p.name}
                                        </SelectItem>
                                    ))}
                                </SelectContent>
                            </Select>
                        </div>

                        {(managedError || managedCatalog.failed) && (
                            <p
                                role="alert"
                                className="flex items-start gap-2 rounded-md border border-[var(--danger-fg)]/30 bg-[var(--danger-bg)] px-3 py-2 text-xs text-[var(--danger-fg)]"
                            >
                                <ShieldAlert className="mt-0.5 size-4 shrink-0" />
                                <span>
                                    {vi
                                        ? 'Kiểm tra quyền, thông tin bắt buộc và trạng thái. Tải lại trước khi thử lại.'
                                        : 'Check permissions, required fields and current state. Reload before retrying.'}
                                </span>
                            </p>
                        )}

                        {activeManagedApp && isOneStepSyncApp(activeManagedApp) && (
                            <div className="space-y-3 rounded-md border border-[var(--accent-fg)]/25 bg-[var(--accent-soft)] p-4">
                                <p className="text-sm text-[var(--text-primary)]">
                                    {t('integrations.marketplace.turnOnSyncHint')}
                                </p>
                                <Button
                                    type="button"
                                    disabled={managedBusy}
                                    onClick={() => void turnOnManagedApp(activeManagedApp.app)}
                                >
                                    {t('integrations.marketplace.turnOnSync', {
                                        name: formatManagedAppName(activeManagedApp),
                                    })}
                                </Button>
                            </div>
                        )}

                        {activeManagedApp?.sync && activeManagedApp.binding?.enabled && (
                            <p className="flex flex-wrap items-center justify-between gap-2 rounded-md bg-[var(--success-bg)] px-3 py-2 text-xs text-[var(--success-fg)]">
                                <span>{t('integrations.marketplace.syncIsOn')}</span>
                                <a className="font-medium underline" href="/admin/integrations?tab=sync">
                                    {t('integrations.marketplace.startImport')}
                                </a>
                            </p>
                        )}

                        {managedData && activeManagedApp && !isOneStepSyncApp(activeManagedApp) && (
                            <fieldset className="m-0 min-w-0 border-0 p-0" disabled={managedBusy}>
                                <RegistrationCard
                                    key={[
                                        managedData.organization_id,
                                        managedProjectScope,
                                        activeManagedApp.app,
                                        activeManagedApp.revision,
                                        activeManagedApp.org_revision,
                                        activeManagedApp.catalog_revision,
                                    ].join(':')}
                                    a={activeManagedApp}
                                    send={(change) => void sendManagedCommand(activeManagedApp, change)}
                                    onDone={() => {
                                        setManagedEpoch((n) => n + 1);
                                        onManagedAppsChanged?.();
                                    }}
                                    project={managedProjectScope}
                                    org={managedData.organization_id}
                                    vi={vi}
                                />
                            </fieldset>
                        )}
                    </div>
                </DialogContent>
            </Dialog>

            {/* Uninstall Confirm */}
            <AlertDialog open={Boolean(uninstallTarget)} onOpenChange={(open) => !open && setUninstallTarget(null)}>
                <AlertDialogContent>
                    <AlertDialogHeader>
                        <AlertDialogTitle>{t('integrations.marketplace.uninstallTitle')}</AlertDialogTitle>
                        <AlertDialogDescription>
                            {t('integrations.marketplace.uninstallDesc', { name: uninstallTarget?.display_name ?? '' })}
                        </AlertDialogDescription>
                    </AlertDialogHeader>
                    <AlertDialogFooter>
                        <AlertDialogCancel>{t('common.cancel')}</AlertDialogCancel>
                        <AlertDialogAction onClick={confirmUninstall}>{t('common.delete')}</AlertDialogAction>
                    </AlertDialogFooter>
                </AlertDialogContent>
            </AlertDialog>
        </div>
    );
}
