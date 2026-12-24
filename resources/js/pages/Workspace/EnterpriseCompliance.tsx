import { Head, router } from '@inertiajs/react';
import {
    Activity,
    Check,
    Copy,
    DatabaseBackup,
    ExternalLink,
    KeyRound,
    Lock,
    Pencil,
    Plus,
    ShieldCheck,
    ShieldPlus,
} from 'lucide-react';
import { useEffect, useId, useState } from 'react';
import { toast } from 'sonner';
import {
    SettingsBody,
    SettingsCard,
    SettingsEmpty,
    SettingsField,
    SettingsNote,
    SettingsPageHeader,
    SettingsRow,
    SettingsRows,
} from '@/components/settings/SettingsPrimitives';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Switch } from '@/components/ui/switch';
import { Textarea } from '@/components/ui/textarea';
import { type TranslationKey, useTranslation } from '@/i18n';
import { OrgAdminLayout } from '@/layouts/OrgAdminLayout';
import { apiRequest } from '@/lib/http';

interface SamlProviderDto {
    id: number;
    name: string;
    entity_id: string;
    sso_url?: string;
    is_active: boolean;
}

interface ScimTokenDto {
    id: number;
    name: string;
    is_active: boolean;
    last_used_at?: string | null;
}

interface SiemStreamDto {
    id: number;
    name: string;
    provider: string;
    endpoint_url: string;
    is_active?: boolean;
}

interface RetentionPolicyDto {
    id: number;
    entity_scope: string;
    retention_days: number | null;
    legal_hold_enabled: boolean;
    legal_hold_reason?: string | null;
}

interface BackupSnapshotDto {
    id: number;
    checksum_sha256: string;
    entity_counts: Record<string, number>;
    created_at: string;
}

interface CompliancePayload {
    saml_providers: SamlProviderDto[];
    scim_tokens: ScimTokenDto[];
    siem_streams: SiemStreamDto[];
    retention_policies: RetentionPolicyDto[];
    backups: BackupSnapshotDto[];
}

interface VerifyRestoreResponse {
    snapshot_id: number;
    checksum_verified: boolean;
    expected_checksum: string;
    actual_checksum: string;
}

const RETENTION_SCOPES = ['issues', 'attachments', 'comments', 'audit_logs'] as const;
const SIEM_PROVIDERS = [
    { value: 'webhook', label: 'Webhook' },
    { value: 'splunk', label: 'Splunk' },
    { value: 'datadog', label: 'Datadog' },
    { value: 'elastic', label: 'Elastic' },
] as const;

