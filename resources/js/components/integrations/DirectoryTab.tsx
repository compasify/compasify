import { router } from '@inertiajs/react';
import { useId, useState } from 'react';
import type { ReactNode } from 'react';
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
    DirectoryConfigDto,
    DirectoryConnectionReport,
    DirectoryTestAuthResponse,
    LdapEnvStatusDto,
    SyncSummary,
} from '@/types/integrations';
import {
    AlertTriangle,
    ChevronDown,
    ChevronRight,
    Download,
    Eye,
    KeyRound,
    Play,
    Plus,
    RefreshCw,
    Server,
    ShieldAlert,
} from 'lucide-react';
import {
    SettingsCard,
    SettingsField,
    SettingsNote,
    SettingsRow,
    SettingsRows,
    SettingsTable,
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
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Textarea } from '@/components/ui/textarea';
import { Input } from '@/components/ui/input';
import { EmptyState } from '@/components/empty/EmptyState';
import { cn } from '@/lib/utils';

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
    const id = useId();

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
    const [removeMissing, setRemoveMissing] = useState(false);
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
        setRemoveMissing(false);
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
        setRemoveMissing(Boolean(cfg.remove_missing));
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
            remove_missing: removeMissing,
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

    const flavorLabel = (raw: string) => {
        const known = (['generic', 'active_directory', 'open_ldap', 'free_ipa'] as const).find(
            (option) => option === raw,
        );
        return known ? t(`integrations.directory.flavors.${known}`) : raw;
    };

    const tlsLabel = (raw: string) => {
        const known = (['start_tls', 'ldaps', 'none'] as const).find((option) => option === raw);
        return known ? t(`integrations.directory.tlsModes.${known}`) : raw;
    };

    return (
        <div className="space-y-6" data-testid="hub-directory-panel">
            {configs.length === 0 ? (
                <EmptyState
                    variant="generic"
                    title={t('integrations.directory.empty')}
                    description={t('integrations.connections.directoryHint')}
                    actionLabel={t('integrations.directory.addDirectory')}
                    onAction={openCreate}
                />
            ) : (
                <SettingsCard
                    title={t('integrations.connections.directories')}
                    count={configs.length}
                    action={
                        <Button
                            type="button"
                            size="sm"
                            className="max-sm:h-11"
                            onClick={openCreate}
                            data-testid="add-directory-btn"
                        >
                            <Plus className="mr-1.5 h-4 w-4" />
                            {t('integrations.directory.addDirectory')}
                        </Button>
                    }
                >
                    <SettingsRows>
                        {configs.map((cfg) => {
                            const report = connReports[cfg.id];
                            const preview = syncPreviews[cfg.id];
                            const busy = busyId === cfg.id;

                            return (
                                <SettingsRow
                                    key={cfg.id}
                                    data-testid={`directory-card-${cfg.id}`}
                                    icon={Server}
                                    title={cfg.name}
                                    meta={
                                        <span className="text-xs font-normal text-[var(--text-muted)]">
                                            {flavorLabel(cfg.directory_flavor)}
                                        </span>
                                    }
                                    description={
                                        <span className="font-mono">
                                            {cfg.ldap_url} · {cfg.base_dn}
                                        </span>
                                    }
                                    inactive={!cfg.is_active}
                                    actions={
                                        <ConnectionControls
                                            name={cfg.name}
                                            active={Boolean(cfg.is_active)}
                                            busy={busy}
                                            menu={[
                                                {
                                                    key: 'connection',
                                                    label: t('integrations.directory.testConnection'),
                                                    icon: Play,
                                                    testId: `test-connection-btn-${cfg.id}`,
                                                    onSelect: () => void testConnection(cfg),
                                                },
                                                {
                                                    key: 'auth',
                                                    label: t('integrations.directory.testAuth'),
                                                    icon: KeyRound,
                                                    testId: `test-auth-btn-${cfg.id}`,
                                                    onSelect: () => {
                                                        setAuthTarget(cfg);
                                                        setAuthUsername('');
                                                        setAuthPassword('');
                                                        setAuthResult(null);
                                                    },
                                                },
                                                {
                                                    key: 'preview',
                                                    label: t('integrations.directory.dryRunPreview'),
                                                    icon: Eye,
                                                    testId: `dry-run-sync-btn-${cfg.id}`,
                                                    onSelect: () => void runDryRun(cfg),
                                                },
                                            ]}
                                            onEdit={() => openEdit(cfg)}
                                            onDelete={() => setDeleteTarget(cfg)}
                                        >
                                            <Button
                                                type="button"
                                                size="sm"
                                                variant="outline"
                                                className="max-sm:h-11"
                                                disabled={busy}
                                                onClick={() => setSyncConfirmTarget(cfg)}
                                                data-testid={`sync-now-btn-${cfg.id}`}
                                            >
                                                <RefreshCw className="mr-1.5 h-3.5 w-3.5" />
                                                {t('integrations.directory.syncNow')}
                                            </Button>
                                        </ConnectionControls>
                                    }
                                >
                                    <ConnectionDetails>
                                        <p>
                                            {t('integrations.directory.lastSynced')}:{' '}
                                            {cfg.last_synced_at
                                                ? new Date(cfg.last_synced_at).toLocaleString()
                                                : t('integrations.directory.neverSynced')}
                                            {cfg.last_sync_status && ` · ${stateLabel(t, cfg.last_sync_status)}`}
                                            {` · ${tlsLabel(cfg.tls_mode)}`}
                                        </p>
                                        {report && (
                                            <ConnectionReport
                                                data-testid={`connection-report-${cfg.id}`}
                                                ok={report.reachable && report.bind_ok}
                                                message={
                                                    report.reachable && report.bind_ok
                                                        ? t('integrations.directory.connectionOk')
                                                        : t('integrations.directory.connectionFailed')
                                                }
                                                facts={`${t('integrations.directory.latencyMs')}: ${report.latency_ms} ms`}
                                            >
                                                <dl className="flex flex-wrap gap-x-5 gap-y-1">
                                                    <Fact
                                                        label={t('integrations.directory.reachable')}
                                                        tone={report.reachable ? 'success' : 'danger'}
                                                    >
                                                        {stateLabel(t, report.reachable ? 'ok' : 'failed')}
                                                    </Fact>
                                                    <Fact
                                                        label={t('integrations.directory.bindOk')}
                                                        tone={report.bind_ok ? 'success' : 'danger'}
                                                    >
                                                        {stateLabel(t, report.bind_ok ? 'ok' : 'failed')}
                                                    </Fact>
                                                    <Fact
                                                        label={t('integrations.directory.tlsActive')}
                                                        tone={report.tls_active ? 'success' : 'warning'}
                                                    >
                                                        {report.tls_active
                                                            ? 'TLS'
                                                            : t('integrations.directory.tlsPlain')}
                                                    </Fact>
                                                    <Fact label={t('integrations.directory.sampleUsers')}>
                                                        {report.sample_user_count}
                                                    </Fact>
                                                    <Fact label={t('integrations.directory.sampleGroups')}>
                                                        {report.sample_group_count}
                                                    </Fact>
                                                </dl>
                                                {report.diagnostics.length > 0 && (
                                                    <ul className="list-disc space-y-0.5 pl-4 wrap-anywhere">
                                                        {report.diagnostics.map((d, i) => (
                                                            <li key={i}>{d}</li>
                                                        ))}
                                                    </ul>
                                                )}
                                            </ConnectionReport>
                                        )}
                                        {preview && <SyncResult id={cfg.id} preview={preview} />}
                                    </ConnectionDetails>
                                </SettingsRow>
                            );
                        })}
                    </SettingsRows>
                </SettingsCard>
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
                                    className="max-sm:h-11"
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
                            <SettingsField
                                id={`${id}-name`}
                                label={
                                    <>
                                        {t('integrations.directory.name')}{' '}
                                        <span className="text-[var(--danger-fg)]">*</span>
                                    </>
                                }
                            >
                                <Input
                                    id={`${id}-name`}
                                    value={name}
                                    onChange={(e) => setName(e.target.value)}
                                    placeholder="Corporate Active Directory"
                                    required
                                />
                            </SettingsField>
                            <SettingsField
                                id={`${id}-flavor`}
                                label={
                                    <>
                                        {t('integrations.directory.flavor')}{' '}
                                        <span className="text-[var(--danger-fg)]">*</span>
                                    </>
                                }
                            >
                                <Select value={flavor} onValueChange={(v) => applyFlavorPreset(v)}>
                                    <SelectTrigger id={`${id}-flavor`}>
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
                            </SettingsField>
                            <SettingsField
                                id={`${id}-ldapUrl`}
                                label={
                                    <>
                                        {t('integrations.directory.ldapUrl')}{' '}
                                        <span className="text-[var(--danger-fg)]">*</span>
                                    </>
                                }
                                className="sm:col-span-2"
                            >
                                <Input
                                    id={`${id}-ldapUrl`}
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
                                        <SettingsNote icon={ShieldAlert} tone="warning">
                                            <div className="flex flex-wrap items-center justify-between gap-2">
                                                <span className="min-w-0 flex-1 basis-48">
                                                    {t('integrations.directory.privateHostNotice', {
                                                        host: privateHost,
                                                    })}
                                                </span>
                                                <Button
                                                    type="button"
                                                    size="sm"
                                                    variant="outline"
                                                    className="max-sm:h-11"
                                                    onClick={() => {
                                                        const existing = ssrfAllowlistText.trim();
                                                        setSsrfAllowlistText(
                                                            existing ? `${existing}\n${privateHost}` : privateHost,
                                                        );
                                                    }}
                                                >
                                                    {t('integrations.directory.allowPrivateHost', {
                                                        host: privateHost,
                                                    })}
                                                </Button>
                                            </div>
                                        </SettingsNote>
                                    );
                                })()}
                            </SettingsField>
                            <SettingsField
                                id={`${id}-baseDn`}
                                label={
                                    <>
                                        {t('integrations.directory.baseDn')}{' '}
                                        <span className="text-[var(--danger-fg)]">*</span>
                                    </>
                                }
                            >
                                <Input
                                    id={`${id}-baseDn`}
                                    value={baseDn}
                                    onChange={(e) => setBaseDn(e.target.value)}
                                    placeholder="DC=CORP,DC=LOCAL"
                                    required
                                />
                            </SettingsField>
                            <SettingsField id={`${id}-tlsMode`} label={t('integrations.directory.tlsMode')}>
                                <Select value={tlsMode} onValueChange={setTlsMode}>
                                    <SelectTrigger id={`${id}-tlsMode`}>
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
                            </SettingsField>
                            <SettingsField
                                id={`${id}-bindDn`}
                                label={
                                    <>
                                        {t('integrations.directory.bindDn')}{' '}
                                        <span className="font-normal text-[var(--text-muted)]">
                                            ({t('integrations.directory.optionalTag')})
                                        </span>
                                    </>
                                }
                            >
                                <Input
                                    id={`${id}-bindDn`}
                                    value={bindDn}
                                    onChange={(e) => setBindDn(e.target.value)}
                                    placeholder="DOMAIN\username or cn=admin,dc=corp,dc=local"
                                />
                            </SettingsField>
                            <SettingsField
                                id={`${id}-bindPassword`}
                                label={
                                    <>
                                        {t('integrations.directory.bindPassword')}{' '}
                                        <span className="font-normal text-[var(--text-muted)]">
                                            ({t('integrations.directory.optionalTag')})
                                        </span>
                                    </>
                                }
                            >
                                <Input
                                    id={`${id}-bindPassword`}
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
                            </SettingsField>
                        </div>

                        <FormSwitches className="border-b-0">
                            <FormSwitch
                                label={t('common.enabled')}
                                hint={t('integrations.directory.enabledHint')}
                                checked={isActive}
                                onCheckedChange={setIsActive}
                            />
                        </FormSwitches>

                        {/* Collapsible Advanced Settings */}
                        <div className="border-t border-[var(--border-subtle)]">
                            <button
                                type="button"
                                onClick={() => setShowAdvanced((v) => !v)}
                                aria-expanded={showAdvanced}
                                className="flex w-full items-center justify-between gap-2 py-3 text-left text-sm font-medium text-[var(--text-primary)] transition-colors hover:text-[var(--accent-fg)]"
                                data-testid="toggle-ldap-advanced-btn"
                            >
                                <span className="flex items-center gap-2">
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
                                <div className="space-y-6 pt-1 pb-2">
                                    {/* Sync & Provisioning */}
                                    <div className="space-y-2.5">
                                        <h3 className="text-xs font-semibold text-[var(--text-secondary)]">
                                            {t('integrations.directory.sectionSync')}
                                        </h3>
                                        <FormSwitches>
                                            <FormSwitch
                                                label={t('integrations.directory.enableAutoSync')}
                                                checked={autoSyncEnabled}
                                                onCheckedChange={setAutoSyncEnabled}
                                            />
                                            {autoSyncEnabled && (
                                                <>
                                                    <SettingsField
                                                        id={`${id}-syncCron`}
                                                        label={t('integrations.directory.syncCron')}
                                                        className="py-3"
                                                    >
                                                        <Input
                                                            id={`${id}-syncCron`}
                                                            value={syncCron}
                                                            onChange={(e) => setSyncCron(e.target.value)}
                                                            placeholder="0 * * * *"
                                                            className="font-mono text-xs"
                                                        />
                                                    </SettingsField>
                                                    <FormSwitch
                                                        label={t('integrations.directory.autoSuspend')}
                                                        checked={autoSuspend}
                                                        onCheckedChange={setAutoSuspend}
                                                    />
                                                </>
                                            )}
                                            <FormSwitch
                                                label={t('integrations.directory.autoProvision')}
                                                checked={autoProvision}
                                                onCheckedChange={setAutoProvision}
                                            />
                                            <FormSwitch
                                                label={t('integrations.directory.removeMissing')}
                                                hint={t('integrations.directory.removeMissingHint')}
                                                checked={removeMissing}
                                                onCheckedChange={setRemoveMissing}
                                            />
                                        </FormSwitches>
                                    </div>

                                    {/* Search & Filters */}
                                    <div className="space-y-2.5">
                                        <h3 className="text-xs font-semibold text-[var(--text-secondary)]">
                                            {t('integrations.directory.sectionSearch')}
                                        </h3>
                                        <div className="grid gap-3 sm:grid-cols-2">
                                            <SettingsField
                                                id={`${id}-userSearchBase`}
                                                label={t('integrations.directory.userSearchBase')}
                                            >
                                                <Input
                                                    id={`${id}-userSearchBase`}
                                                    value={userSearchBase}
                                                    onChange={(e) => setUserSearchBase(e.target.value)}
                                                    placeholder="OU=Users,DC=CORP,DC=LOCAL"
                                                />
                                            </SettingsField>
                                            <SettingsField
                                                id={`${id}-groupSearchBase`}
                                                label={t('integrations.directory.groupSearchBase')}
                                            >
                                                <Input
                                                    id={`${id}-groupSearchBase`}
                                                    value={groupSearchBase}
                                                    onChange={(e) => setGroupSearchBase(e.target.value)}
                                                    placeholder="OU=Groups,DC=CORP,DC=LOCAL"
                                                />
                                            </SettingsField>
                                            <SettingsField
                                                id={`${id}-userFilter`}
                                                label={
                                                    <>
                                                        {t('integrations.directory.userFilter')}{' '}
                                                        <span className="font-normal text-[var(--text-muted)]">
                                                            ({t('integrations.directory.optionalTag')})
                                                        </span>
                                                    </>
                                                }
                                                className="sm:col-span-2"
                                            >
                                                <Input
                                                    id={`${id}-userFilter`}
                                                    value={userFilter}
                                                    onChange={(e) => setUserFilter(e.target.value)}
                                                    className="font-mono text-xs"
                                                />
                                            </SettingsField>
                                            <SettingsField
                                                id={`${id}-groupFilter`}
                                                label={
                                                    <>
                                                        {t('integrations.directory.groupFilter')}{' '}
                                                        <span className="font-normal text-[var(--text-muted)]">
                                                            ({t('integrations.directory.optionalTag')})
                                                        </span>
                                                    </>
                                                }
                                            >
                                                <Input
                                                    id={`${id}-groupFilter`}
                                                    value={groupFilter}
                                                    onChange={(e) => setGroupFilter(e.target.value)}
                                                    className="font-mono text-xs"
                                                />
                                            </SettingsField>
                                            <SettingsField
                                                id={`${id}-pageSize`}
                                                label={
                                                    <>
                                                        {t('integrations.directory.pageSize')}{' '}
                                                        <span className="font-normal text-[var(--text-muted)]">
                                                            ({t('integrations.directory.optionalTag')})
                                                        </span>
                                                    </>
                                                }
                                            >
                                                <Input
                                                    id={`${id}-pageSize`}
                                                    type="number"
                                                    min="50"
                                                    max="5000"
                                                    value={pageSize}
                                                    onChange={(e) => setPageSize(e.target.value)}
                                                />
                                            </SettingsField>
                                        </div>
                                    </div>

                                    {/* Attribute & Group Mapping */}
                                    <div className="space-y-2.5">
                                        <h3 className="text-xs font-semibold text-[var(--text-secondary)]">
                                            {t('integrations.directory.sectionMapping')}
                                        </h3>
                                        <div className="space-y-2.5">
                                            <SettingsField
                                                id={`${id}-groupMapping`}
                                                label={
                                                    <>
                                                        {t('integrations.directory.groupMapping')}{' '}
                                                        <span className="font-normal text-[var(--text-muted)]">
                                                            ({t('integrations.directory.optionalTag')})
                                                        </span>
                                                    </>
                                                }
                                                hint={t('integrations.directory.groupMappingHint')}
                                            >
                                                <Textarea
                                                    id={`${id}-groupMapping`}
                                                    rows={3}
                                                    value={groupMappingText}
                                                    onChange={(e) => setGroupMappingText(e.target.value)}
                                                    placeholder={
                                                        '{\n  "CN=Developers,OU=Groups,DC=CORP,DC=LOCAL": "developers"\n}'
                                                    }
                                                    className="font-mono text-xs"
                                                />
                                            </SettingsField>
                                            <SettingsField
                                                id={`${id}-attributeMap`}
                                                label={
                                                    <>
                                                        {t('integrations.directory.attributeMap')}{' '}
                                                        <span className="font-normal text-[var(--text-muted)]">
                                                            ({t('integrations.directory.optionalTag')})
                                                        </span>
                                                    </>
                                                }
                                            >
                                                <Textarea
                                                    id={`${id}-attributeMap`}
                                                    rows={3}
                                                    value={attrMapText}
                                                    onChange={(e) => setAttrMapText(e.target.value)}
                                                    className="font-mono text-xs"
                                                />
                                            </SettingsField>
                                        </div>
                                    </div>

                                    {/* Network & TLS */}
                                    <div className="space-y-2.5">
                                        <h3 className="text-xs font-semibold text-[var(--text-secondary)]">
                                            {t('integrations.directory.sectionNetwork')}
                                        </h3>
                                        <div className="grid gap-3 sm:grid-cols-2">
                                            <SettingsField
                                                id={`${id}-ssrfAllowlist`}
                                                label={
                                                    <>
                                                        {t('integrations.marketplace.ssrfAllowlist')}{' '}
                                                        <span className="font-normal text-[var(--text-muted)]">
                                                            ({t('integrations.directory.optionalTag')})
                                                        </span>
                                                    </>
                                                }
                                            >
                                                <Textarea
                                                    id={`${id}-ssrfAllowlist`}
                                                    rows={2}
                                                    value={ssrfAllowlistText}
                                                    onChange={(e) => setSsrfAllowlistText(e.target.value)}
                                                    placeholder="192.168.1.20&#10;10.0.0.0/8"
                                                    className="font-mono text-xs"
                                                />
                                            </SettingsField>
                                            <SettingsField
                                                id={`${id}-customCaPem`}
                                                label={
                                                    <>
                                                        {t('integrations.marketplace.customCaPem')}{' '}
                                                        <span className="font-normal text-[var(--text-muted)]">
                                                            ({t('integrations.directory.optionalTag')})
                                                        </span>
                                                    </>
                                                }
                                            >
                                                <Textarea
                                                    id={`${id}-customCaPem`}
                                                    rows={2}
                                                    value={customCaPem}
                                                    onChange={(e) => setCustomCaPem(e.target.value)}
                                                    placeholder="-----BEGIN CERTIFICATE-----"
                                                    className="font-mono text-xs"
                                                />
                                            </SettingsField>
                                        </div>
                                        <FormSwitches>
                                            <FormSwitch
                                                label={t('integrations.marketplace.allowInsecureTls')}
                                                checked={allowInsecureTls}
                                                onCheckedChange={setAllowInsecureTls}
                                            />
                                        </FormSwitches>
                                    </div>
                                </div>
                            )}
                        </div>

                        {formError && (
                            <SettingsNote role="alert" tone="danger">
                                {formError}
                            </SettingsNote>
                        )}

                        <FormActions onCancel={() => setFormOpen(false)}>
                            <Button type="submit" disabled={saving} data-testid="save-directory-btn">
                                {t('common.save')}
                            </Button>
                        </FormActions>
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
                        <SettingsField
                            id={`${id}-testAuthUsername`}
                            label={t('integrations.directory.testAuthUsername')}
                        >
                            <Input
                                id={`${id}-testAuthUsername`}
                                value={authUsername}
                                onChange={(e) => setAuthUsername(e.target.value)}
                                placeholder="jdoe or jdoe@company.com"
                                required
                            />
                        </SettingsField>
                        <SettingsField
                            id={`${id}-testAuthPassword`}
                            label={t('integrations.directory.testAuthPassword')}
                        >
                            <Input
                                id={`${id}-testAuthPassword`}
                                type="password"
                                value={authPassword}
                                onChange={(e) => setAuthPassword(e.target.value)}
                                required
                            />
                        </SettingsField>

                        {authResult && (
                            <SettingsNote role="status" tone={authResult.authenticated ? 'success' : 'danger'}>
                                <p className="font-semibold">
                                    {authResult.authenticated
                                        ? t('integrations.directory.authSuccess')
                                        : authResult.error ||
                                          authResult.message ||
                                          t('integrations.directory.authFailed')}
                                </p>
                                {authResult.user && (
                                    <div className="mt-1 space-y-0.5 font-mono text-[11px] wrap-anywhere">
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
                            </SettingsNote>
                        )}

                        <FormActions onCancel={() => setAuthTarget(null)} cancelLabel={t('common.close')}>
                            <Button type="submit" disabled={authTesting}>
                                {t('integrations.directory.testAuthRun')}
                            </Button>
                        </FormActions>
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

const FACT_TONES = {
    default: 'text-[var(--text-primary)]',
    success: 'text-[var(--success-fg)]',
    warning: 'text-[var(--warning-fg)]',
    danger: 'text-[var(--danger-fg)]',
} as const;

function Fact({
    label,
    tone = 'default',
    children,
}: {
    label: string;
    tone?: keyof typeof FACT_TONES;
    children: ReactNode;
}) {
    return (
        <div className="flex items-baseline gap-1.5">
            <dt>{label}</dt>
            <dd className={cn('font-medium tabular-nums', FACT_TONES[tone])}>{children}</dd>
        </div>
    );
}

function SyncResult({ id, preview }: { id: number; preview: SyncSummary }) {
    const { t } = useTranslation();
    return (
        <div className="space-y-2.5 pt-2" data-testid={`sync-preview-${id}`}>
            <div className="flex flex-wrap items-center gap-2">
                <h3 className="font-semibold text-[var(--text-primary)]">{t('integrations.directory.previewTitle')}</h3>
                <Badge variant={preview.dry_run ? 'warning' : 'success'}>
                    {preview.dry_run
                        ? t('integrations.directory.dryRunBadge')
                        : t('integrations.directory.liveSyncBadge')}
                </Badge>
            </div>

            <dl className="flex flex-wrap gap-x-5 gap-y-1">
                <Fact label={t('integrations.directory.scanned')}>{preview.users_scanned}</Fact>
                <Fact label={t('integrations.directory.created')}>{preview.users_created}</Fact>
                <Fact label={t('integrations.directory.updated')}>{preview.users_updated}</Fact>
                <Fact
                    label={t('integrations.directory.suspended')}
                    tone={preview.users_suspended > 0 ? 'danger' : 'default'}
                >
                    {preview.users_suspended}
                </Fact>
                <Fact
                    label={t('integrations.directory.removed')}
                    tone={preview.users_removed > 0 ? 'danger' : 'default'}
                >
                    {preview.users_removed}
                </Fact>
                <Fact label={t('integrations.directory.reactivated')}>{preview.users_reactivated}</Fact>
                <Fact label={t('integrations.directory.groupsSynced')}>{preview.groups_synced}</Fact>
                <Fact label={t('integrations.directory.membershipsAdded')}>{preview.memberships_added}</Fact>
                <Fact label={t('integrations.directory.membershipsRemoved')}>{preview.memberships_removed}</Fact>
            </dl>

            {preview.warnings.length > 0 && (
                <SettingsNote icon={AlertTriangle} tone="warning">
                    <p className="font-semibold">
                        {t('integrations.directory.warnings')} ({preview.warnings.length})
                    </p>
                    <ul className="mt-1 list-disc space-y-0.5 pl-4 wrap-anywhere">
                        {preview.warnings.map((w, i) => (
                            <li key={i}>{w}</li>
                        ))}
                    </ul>
                </SettingsNote>
            )}

            {preview.diff_preview.length === 0 ? (
                <p>{t('integrations.directory.diffEmpty')}</p>
            ) : (
                <SettingsTable className="max-h-56 overflow-auto [&_table]:text-xs [&_td]:py-2">
                    <table>
                        <thead>
                            <tr>
                                <th>{t('integrations.directory.colKind')}</th>
                                <th>{t('integrations.directory.colSubject')}</th>
                                <th>{t('integrations.directory.colDetail')}</th>
                            </tr>
                        </thead>
                        <tbody>
                            {preview.diff_preview.map((item, idx) => (
                                <tr key={idx}>
                                    <td className="whitespace-nowrap">{changeLabel(t, item.kind)}</td>
                                    <td className="font-medium text-[var(--text-primary)]">{item.subject}</td>
                                    <td>{item.detail}</td>
                                </tr>
                            ))}
                        </tbody>
                    </table>
                </SettingsTable>
            )}
        </div>
    );
}

const CHANGES = [
    'create_user',
    'update_user',
    'suspend_user',
    'remove_member',
    'reactivate_user',
    'sync_group',
    'add_group_member',
    'remove_group_member',
] as const;

function changeLabel(t: ReturnType<typeof useTranslation>['t'], raw: string): string {
    const known = CHANGES.find((change) => change === raw);
    return known ? t(`integrations.connections.changes.${known}`) : raw;
}
