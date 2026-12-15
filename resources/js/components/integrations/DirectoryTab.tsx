import { router } from '@inertiajs/react';
import {
    AlertTriangle,
    CheckCircle2,
    ChevronDown,
    ChevronRight,
    Download,
    Eye,
    KeyRound,
    Pencil,
    Play,
    Plus,
    RefreshCw,
    Server,
    ShieldAlert,
    SlidersHorizontal,
    Trash2,
    XCircle,
} from 'lucide-react';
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
    DirectoryConfigDto,
    DirectoryConnectionReport,
    DirectoryTestAuthResponse,
    LdapEnvStatusDto,
    SyncSummary,
} from '@/types/integrations';

const DEFAULT_USER_FILTER = '(&(objectClass=inetOrgPerson)(|(uid={login})(mail={login})))';
const DEFAULT_GROUP_FILTER = '(objectClass=groupOfNames)';
const DEFAULT_ATTR_MAP = {
    username: 'uid',
    email: 'mail',
    display_name: 'displayName',
    job_title: 'title',
    department: 'department',
    avatar: 'jpegPhoto',
    group_name: 'cn',
    group_member: 'member',
};

const FLAVOR_PRESETS: Record<string, { userFilter: string; groupFilter: string; attrMap: Record<string, string> }> = {
    active_directory: {
        userFilter:
            '(&(objectClass=user)(!(objectClass=computer))(|(sAMAccountName={login})(userPrincipalName={login})(mail={login})))',
        groupFilter: '(objectClass=group)',
        attrMap: {
            username: 'sAMAccountName',
            email: 'mail',
            display_name: 'displayName',
            job_title: 'title',
            department: 'department',
            avatar: 'thumbnailPhoto',
            group_name: 'cn',
            group_member: 'member',
        },
    },
    open_ldap: {
        userFilter: DEFAULT_USER_FILTER,
        groupFilter: DEFAULT_GROUP_FILTER,
        attrMap: DEFAULT_ATTR_MAP,
    },
    free_ipa: {
        userFilter: '(&(objectClass=person)(|(uid={login})(mail={login})))',
        groupFilter: '(objectClass=ipausergroup)',
        attrMap: DEFAULT_ATTR_MAP,
    },
    generic: {
        userFilter: DEFAULT_USER_FILTER,
        groupFilter: DEFAULT_GROUP_FILTER,
        attrMap: DEFAULT_ATTR_MAP,
    },
};

function extractPrivateHostFromLdapUrl(rawUrl: string): string | null {
    const trimmed = rawUrl.trim();
    if (!trimmed) return null;
    try {
        const parsed = new URL(trimmed);
        const host = parsed.hostname.replace(/^\[|\]$/g, '').toLowerCase();
        if (!host) return null;
        if (host === 'localhost' || host === '::1' || host.endsWith('.local') || host.endsWith('.internal')) {
            return host;
        }
        const ipv4 = host.match(/^(\d{1,3})\.(\d{1,3})\.(\d{1,3})\.(\d{1,3})$/);
        if (ipv4) {
            const a = Number(ipv4[1]);
            const b = Number(ipv4[2]);
            if (a === 10 || a === 127 || (a === 172 && b >= 16 && b <= 31) || (a === 192 && b === 168)) {
                return host;
            }
        }
    } catch {
        return null;
    }
    return null;
}

function normalizeTlsMode(mode?: string | null): string {
    const raw = (mode || '').toLowerCase();
    if (raw === 'starttls' || raw === 'start_tls') return 'start_tls';
    if (raw === 'ldaps') return 'ldaps';
    if (raw === 'none') return 'none';
    return 'start_tls';
}

