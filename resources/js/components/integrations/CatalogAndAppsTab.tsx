import type { ButtonHTMLAttributes, ReactNode } from 'react';
import { router } from '@inertiajs/react';
import { useId, useMemo, useState } from 'react';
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
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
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
import {
    Activity,
    AlertTriangle,
    CheckCircle2,
    Package,
    Plus,
    RefreshCw,
    Search,
    Settings2,
    ShieldAlert,
} from 'lucide-react';
import {
    SettingsCard,
    SettingsEmpty,
    SettingsField,
    SettingsIcon,
    SettingsNote,
    SettingsRow,
    SettingsRows,
} from '@/components/settings/SettingsPrimitives';
import { DeleteButton, FormActions, FormSwitch, FormSwitches } from '@/components/integrations/ConnectionParts';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Label } from '@/components/ui/label';
import { Switch } from '@/components/ui/switch';
import { Textarea } from '@/components/ui/textarea';
import { Input } from '@/components/ui/input';
import { cn } from '@/lib/utils';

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
    const id = useId();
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
                        `${inst.display_name}: ${healthLabel(resolvedState)}${resolvedMessage ? ` — ${resolvedMessage}` : ''}`,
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

    const managedKindLabel = (sync: unknown): string => {
        if (sync) return vi ? 'Đồng bộ (Sync)' : 'Sync';
        return vi ? 'Ứng dụng riêng' : 'Private app';
    };

    const secretFields = activeDescriptor?.secret_fields ?? ['api_token', 'webhook_secret'];

    return (
        <div className="space-y-6" data-testid="hub-marketplace-panel">
            {!!managedData?.unlinked_sync && (
                <SettingsNote role="alert" icon={AlertTriangle} tone="warning">
                    {vi
                        ? 'Kết nối đồng bộ cũ chưa liên kết, cần đối soát trước khi dùng:'
                        : 'Unlinked sync connections retained. Reconcile before use:'}{' '}
                    {managedData.unlinked_sync}
                </SettingsNote>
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

            <div className="flex flex-col gap-3 xl:flex-row xl:items-center xl:justify-between">
                <div className="relative w-full xl:max-w-xs">
                    <Search className="pointer-events-none absolute top-1/2 left-2.5 h-4 w-4 -translate-y-1/2 text-[var(--text-muted)]" />
                    <Input
                        value={search}
                        onChange={(e) => setSearch(e.target.value)}
                        placeholder={t('integrations.marketplace.searchPlaceholder')}
                        aria-label={t('integrations.marketplace.searchPlaceholder')}
                        className="pl-9 max-sm:h-11"
                        data-testid="marketplace-search-input"
                    />
                </div>
                <div className="flex max-w-full flex-wrap gap-1 rounded-md border border-[var(--border-default)] bg-[var(--bg-subtle)] p-1">
                    <FilterButton active={categoryFilter === 'all'} onClick={() => setCategoryFilter('all')}>
                        {t('integrations.marketplace.allCategories')}
                    </FilterButton>
                    {hasSyncApps && (
                        <FilterButton
                            active={categoryFilter === 'sync'}
                            onClick={() => setCategoryFilter('sync')}
                            data-testid="marketplace-filter-sync"
                        >
                            {vi ? 'Đồng bộ (Sync)' : 'Sync'}
                        </FilterButton>
                    )}
                    {hasPrivateApps && (
                        <FilterButton
                            active={categoryFilter === 'managed'}
                            onClick={() => setCategoryFilter('managed')}
                            data-testid="marketplace-filter-managed"
                        >
                            {vi ? 'Ứng dụng riêng' : 'Private apps'}
                        </FilterButton>
                    )}
                    {CATEGORIES.map((cat) => (
                        <FilterButton key={cat} active={categoryFilter === cat} onClick={() => setCategoryFilter(cat)}>
                            {categoryLabel(cat)}
                        </FilterButton>
                    ))}
                </div>
            </div>

            <SettingsCard
                title={t('integrations.marketplace.installedApps')}
                count={totalInstalledCount > 0 ? totalInstalledCount : undefined}
            >
                {totalInstalledCount === 0 ? (
                    <SettingsEmpty>{t('integrations.marketplace.noInstalled')}</SettingsEmpty>
                ) : (
                    <SettingsRows>
                        {filteredInstallations.map((inst) => {
                            const proj = inst.project_id ? projects.find((p) => p.id === inst.project_id) : null;
                            return (
                                <SettingsRow
                                    key={inst.id}
                                    data-testid={`installed-app-card-${inst.id}`}
                                    media={<AppIcon category={inst.category} />}
                                    title={inst.display_name}
                                    meta={
                                        <Badge
                                            variant={healthBadgeVariant(inst.health_status)}
                                            data-testid={`app-health-badge-${inst.id}`}
                                        >
                                            {healthLabel(inst.health_status)}
                                        </Badge>
                                    }
                                    description={[
                                        categoryLabel(inst.category),
                                        proj
                                            ? `${proj.key} — ${proj.name}`
                                            : t('integrations.marketplace.orgScopeBadge'),
                                        inst.plugin_id,
                                    ].join(' · ')}
                                    inactive={!inst.enabled}
                                    actions={
                                        <>
                                            <Button
                                                type="button"
                                                size="sm"
                                                variant="ghost"
                                                className="max-sm:h-11"
                                                disabled={checkingId === inst.id}
                                                onClick={() => void runHealthCheck(inst)}
                                                data-testid={`health-check-btn-${inst.id}`}
                                            >
                                                <Activity className="mr-1.5 h-3.5 w-3.5" />
                                                {t('integrations.marketplace.healthCheck')}
                                            </Button>
                                            <Button
                                                type="button"
                                                size="sm"
                                                variant="outline"
                                                className="max-sm:h-11"
                                                onClick={() => openConfigureModal(inst)}
                                                data-testid={`configure-app-btn-${inst.id}`}
                                            >
                                                <Settings2 className="mr-1.5 h-3.5 w-3.5" />
                                                {t('integrations.marketplace.configureApp')}
                                            </Button>
                                            <span className="flex items-center justify-center max-sm:min-h-11 lg:w-10">
                                                <Switch
                                                    checked={inst.enabled}
                                                    onCheckedChange={() => toggleEnabled(inst)}
                                                    aria-label={`${t('common.enabled')}: ${inst.display_name}`}
                                                />
                                            </span>
                                            <DeleteButton
                                                name={inst.display_name}
                                                onClick={() => setUninstallTarget(inst)}
                                            />
                                        </>
                                    }
                                />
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
                                <SettingsRow
                                    key={`managed-${app.app}`}
                                    data-testid={`installed-managed-app-${app.app}`}
                                    icon={app.sync ? RefreshCw : Package}
                                    title={formatManagedAppName(app)}
                                    meta={
                                        <>
                                            <span className="text-xs font-normal text-[var(--text-muted)]">
                                                v{managedAppVersion(app)}
                                            </span>
                                            <Badge variant={app.blocked ? 'danger' : isEnabled ? 'success' : 'warning'}>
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
                                        </>
                                    }
                                    description={[
                                        managedKindLabel(app.sync),
                                        scopeLabel,
                                        app.app,
                                        app.projects.length > 0
                                            ? vi
                                                ? `${app.projects.length} dự án đang dùng`
                                                : `${app.projects.length} project(s) scoped`
                                            : app.publisher,
                                    ].join(' · ')}
                                    actions={
                                        <>
                                            <Button
                                                type="button"
                                                size="sm"
                                                variant="outline"
                                                className="max-sm:h-11"
                                                onClick={() => {
                                                    setManagedError(false);
                                                    setActiveManagedAppId(app.app);
                                                }}
                                                data-testid={`configure-managed-app-btn-${app.app}`}
                                            >
                                                <Settings2 className="mr-1.5 h-3.5 w-3.5" />
                                                {t('integrations.marketplace.configureApp')}
                                            </Button>
                                            {/* These apps have no switch or delete here; the space keeps Configure in one column. */}
                                            <span aria-hidden="true" className="hidden lg:block lg:w-20" />
                                        </>
                                    }
                                />
                            );
                        })}
                    </SettingsRows>
                )}
            </SettingsCard>

            <SettingsCard
                title={t('integrations.marketplace.catalogTitle')}
                count={totalCatalogCount > 0 ? totalCatalogCount : undefined}
            >
                {totalCatalogCount === 0 ? (
                    <SettingsEmpty>{t('integrations.marketplace.noCatalogMatch')}</SettingsEmpty>
                ) : (
                    <ul className="grid gap-px border-t border-[var(--border-subtle)] bg-[var(--border-subtle)] md:grid-cols-2 xl:grid-cols-3">
                        {filteredCatalog.map((desc) => {
                            const isInstalledOrg = installations.some(
                                (inst) => inst.plugin_id === desc.id && inst.project_id === null,
                            );
                            return (
                                <CatalogTile
                                    key={desc.id}
                                    data-testid={`catalog-card-${desc.id}`}
                                    icon={<AppIcon category={desc.category} />}
                                    name={desc.name}
                                    version={t('integrations.marketplace.versionLabel', { version: desc.version })}
                                    description={desc.description}
                                    facts={[
                                        categoryLabel(desc.category),
                                        desc.supports_org_scope && t('integrations.marketplace.supportsOrg'),
                                        desc.supports_project_scope && t('integrations.marketplace.supportsProject'),
                                        desc.ui_slots.length > 0 &&
                                            t('integrations.marketplace.uiSlotsCount', {
                                                count: desc.ui_slots.length,
                                            }),
                                        desc.automation_actions.length > 0 &&
                                            t('integrations.marketplace.actionsCount', {
                                                count: desc.automation_actions.length,
                                            }),
                                    ]}
                                    identifier={desc.id}
                                    state={isInstalledOrg ? t('integrations.marketplace.orgScopeBadge') : null}
                                    action={
                                        <Button
                                            type="button"
                                            size="sm"
                                            variant="outline"
                                            className="max-sm:h-11"
                                            aria-label={`${t('integrations.marketplace.installApp')}: ${desc.name}`}
                                            onClick={() => openInstallModal(desc)}
                                            data-testid={`install-app-btn-${desc.id}`}
                                        >
                                            <Plus className="mr-1.5 h-3.5 w-3.5" />
                                            {t('integrations.marketplace.installApp')}
                                        </Button>
                                    }
                                />
                            );
                        })}

                        {filteredManagedApps.map((app) => {
                            const installed = isManagedAppInstalled(app);
                            const enabledInScope = Boolean(app.binding?.enabled);
                            const prettyName = formatManagedAppName(app);
                            const actionLabel = installed
                                ? t('integrations.marketplace.configureApp')
                                : t('integrations.marketplace.installApp');
                            return (
                                <CatalogTile
                                    key={`catalog-managed-${app.app}`}
                                    data-testid={`catalog-card-${app.app}`}
                                    icon={<SettingsIcon icon={app.sync ? RefreshCw : Package} />}
                                    name={prettyName}
                                    version={`v${managedAppVersion(app)}`}
                                    description={
                                        app.sync
                                            ? vi
                                                ? `Đồng bộ và nhập dữ liệu từ ${prettyName.replace(/ Sync$/, '')} vào tổ chức hoặc dự án.`
                                                : `Sync and import projects, issues, and history from ${prettyName.replace(/ Sync$/, '')}.`
                                            : vi
                                              ? `Ứng dụng được hệ thống duyệt phát hành bởi ${app.publisher}.`
                                              : `System-approved managed app published by ${app.publisher}.`
                                    }
                                    facts={[
                                        managedKindLabel(app.sync),
                                        t('integrations.marketplace.supportsOrg'),
                                        t('integrations.marketplace.supportsProject'),
                                    ]}
                                    identifier={app.app}
                                    state={
                                        installed
                                            ? enabledInScope
                                                ? vi
                                                    ? 'Đang bật'
                                                    : 'Enabled'
                                                : vi
                                                  ? 'Đã cài'
                                                  : 'Installed'
                                            : null
                                    }
                                    muted={installed && !enabledInScope}
                                    action={
                                        <Button
                                            type="button"
                                            size="sm"
                                            variant="outline"
                                            className="max-sm:h-11"
                                            aria-label={`${actionLabel}: ${prettyName}`}
                                            onClick={() => {
                                                setManagedError(false);
                                                setActiveManagedAppId(app.app);
                                            }}
                                            data-testid={`install-app-btn-${app.app}`}
                                        >
                                            {installed ? (
                                                <Settings2 className="mr-1.5 h-3.5 w-3.5" />
                                            ) : (
                                                <Plus className="mr-1.5 h-3.5 w-3.5" />
                                            )}
                                            {actionLabel}
                                        </Button>
                                    }
                                />
                            );
                        })}
                    </ul>
                )}
            </SettingsCard>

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
                            <SettingsField id={`${id}-displayName`} label={t('integrations.marketplace.displayName')}>
                                <Input
                                    id={`${id}-displayName`}
                                    value={displayName}
                                    onChange={(e) => setDisplayName(e.target.value)}
                                    required
                                />
                            </SettingsField>
                            {!editingInst && activeDescriptor?.supports_project_scope && (
                                <SettingsField id={`${id}-scopeLabel`} label={t('integrations.marketplace.scopeLabel')}>
                                    <Select value={scopeProjectId} onValueChange={setScopeProjectId}>
                                        <SelectTrigger id={`${id}-scopeLabel`}>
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
                                </SettingsField>
                            )}
                        </div>

                        <SettingsField
                            id={`${id}-configJson`}
                            label={t('integrations.marketplace.configJson')}
                            hint={editingInst ? t('integrations.marketplace.configPatchHint') : undefined}
                        >
                            <Textarea
                                id={`${id}-configJson`}
                                rows={4}
                                value={configText}
                                onChange={(e) => setConfigText(e.target.value)}
                                className="font-mono text-xs"
                            />
                        </SettingsField>

                        {secretFields.length > 0 && (
                            <fieldset className="min-w-0">
                                <legend className="text-xs font-semibold text-[var(--text-secondary)]">
                                    {t('integrations.marketplace.secretsTitle')}
                                </legend>
                                <p className="mt-0.5 mb-3 text-xs text-[var(--text-muted)]">
                                    {t('integrations.marketplace.secretsHint')}
                                </p>
                                <div className="grid gap-3 sm:grid-cols-2">
                                    {secretFields.map((fieldKey) => (
                                        <SettingsField
                                            key={fieldKey}
                                            id={`${id}-secret-${fieldKey}`}
                                            label={<span className="font-mono">{fieldKey}</span>}
                                        >
                                            <Input
                                                id={`${id}-secret-${fieldKey}`}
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
                                        </SettingsField>
                                    ))}
                                </div>
                            </fieldset>
                        )}

                        <SettingsField
                            id={`${id}-ssrfAllowlist`}
                            label={t('integrations.marketplace.ssrfAllowlist')}
                            hint={t('integrations.marketplace.ssrfAllowlistHint')}
                        >
                            <Textarea
                                id={`${id}-ssrfAllowlist`}
                                rows={2}
                                value={allowlistText}
                                onChange={(e) => setAllowlistText(e.target.value)}
                                placeholder={'10.0.0.0/8\n*.corp.local\ngitlab.internal'}
                                className="font-mono text-xs"
                            />
                        </SettingsField>

                        <SettingsField id={`${id}-customCaPem`} label={t('integrations.marketplace.customCaPem')}>
                            <Textarea
                                id={`${id}-customCaPem`}
                                rows={3}
                                value={customCaPem}
                                onChange={(e) => setCustomCaPem(e.target.value)}
                                placeholder="-----BEGIN CERTIFICATE-----"
                                className="font-mono text-xs"
                            />
                            {editingInst?.has_custom_ca_pem && !customCaPem.trim() && (
                                <FormSwitch
                                    label={t('integrations.marketplace.removeCustomCa')}
                                    checked={removeCustomCa}
                                    onCheckedChange={setRemoveCustomCa}
                                />
                            )}
                        </SettingsField>

                        <FormSwitches>
                            <FormSwitch
                                label={t('integrations.marketplace.allowInsecureTls')}
                                hint={t('integrations.marketplace.allowInsecureTlsHint')}
                                checked={allowInsecureTls}
                                onCheckedChange={setAllowInsecureTls}
                            />
                            <FormSwitch label={t('common.enabled')} checked={enabled} onCheckedChange={setEnabled} />
                        </FormSwitches>

                        {formError && (
                            <SettingsNote role="alert" icon={ShieldAlert} tone="danger">
                                {formError}
                            </SettingsNote>
                        )}

                        <FormActions onCancel={() => setModalOpen(false)}>
                            <Button type="submit" disabled={submitting}>
                                {t('common.save')}
                            </Button>
                        </FormActions>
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
                        <div className="space-y-1.5">
                            <Label htmlFor="managed-modal-scope">{vi ? 'Phạm vi quản lý' : 'Manage scope'}</Label>
                            <Select
                                value={managedProjectScope === null ? '__org__' : String(managedProjectScope)}
                                onValueChange={(val) => setManagedProjectScope(val === '__org__' ? null : Number(val))}
                                disabled={managedBusy}
                            >
                                <SelectTrigger id="managed-modal-scope" className="w-full sm:max-w-xs">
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
                            <SettingsNote role="alert" icon={ShieldAlert} tone="danger">
                                {vi
                                    ? 'Kiểm tra quyền, thông tin bắt buộc và trạng thái. Tải lại trước khi thử lại.'
                                    : 'Check permissions, required fields and current state. Reload before retrying.'}
                            </SettingsNote>
                        )}

                        {activeManagedApp && isOneStepSyncApp(activeManagedApp) && (
                            <div className="space-y-3">
                                <p className="text-sm text-[var(--text-secondary)]">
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
                            <SettingsNote tone="success">
                                <div className="flex flex-wrap items-center justify-between gap-2">
                                    <span>{t('integrations.marketplace.syncIsOn')}</span>
                                    <a className="font-medium underline" href="/admin/integrations?tab=sync">
                                        {t('integrations.marketplace.startImport')}
                                    </a>
                                </div>
                            </SettingsNote>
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

function FilterButton({
    active,
    className,
    ...props
}: ButtonHTMLAttributes<HTMLButtonElement> & { active: boolean; 'data-testid'?: string }) {
    return (
        <button
            type="button"
            aria-pressed={active}
            className={cn(
                'cursor-pointer rounded-sm px-2.5 py-1 text-xs font-medium whitespace-nowrap transition-colors focus-visible:ring-2 focus-visible:ring-[var(--accent-primary)] focus-visible:outline-none max-sm:min-h-11 max-sm:px-3',
                active
                    ? 'bg-[var(--bg-elevated)] text-[var(--text-primary)] shadow-2xs'
                    : 'text-[var(--text-secondary)] hover:text-[var(--text-primary)]',
                className,
            )}
            {...props}
        />
    );
}

function AppIcon({ category }: { category: string }) {
    return (
        <span className="flex size-9 shrink-0 items-center justify-center rounded-md bg-[var(--bg-subtle)] text-[var(--text-secondary)]">
            <PluginIcon icon={category} className="size-4" />
        </span>
    );
}

function CatalogTile({
    icon,
    name,
    version,
    description,
    facts,
    identifier,
    state,
    muted = false,
    action,
    'data-testid': testId,
}: {
    icon: ReactNode;
    name: string;
    version: string;
    description: ReactNode;
    facts: (string | false)[];
    identifier: string;
    /** Shown instead of the identifier once the app is installed. */
    state: string | null;
    muted?: boolean;
    action: ReactNode;
    'data-testid': string;
}) {
    return (
        <li className="flex min-w-0 flex-col gap-3 bg-[var(--bg-elevated)] px-5 py-4" data-testid={testId}>
            <div className="flex min-w-0 items-center gap-3">
                {icon}
                <div className="min-w-0">
                    <h3 className="text-sm font-medium wrap-anywhere text-[var(--text-primary)]">{name}</h3>
                    <p className="text-xs text-[var(--text-muted)]">{version}</p>
                </div>
            </div>
            <div className="flex-1 space-y-1.5 text-xs">
                <p className="text-[var(--text-secondary)]">{description}</p>
                <p className="text-[var(--text-muted)]">{facts.filter(Boolean).join(' · ')}</p>
            </div>
            <div className="flex min-w-0 items-center justify-between gap-2">
                {state ? (
                    <span
                        className={cn(
                            'inline-flex items-center gap-1 text-xs font-medium',
                            muted ? 'text-[var(--text-muted)]' : 'text-[var(--success-fg)]',
                        )}
                    >
                        <CheckCircle2 className="h-3.5 w-3.5" />
                        {state}
                    </span>
                ) : (
                    <span
                        className="min-w-0 truncate font-mono text-[11px] text-[var(--text-muted)]"
                        title={identifier}
                    >
                        {identifier}
                    </span>
                )}
                <div className="shrink-0">{action}</div>
            </div>
        </li>
    );
}