export default function EnterpriseCompliance({
    organization,
    compliance,
}: {
    organization?: { id: number; name: string };
    compliance: CompliancePayload;
}) {
    const { t, locale } = useTranslation();
    const id = useId();
    const [dialog, setDialog] = useState<'scim' | 'saml' | 'siem' | 'retention' | null>(null);

    // SCIM state
    const [tokenName, setTokenName] = useState('');
    const [latestToken, setLatestToken] = useState<string | null>(null);
    const [copiedToken, setCopiedToken] = useState(false);
    const [scimBusy, setScimBusy] = useState(false);

    // SAML state
    const [samlName, setSamlName] = useState('');
    const [samlEntityId, setSamlEntityId] = useState('');
    const [samlSsoUrl, setSamlSsoUrl] = useState('');
    const [samlCert, setSamlCert] = useState('');
    const [samlBusy, setSamlBusy] = useState(false);

    // SIEM state
    const [siemName, setSiemName] = useState('');
    const [siemProvider, setSiemProvider] = useState<string>('webhook');
    const [siemUrl, setSiemUrl] = useState('');
    const [siemError, setSiemError] = useState<string | null>(null);
    const [siemBusy, setSiemBusy] = useState(false);

    // Retention state
    const initialIssuesPolicy = compliance.retention_policies.find((p) => p.entity_scope === 'issues');
    const [retentionScope, setRetentionScope] = useState<string>('issues');
    const [retentionDays, setRetentionDays] = useState<string>(
        initialIssuesPolicy && initialIssuesPolicy.retention_days !== null
            ? String(initialIssuesPolicy.retention_days)
            : '',
    );
    const [legalHoldEnabled, setLegalHoldEnabled] = useState(initialIssuesPolicy?.legal_hold_enabled ?? false);
    const [legalHoldReason, setLegalHoldReason] = useState(initialIssuesPolicy?.legal_hold_reason ?? '');
    const [retentionBusy, setRetentionBusy] = useState(false);

    useEffect(() => {
        const existing = compliance.retention_policies.find((p) => p.entity_scope === retentionScope);
        if (existing) {
            setRetentionDays(existing.retention_days !== null ? String(existing.retention_days) : '');
            setLegalHoldEnabled(existing.legal_hold_enabled);
            setLegalHoldReason(existing.legal_hold_reason ?? '');
        } else {
            setRetentionDays('');
            setLegalHoldEnabled(false);
            setLegalHoldReason('');
        }
    }, [compliance.retention_policies, retentionScope]);

    // Backup state
    const [backupBusy, setBackupBusy] = useState(false);
    const [verifyingId, setVerifyingId] = useState<number | null>(null);
    const [verifyResults, setVerifyResults] = useState<Record<number, VerifyRestoreResponse>>({});

    const createScim = async (e: React.FormEvent) => {
        e.preventDefault();
        if (!tokenName.trim()) return;
        setScimBusy(true);
        try {
            const res = await apiRequest<{ plain_token: string }>('/admin/scim/tokens', {
                method: 'POST',
                fallbackError: t('errors.serverErrorTitle'),
                body: { name: tokenName.trim() },
            });
            if (!res.ok || !res.data) {
                toast.error(res.error ?? t('errors.serverErrorTitle'));
                return;
            }
            setLatestToken(res.data.plain_token);
            setCopiedToken(false);
            setTokenName('');
            setDialog(null);
            toast.success(t('complianceHub.tokenCreatedToast'));
            router.reload({ only: ['compliance'] });
        } finally {
            setScimBusy(false);
        }
    };

    const copyLatestToken = async () => {
        if (!latestToken) return;
        try {
            await navigator.clipboard.writeText(latestToken);
            setCopiedToken(true);
            toast.success(t('common.copied'));
        } catch {
            toast.error(t('errors.serverErrorTitle'));
        }
    };

    const createSamlProvider = async (e: React.FormEvent) => {
        e.preventDefault();
        if (!samlName.trim() || !samlEntityId.trim() || !samlSsoUrl.trim() || !samlCert.trim()) return;
        setSamlBusy(true);
        try {
            const res = await apiRequest('/admin/saml/providers', {
                method: 'POST',
                fallbackError: t('errors.serverErrorTitle'),
                body: {
                    name: samlName.trim(),
                    entity_id: samlEntityId.trim(),
                    sso_url: samlSsoUrl.trim(),
                    x509_certificate: samlCert.trim(),
                },
            });
            if (!res.ok) {
                toast.error(res.error ?? t('errors.serverErrorTitle'));
                return;
            }
            setSamlName('');
            setSamlEntityId('');
            setSamlSsoUrl('');
            setSamlCert('');
            setDialog(null);
            toast.success(t('complianceHub.samlCreatedToast'));
            router.reload({ only: ['compliance'] });
        } finally {
            setSamlBusy(false);
        }
    };

    const createSiemStream = async (e: React.FormEvent) => {
        e.preventDefault();
        if (!siemName.trim() || !siemUrl.trim()) return;
        setSiemBusy(true);
        setSiemError(null);
        try {
            const res = await apiRequest('/admin/compliance/siem', {
                method: 'POST',
                fallbackError: t('errors.serverErrorTitle'),
                body: {
                    name: siemName.trim(),
                    provider: siemProvider,
                    endpoint_url: siemUrl.trim(),
                },
            });
            if (!res.ok) {
                const msg = res.error ?? t('errors.serverErrorTitle');
                setSiemError(msg);
                toast.error(msg);
                return;
            }
            setSiemName('');
            setSiemUrl('');
            setDialog(null);
            toast.success(t('complianceHub.siemCreatedToast'));
            router.reload({ only: ['compliance'] });
        } finally {
            setSiemBusy(false);
        }
    };

    const handleScopeChange = (scope: string) => {
        setRetentionScope(scope);
        const existing = compliance.retention_policies.find((p) => p.entity_scope === scope);
        if (existing) {
            setRetentionDays(existing.retention_days !== null ? String(existing.retention_days) : '');
            setLegalHoldEnabled(existing.legal_hold_enabled);
            setLegalHoldReason(existing.legal_hold_reason ?? '');
        } else {
            setRetentionDays('');
            setLegalHoldEnabled(false);
            setLegalHoldReason('');
        }
    };

    const saveRetentionPolicy = async (e: React.FormEvent) => {
        e.preventDefault();
        const trimmedDays = retentionDays.trim();
        const parsedDays = trimmedDays.length > 0 ? Number.parseInt(trimmedDays, 10) : null;
        setRetentionBusy(true);
        try {
            const res = await apiRequest('/admin/compliance/retention', {
                method: 'PUT',
                fallbackError: t('errors.serverErrorTitle'),
                body: {
                    entity_scope: retentionScope,
                    retention_days: parsedDays !== null && !Number.isNaN(parsedDays) ? parsedDays : null,
                    legal_hold_enabled: legalHoldEnabled,
                    legal_hold_reason: legalHoldReason.trim() || null,
                },
            });
            if (!res.ok) {
                toast.error(res.error ?? t('errors.serverErrorTitle'));
                return;
            }
            setDialog(null);
            toast.success(t('complianceHub.retentionSavedToast'));
            router.reload({ only: ['compliance'] });
        } finally {
            setRetentionBusy(false);
        }
    };

    const createBackup = async () => {
        setBackupBusy(true);
        try {
            const res = await apiRequest('/admin/compliance/backups', {
                method: 'POST',
                fallbackError: t('errors.serverErrorTitle'),
                body: {},
            });
            if (!res.ok) {
                toast.error(res.error ?? t('errors.serverErrorTitle'));
                return;
            }
            toast.success(t('complianceHub.backupCreatedToast'));
            router.reload({ only: ['compliance'] });
        } finally {
            setBackupBusy(false);
        }
    };

    const verifyBackup = async (backupId: number) => {
        setVerifyingId(backupId);
        try {
            const res = await apiRequest<VerifyRestoreResponse>(
                `/admin/compliance/backups/${backupId}/verify-restore`,
                {
                    method: 'POST',
                    fallbackError: t('errors.serverErrorTitle'),
                    body: {},
                },
            );
            if (!res.ok || !res.data) {
                toast.error(res.error ?? t('errors.serverErrorTitle'));
                return;
            }
            setVerifyResults((prev) => ({ ...prev, [backupId]: res.data! }));
            if (res.data.checksum_verified) {
                toast.success(t('complianceHub.backupVerifiedToast'));
            } else {
                toast.error(t('complianceHub.verificationFailedBadge'));
            }
        } finally {
            setVerifyingId(null);
        }
    };

    const scopeLabel = (scope: string) => {
        const key = `complianceHub.scopes.${scope}`;
        const label = t(key as TranslationKey);
        return label === key ? scope : label;
    };

    const openRetention = (scope: string) => {
        handleScopeChange(scope);
        setDialog('retention');
    };

    const firstUnsetScope =
        RETENTION_SCOPES.find((scope) => !compliance.retention_policies.some((p) => p.entity_scope === scope)) ??
        'issues';

    const statusBadge = (active: boolean) => (
        <Badge variant={active ? 'success' : 'default'}>
            {active ? t('complianceHub.statusActive') : t('complianceHub.statusRevoked')}
        </Badge>
    );

    const dialogProps = (name: NonNullable<typeof dialog>) => ({
        open: dialog === name,
        onOpenChange: (open: boolean) => setDialog(open ? name : null),
    });

    return (
        <OrgAdminLayout>
            <Head
                title={organization ? `${organization.name} · ${t('complianceHub.title')}` : t('complianceHub.title')}
            />
            <SettingsPageHeader
                icon={ShieldCheck}
                title={t('complianceHub.title')}
                subtitle={t('complianceHub.subtitle')}
            />
            <div className="space-y-6">
                <SettingsCard
                    title={t('complianceHub.samlSectionTitle')}
                    count={compliance.saml_providers.length}
                    action={
                        <Button type="button" size="sm" onClick={() => setDialog('saml')}>
                            <Plus className="h-4 w-4" />
                            {t('complianceHub.addSamlProvider')}
                        </Button>
                    }
                >
                    {compliance.saml_providers.length === 0 ? (
                        <SettingsEmpty>{t('complianceHub.emptySaml')}</SettingsEmpty>
                    ) : (
                        <SettingsRows>
                            {compliance.saml_providers.map((p) => (
                                <SettingsRow
                                    key={p.id}
                                    icon={ShieldPlus}
                                    inactive={!p.is_active}
                                    title={p.name}
                                    meta={statusBadge(p.is_active)}
                                    description={<span className="font-mono break-all">{p.entity_id}</span>}
                                    actions={
                                        <Button size="sm" variant="outline" asChild>
                                            <a href={`/auth/saml/${p.id}/metadata`} target="_blank" rel="noreferrer">
                                                {t('complianceHub.spMetadataLink')}
                                                <ExternalLink className="h-3.5 w-3.5" />
                                            </a>
                                        </Button>
                                    }
                                />
                            ))}
                        </SettingsRows>
                    )}
                </SettingsCard>

                <SettingsCard
                    title={t('complianceHub.scimSectionTitle')}
                    count={compliance.scim_tokens.length}
                    action={
                        <Button type="button" size="sm" onClick={() => setDialog('scim')}>
                            <Plus className="h-4 w-4" />
                            {t('complianceHub.createScimToken')}
                        </Button>
                    }
                >
                    {latestToken && (
                        <SettingsBody>
                            <SettingsNote tone="warning" icon={KeyRound}>
                                <p>{t('complianceHub.tokenOnceHint')}</p>
                                <div className="mt-2 flex flex-wrap items-center gap-2">
                                    <code className="min-w-0 flex-1 basis-60 font-mono break-all select-all">
                                        {latestToken}
                                    </code>
                                    <Button
                                        type="button"
                                        size="sm"
                                        variant="outline"
                                        onClick={() => void copyLatestToken()}
                                    >
                                        {copiedToken ? (
                                            <Check className="h-3.5 w-3.5" />
                                        ) : (
                                            <Copy className="h-3.5 w-3.5" />
                                        )}
                                        <span>{copiedToken ? t('common.copied') : t('common.copy')}</span>
                                    </Button>
                                </div>
                            </SettingsNote>
                        </SettingsBody>
                    )}
                    {compliance.scim_tokens.length === 0 ? (
                        <SettingsEmpty>{t('complianceHub.emptyScim')}</SettingsEmpty>
                    ) : (
                        <SettingsRows>
                            {compliance.scim_tokens.map((tok) => (
                                <SettingsRow
                                    key={tok.id}
                                    icon={KeyRound}
                                    inactive={!tok.is_active}
                                    title={tok.name}
                                    meta={statusBadge(tok.is_active)}
                                />
                            ))}
                        </SettingsRows>
                    )}
                </SettingsCard>

                <SettingsCard
                    title={t('complianceHub.siemSectionTitle')}
                    count={compliance.siem_streams.length}
                    action={
                        <Button type="button" size="sm" onClick={() => setDialog('siem')}>
                            <Plus className="h-4 w-4" />
                            {t('complianceHub.addSiemStream')}
                        </Button>
                    }
                >
                    {compliance.siem_streams.length === 0 ? (
                        <SettingsEmpty>{t('complianceHub.emptySiem')}</SettingsEmpty>
                    ) : (
                        <SettingsRows>
                            {compliance.siem_streams.map((stream) => (
                                <SettingsRow
                                    key={stream.id}
                                    icon={Activity}
                                    title={stream.name}
                                    meta={
                                        <span className="text-xs font-normal text-[var(--text-muted)]">
                                            {SIEM_PROVIDERS.find((opt) => opt.value === stream.provider)?.label ??
                                                stream.provider}
                                        </span>
                                    }
                                    description={<span className="font-mono break-all">{stream.endpoint_url}</span>}
                                />
                            ))}
                        </SettingsRows>
                    )}
                </SettingsCard>

                <SettingsCard
                    title={t('complianceHub.retentionSectionTitle')}
                    count={compliance.retention_policies.length}
                    action={
                        <Button type="button" size="sm" onClick={() => openRetention(firstUnsetScope)}>
                            <Plus className="h-4 w-4" />
                            {t('complianceHub.addRetention')}
                        </Button>
                    }
                >
                    {compliance.retention_policies.length === 0 ? (
                        <SettingsEmpty>{t('complianceHub.emptyRetention')}</SettingsEmpty>
                    ) : (
                        <SettingsRows>
                            {compliance.retention_policies.map((pol) => (
                                <SettingsRow
                                    key={pol.id}
                                    icon={Lock}
                                    title={scopeLabel(pol.entity_scope)}
                                    meta={
                                        pol.legal_hold_enabled && (
                                            <Badge variant="danger">{t('complianceHub.legalHoldActive')}</Badge>
                                        )
                                    }
                                    description={
                                        <>
                                            {pol.retention_days
                                                ? t('complianceHub.retentionDays', { count: pol.retention_days })
                                                : t('complianceHub.indefinite')}
                                            {pol.legal_hold_reason && ` · ${pol.legal_hold_reason}`}
                                        </>
                                    }
                                    actions={
                                        <Button
                                            type="button"
                                            size="icon"
                                            variant="ghost"
                                            title={t('common.edit')}
                                            aria-label={`${t('common.edit')}: ${scopeLabel(pol.entity_scope)}`}
                                            onClick={() => openRetention(pol.entity_scope)}
                                        >
                                            <Pencil className="h-4 w-4" />
                                        </Button>
                                    }
                                />
                            ))}
                        </SettingsRows>
                    )}
                </SettingsCard>

                <SettingsCard
                    title={t('complianceHub.backupSectionTitle')}
                    count={compliance.backups.length}
                    action={
                        <Button type="button" size="sm" disabled={backupBusy} onClick={() => void createBackup()}>
                            <Plus className="h-4 w-4" />
                            {t('complianceHub.createBackup')}
                        </Button>
                    }
                >
                    {compliance.backups.length === 0 ? (
                        <SettingsEmpty>{t('complianceHub.emptyBackups')}</SettingsEmpty>
                    ) : (
                        <SettingsRows>
                            {compliance.backups.map((b) => {
                                const verify = verifyResults[b.id];
                                return (
                                    <SettingsRow
                                        key={b.id}
                                        icon={DatabaseBackup}
                                        title={new Date(b.created_at).toLocaleString(locale)}
                                        meta={
                                            verify && (
                                                <Badge variant={verify.checksum_verified ? 'success' : 'danger'}>
                                                    {verify.checksum_verified
                                                        ? t('complianceHub.verifiedBadge')
                                                        : t('complianceHub.verificationFailedBadge')}
                                                </Badge>
                                            )
                                        }
                                        description={
                                            <>
                                                <span className="block">
                                                    {t('complianceHub.projectsCount')}: {b.entity_counts.projects ?? 0}{' '}
                                                    · {t('complianceHub.issuesCount')}: {b.entity_counts.issues ?? 0}
                                                </span>
                                                <span className="block font-mono text-[11px] break-all">
                                                    SHA-256: {b.checksum_sha256}
                                                </span>
                                            </>
                                        }
                                        actions={
                                            <Button
                                                type="button"
                                                size="sm"
                                                variant="outline"
                                                disabled={verifyingId === b.id}
                                                onClick={() => void verifyBackup(b.id)}
                                            >
                                                {t('complianceHub.verifyChecksum')}
                                            </Button>
                                        }
                                    />
                                );
                            })}
                        </SettingsRows>
                    )}
                </SettingsCard>
            </div>

            <Dialog {...dialogProps('scim')}>
                <DialogContent
                    header={
                        <DialogHeader>
                            <DialogTitle>{t('complianceHub.createScimToken')}</DialogTitle>
                        </DialogHeader>
                    }
                >
                    <form onSubmit={(e) => void createScim(e)} className="space-y-4">
                        <SettingsField id={`${id}-scim-name`} label={t('common.name')}>
                            <Input
                                id={`${id}-scim-name`}
                                value={tokenName}
                                onChange={(e) => setTokenName(e.target.value)}
                                placeholder={t('complianceHub.scimPlaceholder')}
                            />
                        </SettingsField>
                        <DialogActions
                            onCancel={() => setDialog(null)}
                            disabled={scimBusy || !tokenName.trim()}
                            submitLabel={t('complianceHub.createScimToken')}
                        />
                    </form>
                </DialogContent>
            </Dialog>

            <Dialog {...dialogProps('saml')}>
                <DialogContent
                    header={
                        <DialogHeader>
                            <DialogTitle>{t('complianceHub.addSamlProvider')}</DialogTitle>
                        </DialogHeader>
                    }
                >
                    <form onSubmit={(e) => void createSamlProvider(e)} className="space-y-4">
                        <SettingsField id={`${id}-saml-name`} label={t('common.name')}>
                            <Input
                                id={`${id}-saml-name`}
                                value={samlName}
                                onChange={(e) => setSamlName(e.target.value)}
                                placeholder={t('complianceHub.samlNamePlaceholder')}
                                required
                            />
                        </SettingsField>
                        <SettingsField id={`${id}-saml-entity`} label={t('complianceHub.samlEntityIdPlaceholder')}>
                            <Input
                                id={`${id}-saml-entity`}
                                value={samlEntityId}
                                onChange={(e) => setSamlEntityId(e.target.value)}
                                className="font-mono"
                                required
                            />
                        </SettingsField>
                        <SettingsField id={`${id}-saml-sso`} label={t('complianceHub.samlSsoUrlPlaceholder')}>
                            <Input
                                id={`${id}-saml-sso`}
                                value={samlSsoUrl}
                                onChange={(e) => setSamlSsoUrl(e.target.value)}
                                className="font-mono"
                                required
                            />
                        </SettingsField>
                        <SettingsField id={`${id}-saml-cert`} label={t('complianceHub.samlCertPlaceholder')}>
                            <Textarea
                                id={`${id}-saml-cert`}
                                rows={5}
                                value={samlCert}
                                onChange={(e) => setSamlCert(e.target.value)}
                                placeholder="-----BEGIN CERTIFICATE-----"
                                className="font-mono text-xs"
                                required
                            />
                        </SettingsField>
                        <DialogActions
                            onCancel={() => setDialog(null)}
                            disabled={
                                samlBusy ||
                                !samlName.trim() ||
                                !samlEntityId.trim() ||
                                !samlSsoUrl.trim() ||
                                !samlCert.trim()
                            }
                            submitLabel={t('complianceHub.addSamlProvider')}
                        />
                    </form>
                </DialogContent>
            </Dialog>

            <Dialog {...dialogProps('siem')}>
                <DialogContent
                    header={
                        <DialogHeader>
                            <DialogTitle>{t('complianceHub.addSiemStream')}</DialogTitle>
                        </DialogHeader>
                    }
                >
                    <form onSubmit={(e) => void createSiemStream(e)} className="space-y-4">
                        <div className="grid gap-4 sm:grid-cols-2">
                            <SettingsField id={`${id}-siem-name`} label={t('common.name')}>
                                <Input
                                    id={`${id}-siem-name`}
                                    value={siemName}
                                    onChange={(e) => setSiemName(e.target.value)}
                                    placeholder={t('complianceHub.siemNamePlaceholder')}
                                    required
                                />
                            </SettingsField>
                            <SettingsField id={`${id}-siem-provider`} label={t('complianceHub.siemProviderLabel')}>
                                <Select value={siemProvider} onValueChange={setSiemProvider}>
                                    <SelectTrigger id={`${id}-siem-provider`}>
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        {SIEM_PROVIDERS.map((opt) => (
                                            <SelectItem key={opt.value} value={opt.value}>
                                                {opt.label}
                                            </SelectItem>
                                        ))}
                                    </SelectContent>
                                </Select>
                            </SettingsField>
                        </div>
                        <SettingsField id={`${id}-siem-url`} label={t('platform.webhooks.url')}>
                            <Input
                                id={`${id}-siem-url`}
                                value={siemUrl}
                                onChange={(e) => {
                                    setSiemUrl(e.target.value);
                                    if (siemError) setSiemError(null);
                                }}
                                placeholder={t('complianceHub.siemUrlPlaceholder')}
                                className="font-mono"
                                required
                            />
                        </SettingsField>
                        {siemError && (
                            <SettingsNote tone="danger" role="alert">
                                {siemError}
                            </SettingsNote>
                        )}
                        <DialogActions
                            onCancel={() => setDialog(null)}
                            disabled={siemBusy || !siemName.trim() || !siemUrl.trim()}
                            submitLabel={t('complianceHub.addSiemStream')}
                        />
                    </form>
                </DialogContent>
            </Dialog>

            <Dialog {...dialogProps('retention')}>
                <DialogContent
                    header={
                        <DialogHeader>
                            <DialogTitle>{t('complianceHub.addRetention')}</DialogTitle>
                            <DialogDescription>{t('complianceHub.retentionSectionTitle')}</DialogDescription>
                        </DialogHeader>
                    }
                >
                    <form onSubmit={(e) => void saveRetentionPolicy(e)} className="space-y-4">
                        <div className="grid items-end gap-4 sm:grid-cols-2">
                            <SettingsField id={`${id}-retention-scope`} label={t('complianceHub.retentionScopeLabel')}>
                                <Select value={retentionScope} onValueChange={handleScopeChange}>
                                    <SelectTrigger id={`${id}-retention-scope`}>
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        {RETENTION_SCOPES.map((scope) => (
                                            <SelectItem key={scope} value={scope}>
                                                {scopeLabel(scope)}
                                            </SelectItem>
                                        ))}
                                    </SelectContent>
                                </Select>
                            </SettingsField>
                            <SettingsField
                                id={`${id}-retention-days`}
                                label={t('complianceHub.retentionDaysPlaceholder')}
                            >
                                <Input
                                    id={`${id}-retention-days`}
                                    type="number"
                                    min={1}
                                    value={retentionDays}
                                    onChange={(e) => setRetentionDays(e.target.value)}
                                    placeholder={t('complianceHub.indefinite')}
                                />
                            </SettingsField>
                        </div>
                        <div className="flex min-h-9 items-center justify-between gap-4">
                            <Label
                                htmlFor="legal-hold-toggle"
                                className="cursor-pointer text-sm font-medium tracking-normal text-[var(--text-primary)]"
                            >
                                {t('complianceHub.legalHoldToggle')}
                            </Label>
                            <Switch
                                id="legal-hold-toggle"
                                checked={legalHoldEnabled}
                                onCheckedChange={setLegalHoldEnabled}
                            />
                        </div>
                        <SettingsField id={`${id}-hold-reason`} label={t('complianceHub.legalHoldReasonPlaceholder')}>
                            <Input
                                id={`${id}-hold-reason`}
                                value={legalHoldReason}
                                onChange={(e) => setLegalHoldReason(e.target.value)}
                            />
                        </SettingsField>
                        <DialogActions
                            onCancel={() => setDialog(null)}
                            disabled={retentionBusy}
                            submitLabel={retentionBusy ? t('common.saving') : t('complianceHub.saveRetention')}
                        />
                    </form>
                </DialogContent>
            </Dialog>
        </OrgAdminLayout>
    );
}

function DialogActions({
    onCancel,
    disabled,
    submitLabel,
}: {
    onCancel: () => void;
    disabled: boolean;
    submitLabel: string;
}) {
    const { t } = useTranslation();
    return (
        <div className="flex flex-col-reverse gap-2 sm:flex-row sm:justify-end">
            <Button type="button" variant="outline" onClick={onCancel}>
                {t('common.cancel')}
            </Button>
            <Button type="submit" disabled={disabled}>
                {submitLabel}
            </Button>
        </div>
    );
}