export function DirectoryTab({
    configs,
    ldapEnvDefaults,
}: {
    configs: DirectoryConfigDto[];
    ldapEnvDefaults: LdapEnvStatusDto | null;
}) {
    const { t } = useTranslation();

    const [formOpen, setFormOpen] = useState(false);
    const [editing, setEditing] = useState<DirectoryConfigDto | null>(null);
    const [saving, setSaving] = useState(false);
    const [formError, setFormError] = useState<string | null>(null);

    // Form fields
    const [name, setName] = useState('Corporate LDAP');
    const [flavor, setFlavor] = useState('generic');
    const [ldapUrl, setLdapUrl] = useState('');
    const [tlsMode, setTlsMode] = useState('start_tls');
    const [bindDn, setBindDn] = useState('');
    const [bindPassword, setBindPassword] = useState('');
    const [baseDn, setBaseDn] = useState('');
    const [userSearchBase, setUserSearchBase] = useState('');
    const [userFilter, setUserFilter] = useState(DEFAULT_USER_FILTER);
    const [groupSearchBase, setGroupSearchBase] = useState('');
    const [groupFilter, setGroupFilter] = useState(DEFAULT_GROUP_FILTER);
    const [pageSize, setPageSize] = useState('500');
    const [autoSyncEnabled, setAutoSyncEnabled] = useState(false);
    const [syncCron, setSyncCron] = useState('0 * * * *');
    const [ssrfAllowlistText, setSsrfAllowlistText] = useState('');
    const [customCaPem, setCustomCaPem] = useState('');
    const [allowInsecureTls, setAllowInsecureTls] = useState(false);
    const [autoProvision, setAutoProvision] = useState(true);
    const [autoSuspend, setAutoSuspend] = useState(false);
    const [isActive, setIsActive] = useState(true);
    const [groupMappingText, setGroupMappingText] = useState('{}');
    const [attrMapText, setAttrMapText] = useState(JSON.stringify(DEFAULT_ATTR_MAP, null, 2));
    const [useEnvDefaults, setUseEnvDefaults] = useState(false);
    const [showAdvanced, setShowAdvanced] = useState(false);

    // Operational states
    const [busyId, setBusyId] = useState<number | null>(null);
    const [connReports, setConnReports] = useState<Record<number, DirectoryConnectionReport>>({});
    const [syncPreviews, setSyncPreviews] = useState<Record<number, SyncSummary>>({});
    const [syncConfirmTarget, setSyncConfirmTarget] = useState<DirectoryConfigDto | null>(null);
    const [deleteTarget, setDeleteTarget] = useState<DirectoryConfigDto | null>(null);

    // Test User Auth modal
    const [authTarget, setAuthTarget] = useState<DirectoryConfigDto | null>(null);
    const [authUsername, setAuthUsername] = useState('');
    const [authPassword, setAuthPassword] = useState('');
    const [authTesting, setAuthTesting] = useState(false);
    const [authResult, setAuthResult] = useState<DirectoryTestAuthResponse | null>(null);

    const applyFlavorPreset = (nextFlavor: string, force = false) => {
        setFlavor(nextFlavor);
        if (!editing || force) {
            const preset = FLAVOR_PRESETS[nextFlavor] ?? FLAVOR_PRESETS.generic;
            setUserFilter(preset.userFilter);
            setGroupFilter(preset.groupFilter);
            setAttrMapText(JSON.stringify(preset.attrMap, null, 2));
        }
    };

    const handleLdapUrlChange = (value: string) => {
        setLdapUrl(value);
        const lower = value.trim().toLowerCase();
        if (lower.startsWith('ldaps://')) {
            setTlsMode('ldaps');
        } else if (lower.startsWith('ldap://') && tlsMode === 'ldaps') {
            setTlsMode('none');
        }
    };

    const openCreate = () => {
        const preset = FLAVOR_PRESETS.active_directory;
        setEditing(null);
        setName('Corporate LDAP');
        setFlavor('active_directory');
        setLdapUrl('');
        setTlsMode('none');
        setBindDn('');
        setBindPassword('');
        setBaseDn('');
        setUserSearchBase('');
        setUserFilter(preset.userFilter);
        setGroupSearchBase('');
        setGroupFilter(preset.groupFilter);
        setPageSize('500');
        setAutoSyncEnabled(false);
        setSyncCron('0 * * * *');
        setSsrfAllowlistText('');
        setCustomCaPem('');
        setAllowInsecureTls(false);
        setAutoProvision(true);
        setAutoSuspend(false);
        setIsActive(true);
        setGroupMappingText('{}');
        setAttrMapText(JSON.stringify(preset.attrMap, null, 2));
        setUseEnvDefaults(false);
        setShowAdvanced(false);
        setFormError(null);
        setFormOpen(true);
    };

    const openEdit = (cfg: DirectoryConfigDto) => {
        const hasCron = Boolean(cfg.sync_cron && cfg.sync_cron.trim() !== '');
        setEditing(cfg);
        setName(cfg.name);
        setFlavor(cfg.directory_flavor || 'generic');
        setLdapUrl(cfg.ldap_url);
        setTlsMode(normalizeTlsMode(cfg.tls_mode));
        setBindDn(cfg.bind_dn || '');
        setBindPassword('');
        setBaseDn(cfg.base_dn);
        setUserSearchBase(cfg.user_search_base ?? '');
        setUserFilter(cfg.user_filter || DEFAULT_USER_FILTER);
        setGroupSearchBase(cfg.group_search_base ?? '');
        setGroupFilter(cfg.group_filter || DEFAULT_GROUP_FILTER);
        setPageSize(String(cfg.page_size || 500));
        setAutoSyncEnabled(hasCron);
        setSyncCron(hasCron ? cfg.sync_cron : '0 * * * *');
        setSsrfAllowlistText((cfg.ssrf_allowlist ?? []).join('\n'));
        setCustomCaPem(cfg.custom_ca_pem ?? '');
        setAllowInsecureTls(Boolean(cfg.allow_insecure_tls));
        setAutoProvision(Boolean(cfg.auto_provision));
        setAutoSuspend(Boolean(cfg.auto_suspend));
        setIsActive(Boolean(cfg.is_active));
        setGroupMappingText(JSON.stringify(cfg.group_mapping ?? {}, null, 2));
        setAttrMapText(JSON.stringify(cfg.attribute_map ?? DEFAULT_ATTR_MAP, null, 2));
        setUseEnvDefaults(false);
        setShowAdvanced(false);
        setFormError(null);
        setFormOpen(true);
    };

    const loadEnvDefaults = () => {
        if (!ldapEnvDefaults || !ldapEnvDefaults.configured) {
            toast.info(t('integrations.directory.envNotConfigured'));
            return;
        }
        // Strictly pre-fill ONLY non-secret fields; never populate bindPassword.
        if (ldapEnvDefaults.ldap_url) setLdapUrl(ldapEnvDefaults.ldap_url);
        if (ldapEnvDefaults.base_dn) setBaseDn(ldapEnvDefaults.base_dn);
        if (ldapEnvDefaults.bind_dn) setBindDn(ldapEnvDefaults.bind_dn);
        if (ldapEnvDefaults.tls_mode) setTlsMode(normalizeTlsMode(ldapEnvDefaults.tls_mode));
        if (ldapEnvDefaults.user_search_base !== undefined) {
            setUserSearchBase(ldapEnvDefaults.user_search_base ?? '');
        }
        if (ldapEnvDefaults.user_filter) setUserFilter(ldapEnvDefaults.user_filter);
        if (ldapEnvDefaults.group_search_base !== undefined) {
            setGroupSearchBase(ldapEnvDefaults.group_search_base ?? '');
        }
        if (ldapEnvDefaults.group_filter) setGroupFilter(ldapEnvDefaults.group_filter);
        if (typeof ldapEnvDefaults.allow_insecure_tls === 'boolean') {
            setAllowInsecureTls(ldapEnvDefaults.allow_insecure_tls);
        }
        setUseEnvDefaults(true);
        toast.success(t('integrations.directory.envDefaultsLoaded'));
    };

    const submitForm = (e: React.FormEvent) => {
        e.preventDefault();
        setFormError(null);

        let parsedGroupMapping: Record<string, string> = {};
        let parsedAttrMap: Record<string, unknown> = DEFAULT_ATTR_MAP;
        try {
            const gm = JSON.parse(groupMappingText.trim() || '{}') as unknown;
            if (!gm || typeof gm !== 'object' || Array.isArray(gm)) {
                setFormError(t('integrations.directory.errGroupMappingNotObject'));
                return;
            }
            parsedGroupMapping = gm as Record<string, string>;
        } catch {
            setFormError(t('integrations.directory.errGroupMappingInvalidJson'));
            return;
        }
        try {
            const am = JSON.parse(attrMapText.trim() || '{}') as unknown;
            if (!am || typeof am !== 'object' || Array.isArray(am)) {
                setFormError(t('integrations.directory.errAttrMappingNotObject'));
                return;
            }
            parsedAttrMap = am as Record<string, unknown>;
        } catch {
            setFormError(t('integrations.directory.errAttrMappingInvalidJson'));
            return;
        }

        const ssrfAllowlist = ssrfAllowlistText
            .split(/\r?\n|,/)
            .map((s) => s.trim())
            .filter(Boolean);

        const payload: Record<string, unknown> = {
            name: name.trim(),
            provider_type: 'ldap',
            directory_flavor: flavor,
            ldap_url: ldapUrl.trim(),
            tls_mode: tlsMode,
            bind_dn: bindDn.trim(),
            base_dn: baseDn.trim(),
            user_search_base: userSearchBase.trim() || null,
            user_filter: userFilter.trim() || DEFAULT_USER_FILTER,
            group_search_base: groupSearchBase.trim() || null,
            group_filter: groupFilter.trim() || DEFAULT_GROUP_FILTER,
            page_size: Number(pageSize) || 500,
            sync_cron: autoSyncEnabled ? syncCron.trim() || '0 * * * *' : '',
            ssrf_allowlist: ssrfAllowlist,
            custom_ca_pem: customCaPem.trim() || null,
            allow_insecure_tls: allowInsecureTls,
            auto_provision: autoProvision,
            auto_suspend: autoSyncEnabled ? autoSuspend : false,
            is_active: isActive,
            group_mapping: parsedGroupMapping,
            attribute_map: parsedAttrMap,
            use_env_defaults: useEnvDefaults,
        };
        if (bindPassword !== '') {
            payload.bind_password = bindPassword;
        }

        const handleServerErrors = (errs: Record<string, string>) => {
            const first = Object.values(errs).find(Boolean);
            if (first) {
                setFormError(first);
            }
        };

        setSaving(true);
        if (editing) {
            router.patch(`/admin/directories/${editing.id}`, payload as never, {
                preserveScroll: true,
                onFinish: () => setSaving(false),
                onError: handleServerErrors,
                onSuccess: () => {
                    setBindPassword('');
                    setFormOpen(false);
                },
            });
        } else {
            router.post('/admin/directories', payload as never, {
                preserveScroll: true,
                onFinish: () => setSaving(false),
                onError: handleServerErrors,
                onSuccess: () => {
                    setBindPassword('');
                    setFormOpen(false);
                },
            });
        }
    };

    const testConnection = async (cfg: DirectoryConfigDto) => {
        setBusyId(cfg.id);
        try {
            const res = await fetch(`/admin/directories/${cfg.id}/test-connection`, {
                method: 'POST',
                headers: buildJsonHeaders(),
            });
            const data = (await res.json().catch(() => null)) as
                | DirectoryConnectionReport
                | { message?: string }
                | null;
            if (res.ok && data && 'reachable' in data) {
                setConnReports((prev) => ({ ...prev, [cfg.id]: data }));
                if (data.reachable && data.bind_ok) {
                    toast.success(`${cfg.name}: ${t('integrations.directory.connectionOk')}`);
                } else {
                    toast.error(`${cfg.name}: ${t('integrations.directory.connectionFailed')}`);
                }
            } else {
                const msg =
                    data && 'message' in data && data.message
                        ? data.message
                        : t('integrations.directory.connectionFailed');
                toast.error(msg);
            }
        } finally {
            setBusyId(null);
        }
    };

    const runDryRun = async (cfg: DirectoryConfigDto) => {
        setBusyId(cfg.id);
        try {
            const res = await fetch(`/admin/directories/${cfg.id}/dry-run`, {
                method: 'POST',
                headers: buildJsonHeaders(),
            });
            const data = (await res.json().catch(() => null)) as SyncSummary | { message?: string } | null;
            if (res.ok && data && 'users_scanned' in data) {
                setSyncPreviews((prev) => ({ ...prev, [cfg.id]: data }));
                toast.success(`${cfg.name}: ${t('integrations.directory.dryRunBadge')}`);
            } else {
                const msg = data && 'message' in data && data.message ? data.message : t('errors.serverErrorTitle');
                toast.error(msg);
            }
        } finally {
            setBusyId(null);
        }
    };

    const runLiveSync = async () => {
        if (!syncConfirmTarget) return;
        const cfg = syncConfirmTarget;
        setSyncConfirmTarget(null);
        setBusyId(cfg.id);
        try {
            const res = await fetch(`/admin/directories/${cfg.id}/sync`, {
                method: 'POST',
                headers: buildJsonHeaders(),
            });
            const data = (await res.json().catch(() => null)) as SyncSummary | { message?: string } | null;
            if (res.ok) {
                if (data && 'users_scanned' in data) {
                    setSyncPreviews((prev) => ({ ...prev, [cfg.id]: data }));
                }
                toast.success(`${cfg.name}: ${t('integrations.directory.liveSyncBadge')}`);
                router.reload({ only: ['directoryConfigs', 'syncLogs'] });
            } else {
                const msg = data && 'message' in data && data.message ? data.message : t('errors.serverErrorTitle');
                toast.error(msg);
            }
        } finally {
            setBusyId(null);
        }
    };

    const runTestAuth = async (e: React.FormEvent) => {
        e.preventDefault();
        if (!authTarget) return;
        setAuthTesting(true);
        setAuthResult(null);
        try {
            const res = await fetch(`/admin/directories/${authTarget.id}/test-auth`, {
                method: 'POST',
                headers: buildJsonHeaders(),
                body: JSON.stringify({
                    username: authUsername.trim(),
                    password: authPassword,
                }),
            });
            const data = (await res.json().catch(() => null)) as DirectoryTestAuthResponse | null;
            if (data) {
                setAuthResult(data);
            } else {
                setAuthResult({ authenticated: false, error: t('integrations.directory.authFailed') });
            }
        } finally {
            setAuthPassword('');
            setAuthTesting(false);
        }
    };

    const confirmDelete = () => {
        if (!deleteTarget) return;
        router.delete(`/admin/directories/${deleteTarget.id}`, {
            preserveScroll: true,
            onFinish: () => setDeleteTarget(null),
        });
    };

    return (
        <div className="space-y-4" data-testid="hub-directory-panel">
            <div className="flex flex-wrap items-center justify-between gap-3">
                <div>
                    <h2 className="text-base font-semibold text-[var(--text-primary)]">
                        {t('integrations.directory.title')}
                    </h2>
                    <p className="mt-0.5 text-xs text-[var(--text-muted)]">{t('integrations.directory.subtitle')}</p>
                </div>
                <Button type="button" onClick={openCreate} data-testid="add-directory-btn">
                    <Plus className="mr-1.5 h-4 w-4" />
                    {t('integrations.directory.addDirectory')}
                </Button>
            </div>

            {configs.length === 0 ? (
                <EmptyState
                    variant="generic"
                    title={t('integrations.directory.title')}
                    description={t('integrations.directory.empty')}
                    actionLabel={t('integrations.directory.addDirectory')}
                    onAction={openCreate}
                />
            ) : (
                <div className="space-y-4">
                    {configs.map((cfg) => {
                        const report = connReports[cfg.id];
                        const preview = syncPreviews[cfg.id];
                        const busy = busyId === cfg.id;

                        return (
                            <Card key={cfg.id} data-testid={`directory-card-${cfg.id}`}>
                                <CardHeader className="pb-2">
                                    <div className="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
                                        <div className="space-y-1">
                                            <CardTitle className="flex flex-wrap items-center gap-2 text-base">
                                                <Server className="h-4 w-4 text-[var(--accent-fg)]" />
                                                <span>{cfg.name}</span>
                                                <Badge variant="outline" className="text-[10px] uppercase">
                                                    {cfg.directory_flavor}
                                                </Badge>
                                                <Badge
                                                    variant={cfg.is_active ? 'success' : 'default'}
                                                    className="text-[10px]"
                                                >
                                                    {cfg.is_active ? t('common.enabled') : t('common.disabled')}
                                                </Badge>
                                            </CardTitle>
                                            <div className="flex flex-wrap items-center gap-x-3 gap-y-1 text-xs text-[var(--text-muted)] font-mono">
                                                <span>{cfg.ldap_url}</span>
                                                <span>·</span>
                                                <span>{cfg.base_dn}</span>
                                                <span>·</span>
                                                <span>TLS: {cfg.tls_mode}</span>
                                            </div>
                                            <p className="text-[11px] text-[var(--text-muted)]">
                                                {t('integrations.directory.lastSynced')}:{' '}
                                                {cfg.last_synced_at
                                                    ? new Date(cfg.last_synced_at).toLocaleString()
                                                    : t('integrations.directory.neverSynced')}
                                                {cfg.last_sync_status ? ` (${cfg.last_sync_status})` : ''}
                                            </p>
                                        </div>

                                        <div className="flex flex-wrap items-center gap-2">
                                            <Button
                                                type="button"
                                                size="sm"
                                                variant="outline"
                                                disabled={busy}
                                                onClick={() => void testConnection(cfg)}
                                                data-testid={`test-connection-btn-${cfg.id}`}
                                            >
                                                <Play className="mr-1 h-3.5 w-3.5" />
                                                {t('integrations.directory.testConnection')}
                                            </Button>
                                            <Button
                                                type="button"
                                                size="sm"
                                                variant="outline"
                                                disabled={busy}
                                                onClick={() => {
                                                    setAuthTarget(cfg);
                                                    setAuthUsername('');
                                                    setAuthPassword('');
                                                    setAuthResult(null);
                                                }}
                                                data-testid={`test-auth-btn-${cfg.id}`}
                                            >
                                                <KeyRound className="mr-1 h-3.5 w-3.5" />
                                                {t('integrations.directory.testAuth')}
                                            </Button>
                                            <Button
                                                type="button"
                                                size="sm"
                                                variant="outline"
                                                disabled={busy}
                                                onClick={() => void runDryRun(cfg)}
                                                data-testid={`dry-run-sync-btn-${cfg.id}`}
                                            >
                                                <Eye className="mr-1 h-3.5 w-3.5" />
                                                {t('integrations.directory.dryRunPreview')}
                                            </Button>
                                            <Button
                                                type="button"
                                                size="sm"
                                                disabled={busy}
                                                onClick={() => setSyncConfirmTarget(cfg)}
                                                data-testid={`sync-now-btn-${cfg.id}`}
                                            >
                                                <RefreshCw className="mr-1 h-3.5 w-3.5" />
                                                {t('integrations.directory.syncNow')}
                                            </Button>
                                            <Button
                                                type="button"
                                                size="sm"
                                                variant="ghost"
                                                aria-label={t('common.edit')}
                                                onClick={() => openEdit(cfg)}
                                            >
                                                <Pencil className="h-3.5 w-3.5" />
                                            </Button>
                                            <Button
                                                type="button"
                                                size="sm"
                                                variant="ghost"
                                                className="text-[var(--danger-fg)]"
                                                aria-label={t('common.delete')}
                                                onClick={() => setDeleteTarget(cfg)}
                                            >
                                                <Trash2 className="h-3.5 w-3.5" />
                                            </Button>
                                        </div>
                                    </div>
                                </CardHeader>

                                {(report || preview) && (
                                    <CardContent className="space-y-3 border-t border-[var(--border-subtle)] pt-3">
                                        {report && (
                                            <div
                                                className="rounded-md border border-[var(--border-default)] bg-[var(--bg-subtle)] p-3 text-xs space-y-2"
                                                data-testid={`connection-report-${cfg.id}`}
                                            >
                                                <div className="flex flex-wrap items-center justify-between gap-2">
                                                    <span className="flex items-center gap-1.5 font-semibold text-[var(--text-primary)]">
                                                        {report.reachable && report.bind_ok ? (
                                                            <CheckCircle2 className="h-4 w-4 text-[var(--success-fg)]" />
                                                        ) : (
                                                            <XCircle className="h-4 w-4 text-[var(--danger-fg)]" />
                                                        )}
                                                        <span>
                                                            {report.reachable && report.bind_ok
                                                                ? t('integrations.directory.connectionOk')
                                                                : t('integrations.directory.connectionFailed')}
                                                        </span>
                                                    </span>
                                                    <span className="font-mono text-[var(--text-muted)]">
                                                        {t('integrations.directory.latencyMs')}: {report.latency_ms}ms
                                                    </span>
                                                </div>
                                                <div className="flex flex-wrap gap-2">
                                                    <Badge variant={report.reachable ? 'success' : 'danger'}>
                                                        {t('integrations.directory.reachable')}:{' '}
                                                        {report.reachable ? 'OK' : 'FAIL'}
                                                    </Badge>
                                                    <Badge variant={report.bind_ok ? 'success' : 'danger'}>
                                                        {t('integrations.directory.bindOk')}:{' '}
                                                        {report.bind_ok ? 'OK' : 'FAIL'}
                                                    </Badge>
                                                    <Badge variant={report.tls_active ? 'success' : 'warning'}>
                                                        {t('integrations.directory.tlsActive')}:{' '}
                                                        {report.tls_active
                                                            ? 'TLS'
                                                            : t('integrations.directory.tlsPlain')}
                                                    </Badge>
                                                    <Badge variant="outline">
                                                        {t('integrations.directory.sampleUsers')}:{' '}
                                                        {report.sample_user_count}
                                                    </Badge>
                                                    <Badge variant="outline">
                                                        {t('integrations.directory.sampleGroups')}:{' '}
                                                        {report.sample_group_count}
                                                    </Badge>
                                                </div>
                                                {report.diagnostics.length > 0 && (
                                                    <ul className="list-disc pl-4 text-[11px] text-[var(--text-muted)] space-y-0.5">
                                                        {report.diagnostics.map((d, i) => (
                                                            <li key={i}>{d}</li>
                                                        ))}
                                                    </ul>
                                                )}
                                            </div>
                                        )}

                                        {preview && (
                                            <div
                                                className="rounded-md border border-[var(--border-default)] bg-[var(--bg-subtle)] p-3 text-xs space-y-2.5"
                                                data-testid={`sync-preview-${cfg.id}`}
                                            >
                                                <div className="flex flex-wrap items-center justify-between gap-2">
                                                    <span className="font-semibold text-[var(--text-primary)]">
                                                        {t('integrations.directory.previewTitle')}
                                                    </span>
                                                    <Badge variant={preview.dry_run ? 'warning' : 'success'}>
                                                        {preview.dry_run
                                                            ? t('integrations.directory.dryRunBadge')
                                                            : t('integrations.directory.liveSyncBadge')}
                                                    </Badge>
                                                </div>

                                                <div className="grid grid-cols-2 gap-2 sm:grid-cols-4 md:grid-cols-7">
                                                    <div className="rounded bg-[var(--bg-elevated)] p-2">
                                                        <div className="text-[10px] text-[var(--text-muted)]">
                                                            {t('integrations.directory.scanned')}
                                                        </div>
                                                        <div className="font-semibold text-[var(--text-primary)]">
                                                            {preview.users_scanned}
                                                        </div>
                                                    </div>
                                                    <div className="rounded bg-[var(--bg-elevated)] p-2">
                                                        <div className="text-[10px] text-[var(--text-muted)]">
                                                            {t('integrations.directory.created')}
                                                        </div>
                                                        <div className="font-semibold text-[var(--success-fg)]">
                                                            {preview.users_created}
                                                        </div>
                                                    </div>
                                                    <div className="rounded bg-[var(--bg-elevated)] p-2">
                                                        <div className="text-[10px] text-[var(--text-muted)]">
                                                            {t('integrations.directory.updated')}
                                                        </div>
                                                        <div className="font-semibold text-[var(--accent-fg)]">
                                                            {preview.users_updated}
                                                        </div>
                                                    </div>
                                                    <div className="rounded bg-[var(--bg-elevated)] p-2">
                                                        <div className="text-[10px] text-[var(--text-muted)]">
                                                            {t('integrations.directory.suspended')}
                                                        </div>
                                                        <div className="font-semibold text-[var(--danger-fg)]">
                                                            {preview.users_suspended}
                                                        </div>
                                                    </div>
                                                    <div className="rounded bg-[var(--bg-elevated)] p-2">
                                                        <div className="text-[10px] text-[var(--text-muted)]">
                                                            {t('integrations.directory.reactivated')}
                                                        </div>
                                                        <div className="font-semibold text-[var(--text-primary)]">
                                                            {preview.users_reactivated}
                                                        </div>
                                                    </div>
                                                    <div className="rounded bg-[var(--bg-elevated)] p-2">
                                                        <div className="text-[10px] text-[var(--text-muted)]">
                                                            {t('integrations.directory.groupsSynced')}
                                                        </div>
                                                        <div className="font-semibold text-[var(--text-primary)]">
                                                            {preview.groups_synced}
                                                        </div>
                                                    </div>
                                                    <div className="rounded bg-[var(--bg-elevated)] p-2">
                                                        <div className="text-[10px] text-[var(--text-muted)]">
                                                            {t('integrations.directory.membershipsAdded')} /{' '}
                                                            {t('integrations.directory.membershipsRemoved')}
                                                        </div>
                                                        <div className="font-semibold text-[var(--text-primary)]">
                                                            +{preview.memberships_added} / -
                                                            {preview.memberships_removed}
                                                        </div>
                                                    </div>
                                                </div>

                                                {preview.warnings.length > 0 && (
                                                    <div className="rounded border border-[var(--warning-fg)]/30 bg-[var(--warning-bg)] p-2 text-[var(--warning-fg)] space-y-1">
                                                        <div className="flex items-center gap-1 font-semibold">
                                                            <AlertTriangle className="h-3.5 w-3.5" />
                                                            <span>
                                                                {t('integrations.directory.warnings')} (
                                                                {preview.warnings.length})
                                                            </span>
                                                        </div>
                                                        <ul className="list-disc pl-4 text-[11px] space-y-0.5">
                                                            {preview.warnings.map((w, i) => (
                                                                <li key={i}>{w}</li>
                                                            ))}
                                                        </ul>
                                                    </div>
                                                )}

                                                {preview.diff_preview.length === 0 ? (
                                                    <p className="text-[11px] text-[var(--text-muted)]">
                                                        {t('integrations.directory.diffEmpty')}
                                                    </p>
                                                ) : (
                                                    <div className="max-h-56 overflow-auto rounded border border-[var(--border-default)] bg-[var(--bg-elevated)]">
                                                        <table className="w-full text-left text-xs">
                                                            <thead className="border-b border-[var(--border-default)] bg-[var(--bg-subtle)] text-[10px] uppercase text-[var(--text-muted)]">
                                                                <tr>
                                                                    <th className="px-2.5 py-1.5">
                                                                        {t('integrations.directory.colKind')}
                                                                    </th>
                                                                    <th className="px-2.5 py-1.5">
                                                                        {t('integrations.directory.colSubject')}
                                                                    </th>
                                                                    <th className="px-2.5 py-1.5">
                                                                        {t('integrations.directory.colDetail')}
                                                                    </th>
                                                                </tr>
                                                            </thead>
                                                            <tbody className="divide-y divide-[var(--border-subtle)]">
                                                                {preview.diff_preview.map((item, idx) => (
                                                                    <tr key={idx}>
                                                                        <td className="px-2.5 py-1.5 font-mono text-[11px]">
                                                                            <Badge
                                                                                variant="outline"
                                                                                className="text-[10px]"
                                                                            >
                                                                                {item.kind}
                                                                            </Badge>
                                                                        </td>
                                                                        <td className="px-2.5 py-1.5 font-medium text-[var(--text-primary)]">
                                                                            {item.subject}
                                                                        </td>
                                                                        <td className="px-2.5 py-1.5 text-[var(--text-muted)]">
                                                                            {item.detail}
                                                                        </td>
                                                                    </tr>
                                                                ))}
                                                            </tbody>
                                                        </table>
                                                    </div>
                                                )}
                                            </div>
                                        )}
                                    </CardContent>
                                )}
                            </Card>
                        );
                    })}
                </div>
            )}

            {/* Add / Edit Directory Dialog */}
            <Dialog open={formOpen} onOpenChange={setFormOpen}>
                <DialogContent
                    className="max-w-2xl"
                    header={
                        <DialogHeader>
                            <DialogTitle>
                                {editing
                                    ? t('integrations.directory.editDirectory')
                                    : t('integrations.directory.addDirectory')}
                            </DialogTitle>
                        </DialogHeader>
                    }
                >
                    <form onSubmit={submitForm} className="space-y-4">
                        {Boolean(
                            ldapEnvDefaults?.configured && ldapEnvDefaults.ldap_url && ldapEnvDefaults.base_dn,
                        ) && (
                            <div className="flex justify-end">
                                <Button
                                    type="button"
                                    size="sm"
                                    variant="outline"
                                    onClick={loadEnvDefaults}
                                    data-testid="load-ldap-env-defaults-btn"
                                >
                                    <Download className="mr-1.5 h-3.5 w-3.5" />
                                    {t('integrations.directory.loadEnvDefaults')}
                                </Button>
                            </div>
                        )}

                        {/* Basic connection settings */}
                        <div className="grid gap-3 sm:grid-cols-2">
                            <div className="space-y-1">
                                <Label className="text-xs">
                                    {t('integrations.directory.name')}{' '}
                                    <span className="text-[var(--danger-fg)]">*</span>
                                </Label>
                                <Input
                                    value={name}
                                    onChange={(e) => setName(e.target.value)}
                                    placeholder="Corporate Active Directory"
                                    required
                                />
                            </div>
                            <div className="space-y-1">
                                <Label className="text-xs">
                                    {t('integrations.directory.flavor')}{' '}
                                    <span className="text-[var(--danger-fg)]">*</span>
                                </Label>
                                <Select value={flavor} onValueChange={(v) => applyFlavorPreset(v)}>
                                    <SelectTrigger>
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        <SelectItem value="active_directory">
                                            {t('integrations.directory.flavors.active_directory')}
                                        </SelectItem>
                                        <SelectItem value="open_ldap">
                                            {t('integrations.directory.flavors.open_ldap')}
                                        </SelectItem>
                                        <SelectItem value="free_ipa">
                                            {t('integrations.directory.flavors.free_ipa')}
                                        </SelectItem>
                                        <SelectItem value="generic">
                                            {t('integrations.directory.flavors.generic')}
                                        </SelectItem>
                                    </SelectContent>
                                </Select>
                            </div>
                            <div className="space-y-1 sm:col-span-2">
                                <Label className="text-xs">
                                    {t('integrations.directory.ldapUrl')}{' '}
                                    <span className="text-[var(--danger-fg)]">*</span>
                                </Label>
                                <Input
                                    value={ldapUrl}
                                    onChange={(e) => handleLdapUrlChange(e.target.value)}
                                    placeholder="ldap://192.168.1.10:389"
                                    required
                                />
                                {(() => {
                                    const privateHost = extractPrivateHostFromLdapUrl(ldapUrl);
                                    const allowlistEntries = ssrfAllowlistText
                                        .split(/\r?\n|,/)
                                        .map((s) => s.trim().toLowerCase())
                                        .filter(Boolean);
                                    if (!privateHost || allowlistEntries.includes(privateHost)) {
                                        return null;
                                    }
                                    return (
                                        <div className="flex flex-wrap items-center justify-between gap-2 rounded-md border border-[var(--warning-fg)]/30 bg-[var(--warning-bg)] px-2.5 py-1.5 text-[11px] text-[var(--warning-fg)]">
                                            <span className="flex items-center gap-1.5">
                                                <ShieldAlert className="h-3.5 w-3.5 shrink-0" />
                                                <span>
                                                    {t('integrations.directory.privateHostNotice', {
                                                        host: privateHost,
                                                    })}
                                                </span>
                                            </span>
                                            <Button
                                                type="button"
                                                size="sm"
                                                variant="outline"
                                                className="h-6 px-2 text-[11px]"
                                                onClick={() => {
                                                    const existing = ssrfAllowlistText.trim();
                                                    setSsrfAllowlistText(
                                                        existing ? `${existing}\n${privateHost}` : privateHost,
                                                    );
                                                }}
                                            >
                                                {t('integrations.directory.allowPrivateHost', { host: privateHost })}
                                            </Button>
                                        </div>
                                    );
                                })()}
                            </div>
                            <div className="space-y-1">
                                <Label className="text-xs">
                                    {t('integrations.directory.baseDn')}{' '}
                                    <span className="text-[var(--danger-fg)]">*</span>
                                </Label>
                                <Input
                                    value={baseDn}
                                    onChange={(e) => setBaseDn(e.target.value)}
                                    placeholder="DC=CORP,DC=LOCAL"
                                    required
                                />
                            </div>
                            <div className="space-y-1">
                                <Label className="text-xs">{t('integrations.directory.tlsMode')}</Label>
                                <Select value={tlsMode} onValueChange={setTlsMode}>
                                    <SelectTrigger>
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        <SelectItem value="none">
                                            {t('integrations.directory.tlsModes.none')}
                                        </SelectItem>
                                        <SelectItem value="start_tls">
                                            {t('integrations.directory.tlsModes.start_tls')}
                                        </SelectItem>
                                        <SelectItem value="ldaps">
                                            {t('integrations.directory.tlsModes.ldaps')}
                                        </SelectItem>
                                    </SelectContent>
                                </Select>
                            </div>
                            <div className="space-y-1">
                                <Label className="text-xs">
                                    {t('integrations.directory.bindDn')}{' '}
                                    <span className="font-normal text-[var(--text-muted)]">
                                        ({t('integrations.directory.optionalTag')})
                                    </span>
                                </Label>
                                <Input
                                    value={bindDn}
                                    onChange={(e) => setBindDn(e.target.value)}
                                    placeholder="DOMAIN\username or cn=admin,dc=corp,dc=local"
                                />
                            </div>
                            <div className="space-y-1">
                                <Label className="text-xs">
                                    {t('integrations.directory.bindPassword')}{' '}
                                    <span className="font-normal text-[var(--text-muted)]">
                                        ({t('integrations.directory.optionalTag')})
                                    </span>
                                </Label>
                                <Input
                                    type="password"
                                    autoComplete="new-password"
                                    value={bindPassword}
                                    onChange={(e) => {
                                        setBindPassword(e.target.value);
                                        setUseEnvDefaults(false);
                                    }}
                                    placeholder={
                                        editing
                                            ? t('integrations.directory.bindPasswordSavedHint')
                                            : t('integrations.directory.bindPasswordPlaceholder')
                                    }
                                />
                            </div>
                        </div>

                        <div className="flex items-center justify-between gap-2 rounded-md border border-[var(--border-subtle)] px-3 py-2.5">
                            <div>
                                <div className="text-xs font-medium text-[var(--text-primary)]">
                                    {t('common.enabled')}
                                </div>
                                <div className="text-[11px] text-[var(--text-muted)]">
                                    {t('integrations.directory.enabledHint')}
                                </div>
                            </div>
                            <Switch checked={isActive} onCheckedChange={setIsActive} />
                        </div>

                        {/* Collapsible Advanced Settings */}
                        <div className="rounded-md border border-[var(--border-default)]">
                            <button
                                type="button"
                                onClick={() => setShowAdvanced((v) => !v)}
                                className="flex w-full items-center justify-between gap-2 px-3 py-2.5 text-left text-xs font-medium text-[var(--text-primary)] hover:bg-[var(--bg-subtle)] transition-colors"
                                data-testid="toggle-ldap-advanced-btn"
                            >
                                <span className="flex items-center gap-2">
                                    <SlidersHorizontal className="h-3.5 w-3.5 text-[var(--text-muted)]" />
                                    <span>{t('integrations.directory.advancedSettings')}</span>
                                    <span className="font-normal text-[var(--text-muted)]">
                                        ({t('integrations.directory.optionalTag')})
                                    </span>
                                </span>
                                {showAdvanced ? (
                                    <ChevronDown className="h-4 w-4 text-[var(--text-muted)]" />
                                ) : (
                                    <ChevronRight className="h-4 w-4 text-[var(--text-muted)]" />
                                )}
                            </button>

                            {showAdvanced && (
                                <div className="space-y-4 border-t border-[var(--border-default)] p-3">
                                    {/* Sync & Provisioning */}
                                    <div className="space-y-2.5">
                                        <div className="text-[11px] font-semibold uppercase tracking-wide text-[var(--text-muted)]">
                                            {t('integrations.directory.sectionSync')}
                                        </div>
                                        <div className="space-y-2 rounded-md border border-[var(--border-subtle)] p-2.5">
                                            <label className="flex items-center justify-between gap-2 text-xs">
                                                <span>{t('integrations.directory.enableAutoSync')}</span>
                                                <Switch
                                                    checked={autoSyncEnabled}
                                                    onCheckedChange={setAutoSyncEnabled}
                                                />
                                            </label>
                                            {autoSyncEnabled && (
                                                <div className="grid gap-3 pt-1 sm:grid-cols-2">
                                                    <div className="space-y-1">
                                                        <Label className="text-xs">
                                                            {t('integrations.directory.syncCron')}
                                                        </Label>
                                                        <Input
                                                            value={syncCron}
                                                            onChange={(e) => setSyncCron(e.target.value)}
                                                            placeholder="0 * * * *"
                                                            className="font-mono text-xs"
                                                        />
                                                    </div>
                                                    <label className="flex items-center justify-between gap-2 self-end rounded-md border border-[var(--border-subtle)] px-2.5 py-2 text-xs">
                                                        <span>{t('integrations.directory.autoSuspend')}</span>
                                                        <Switch
                                                            checked={autoSuspend}
                                                            onCheckedChange={setAutoSuspend}
                                                        />
                                                    </label>
                                                </div>
                                            )}
                                            <label className="flex items-center justify-between gap-2 pt-1 text-xs">
                                                <span>{t('integrations.directory.autoProvision')}</span>
                                                <Switch checked={autoProvision} onCheckedChange={setAutoProvision} />
                                            </label>
                                        </div>
                                    </div>

                                    {/* Search & Filters */}
                                    <div className="space-y-2.5">
                                        <div className="text-[11px] font-semibold uppercase tracking-wide text-[var(--text-muted)]">
                                            {t('integrations.directory.sectionSearch')}
                                        </div>
                                        <div className="grid gap-3 sm:grid-cols-2">
                                            <div className="space-y-1">
                                                <Label className="text-xs">
                                                    {t('integrations.directory.userSearchBase')}
                                                </Label>
                                                <Input
                                                    value={userSearchBase}
                                                    onChange={(e) => setUserSearchBase(e.target.value)}
                                                    placeholder="OU=Users,DC=CORP,DC=LOCAL"
                                                />
                                            </div>
                                            <div className="space-y-1">
                                                <Label className="text-xs">
                                                    {t('integrations.directory.groupSearchBase')}
                                                </Label>
                                                <Input
                                                    value={groupSearchBase}
                                                    onChange={(e) => setGroupSearchBase(e.target.value)}
                                                    placeholder="OU=Groups,DC=CORP,DC=LOCAL"
                                                />
                                            </div>
                                            <div className="space-y-1 sm:col-span-2">
                                                <Label className="text-xs">
                                                    {t('integrations.directory.userFilter')}{' '}
                                                    <span className="font-normal text-[var(--text-muted)]">
                                                        ({t('integrations.directory.optionalTag')})
                                                    </span>
                                                </Label>
                                                <Input
                                                    value={userFilter}
                                                    onChange={(e) => setUserFilter(e.target.value)}
                                                    className="font-mono text-xs"
                                                />
                                            </div>
                                            <div className="space-y-1">
                                                <Label className="text-xs">
                                                    {t('integrations.directory.groupFilter')}{' '}
                                                    <span className="font-normal text-[var(--text-muted)]">
                                                        ({t('integrations.directory.optionalTag')})
                                                    </span>
                                                </Label>
                                                <Input
                                                    value={groupFilter}
                                                    onChange={(e) => setGroupFilter(e.target.value)}
                                                    className="font-mono text-xs"
                                                />
                                            </div>
                                            <div className="space-y-1">
                                                <Label className="text-xs">
                                                    {t('integrations.directory.pageSize')}{' '}
                                                    <span className="font-normal text-[var(--text-muted)]">
                                                        ({t('integrations.directory.optionalTag')})
                                                    </span>
                                                </Label>
                                                <Input
                                                    type="number"
                                                    min="50"
                                                    max="5000"
                                                    value={pageSize}
                                                    onChange={(e) => setPageSize(e.target.value)}
                                                />
                                            </div>
                                        </div>
                                    </div>

                                    {/* Attribute & Group Mapping */}
                                    <div className="space-y-2.5">
                                        <div className="text-[11px] font-semibold uppercase tracking-wide text-[var(--text-muted)]">
                                            {t('integrations.directory.sectionMapping')}
                                        </div>
                                        <div className="space-y-2.5">
                                            <div className="space-y-1">
                                                <Label className="text-xs">
                                                    {t('integrations.directory.groupMapping')}{' '}
                                                    <span className="font-normal text-[var(--text-muted)]">
                                                        ({t('integrations.directory.optionalTag')})
                                                    </span>
                                                </Label>
                                                <Textarea
                                                    rows={3}
                                                    value={groupMappingText}
                                                    onChange={(e) => setGroupMappingText(e.target.value)}
                                                    placeholder={
                                                        '{\n  "CN=Developers,OU=Groups,DC=CORP,DC=LOCAL": "developers"\n}'
                                                    }
                                                    className="font-mono text-xs"
                                                />
                                                <p className="text-[11px] text-[var(--text-muted)]">
                                                    {t('integrations.directory.groupMappingHint')}
                                                </p>
                                            </div>
                                            <div className="space-y-1">
                                                <Label className="text-xs">
                                                    {t('integrations.directory.attributeMap')}{' '}
                                                    <span className="font-normal text-[var(--text-muted)]">
                                                        ({t('integrations.directory.optionalTag')})
                                                    </span>
                                                </Label>
                                                <Textarea
                                                    rows={3}
                                                    value={attrMapText}
                                                    onChange={(e) => setAttrMapText(e.target.value)}
                                                    className="font-mono text-xs"
                                                />
                                            </div>
                                        </div>
                                    </div>

                                    {/* Network & TLS */}
                                    <div className="space-y-2.5">
                                        <div className="text-[11px] font-semibold uppercase tracking-wide text-[var(--text-muted)]">
                                            {t('integrations.directory.sectionNetwork')}
                                        </div>
                                        <div className="grid gap-3 sm:grid-cols-2">
                                            <div className="space-y-1">
                                                <Label className="text-xs">
                                                    {t('integrations.marketplace.ssrfAllowlist')}{' '}
                                                    <span className="font-normal text-[var(--text-muted)]">
                                                        ({t('integrations.directory.optionalTag')})
                                                    </span>
                                                </Label>
                                                <Textarea
                                                    rows={2}
                                                    value={ssrfAllowlistText}
                                                    onChange={(e) => setSsrfAllowlistText(e.target.value)}
                                                    placeholder="192.168.1.20&#10;10.0.0.0/8"
                                                    className="font-mono text-xs"
                                                />
                                            </div>
                                            <div className="space-y-1">
                                                <Label className="text-xs">
                                                    {t('integrations.marketplace.customCaPem')}{' '}
                                                    <span className="font-normal text-[var(--text-muted)]">
                                                        ({t('integrations.directory.optionalTag')})
                                                    </span>
                                                </Label>
                                                <Textarea
                                                    rows={2}
                                                    value={customCaPem}
                                                    onChange={(e) => setCustomCaPem(e.target.value)}
                                                    placeholder="-----BEGIN CERTIFICATE-----"
                                                    className="font-mono text-xs"
                                                />
                                            </div>
                                        </div>
                                        <label className="flex items-center justify-between gap-2 rounded-md border border-[var(--border-subtle)] px-2.5 py-2 text-xs">
                                            <span>{t('integrations.marketplace.allowInsecureTls')}</span>
                                            <Switch checked={allowInsecureTls} onCheckedChange={setAllowInsecureTls} />
                                        </label>
                                    </div>
                                </div>
                            )}
                        </div>

                        {formError && <p className="text-xs text-[var(--danger-fg)]">{formError}</p>}

                        <div className="flex justify-end gap-2">
                            <Button type="button" variant="ghost" onClick={() => setFormOpen(false)}>
                                {t('common.cancel')}
                            </Button>
                            <Button type="submit" disabled={saving} data-testid="save-directory-btn">
                                {t('common.save')}
                            </Button>
                        </div>
                    </form>
                </DialogContent>
            </Dialog>

            {/* Test User Auth Modal */}
            <Dialog open={Boolean(authTarget)} onOpenChange={(open) => !open && setAuthTarget(null)}>
                <DialogContent className="max-w-md">
                    <DialogHeader>
                        <DialogTitle>{t('integrations.directory.testAuthTitle')}</DialogTitle>
                    </DialogHeader>
                    <form onSubmit={runTestAuth} className="space-y-3">
                        <div className="space-y-1">
                            <Label className="text-xs">{t('integrations.directory.testAuthUsername')}</Label>
                            <Input
                                value={authUsername}
                                onChange={(e) => setAuthUsername(e.target.value)}
                                placeholder="jdoe or jdoe@company.com"
                                required
                            />
                        </div>
                        <div className="space-y-1">
                            <Label className="text-xs">{t('integrations.directory.testAuthPassword')}</Label>
                            <Input
                                type="password"
                                value={authPassword}
                                onChange={(e) => setAuthPassword(e.target.value)}
                                required
                            />
                        </div>

                        {authResult && (
                            <div
                                className={`rounded-md border p-3 text-xs space-y-1.5 ${
                                    authResult.authenticated
                                        ? 'border-[var(--success-fg)]/30 bg-[var(--status-done-bg)] text-[var(--status-done-fg)]'
                                        : 'border-[var(--danger-fg)]/30 bg-[var(--danger-bg)] text-[var(--danger-fg)]'
                                }`}
                            >
                                <p className="font-semibold">
                                    {authResult.authenticated
                                        ? t('integrations.directory.authSuccess')
                                        : authResult.error ||
                                          authResult.message ||
                                          t('integrations.directory.authFailed')}
                                </p>
                                {authResult.user && (
                                    <div className="space-y-0.5 text-[11px] font-mono">
                                        <p>DN: {authResult.user.external_subject}</p>
                                        <p>
                                            {authResult.user.display_name} ({authResult.user.email})
                                        </p>
                                        {authResult.user.groups.length > 0 && (
                                            <p>
                                                {t('integrations.directory.groupsLabel')}:{' '}
                                                {authResult.user.groups.join(', ')}
                                            </p>
                                        )}
                                    </div>
                                )}
                            </div>
                        )}

                        <div className="flex justify-end gap-2">
                            <Button type="button" variant="ghost" onClick={() => setAuthTarget(null)}>
                                {t('common.close')}
                            </Button>
                            <Button type="submit" disabled={authTesting}>
                                {t('integrations.directory.testAuthRun')}
                            </Button>
                        </div>
                    </form>
                </DialogContent>
            </Dialog>

            {/* Sync Now Confirm */}
            <AlertDialog open={Boolean(syncConfirmTarget)} onOpenChange={(open) => !open && setSyncConfirmTarget(null)}>
                <AlertDialogContent>
                    <AlertDialogHeader>
                        <AlertDialogTitle>{t('integrations.directory.syncConfirmTitle')}</AlertDialogTitle>
                        <AlertDialogDescription>{t('integrations.directory.syncConfirmDesc')}</AlertDialogDescription>
                    </AlertDialogHeader>
                    <AlertDialogFooter>
                        <AlertDialogCancel>{t('common.cancel')}</AlertDialogCancel>
                        <AlertDialogAction onClick={() => void runLiveSync()}>
                            {t('integrations.directory.syncNow')}
                        </AlertDialogAction>
                    </AlertDialogFooter>
                </AlertDialogContent>
            </AlertDialog>

            {/* Delete Confirm */}
            <AlertDialog open={Boolean(deleteTarget)} onOpenChange={(open) => !open && setDeleteTarget(null)}>
                <AlertDialogContent>
                    <AlertDialogHeader>
                        <AlertDialogTitle>{t('integrations.directory.deleteTitle')}</AlertDialogTitle>
                        <AlertDialogDescription>
                            {t('integrations.directory.deleteDesc', { name: deleteTarget?.name ?? '' })}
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
