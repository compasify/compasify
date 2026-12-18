import { Head, router } from '@inertiajs/react';
import {
    Activity,
    Check,
    Copy,
    DatabaseBackup,
    ExternalLink,
    KeyRound,
    Lock,
    ShieldCheck,
    ShieldPlus,
} from 'lucide-react';
import { useEffect, useState } from 'react';
import { toast } from 'sonner';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Switch } from '@/components/ui/switch';
import { Textarea } from '@/components/ui/textarea';
import { useTranslation } from '@/i18n';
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
    const { t } = useTranslation();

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

    return (
        <OrgAdminLayout maxWidth="max-w-5xl">
            <Head
                title={organization ? `${organization.name} · ${t('complianceHub.title')}` : t('complianceHub.title')}
            />
            <div className="space-y-6">
                <div>
                    <h1 className="flex items-center gap-2 text-2xl font-bold tracking-tight text-[var(--text-primary)]">
                        <ShieldCheck className="h-5 w-5 text-[var(--accent-fg)]" />
                        <span>{t('complianceHub.title')}</span>
                    </h1>
                    <p className="text-sm text-[var(--text-muted)]">{t('complianceHub.subtitle')}</p>
                </div>

                <div className="grid gap-6 lg:grid-cols-2">
                    {/* SCIM 2.0 Provisioning Tokens */}
                    <Card>
                        <CardHeader>
                            <CardTitle className="flex items-center gap-2 text-base">
                                <KeyRound className="h-4 w-4 text-[var(--accent-fg)]" />
                                <span>{t('complianceHub.scimSectionTitle')}</span>
                            </CardTitle>
                        </CardHeader>
                        <CardContent className="space-y-3">
                            <form onSubmit={(e) => void createScim(e)} className="flex gap-2">
                                <Input
                                    value={tokenName}
                                    onChange={(e) => setTokenName(e.target.value)}
                                    placeholder={t('complianceHub.scimPlaceholder')}
                                />
                                <Button type="submit" disabled={scimBusy || !tokenName.trim()}>
                                    {t('complianceHub.createScimToken')}
                                </Button>
                            </form>
                            {latestToken && (
                                <div className="flex items-center justify-between gap-2 rounded-md border border-[var(--border-default)] bg-[var(--warning-bg)] p-2.5 text-xs text-[var(--warning-fg)]">
                                    <span className="font-mono break-all">{latestToken}</span>
                                    <Button
                                        type="button"
                                        size="sm"
                                        variant="outline"
                                        className="h-7 shrink-0 gap-1"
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
                            )}
                            {compliance.scim_tokens.length === 0 ? (
                                <p className="rounded-md border border-dashed border-[var(--border-subtle)] py-6 text-center text-xs text-[var(--text-muted)]">
                                    {t('complianceHub.emptyScim')}
                                </p>
                            ) : (
                                <div className="space-y-2">
                                    {compliance.scim_tokens.map((tok) => (
                                        <div
                                            key={tok.id}
                                            className="flex items-center justify-between rounded-md border border-[var(--border-subtle)] bg-[var(--bg-subtle)] px-3 py-2 text-sm"
                                        >
                                            <span className="font-medium text-[var(--text-primary)]">{tok.name}</span>
                                            <Badge variant={tok.is_active ? 'success' : 'outline'}>
                                                {tok.is_active
                                                    ? t('complianceHub.statusActive')
                                                    : t('complianceHub.statusRevoked')}
                                            </Badge>
                                        </div>
                                    ))}
                                </div>
                            )}
                        </CardContent>
                    </Card>

                    {/* Organization Backup Snapshots */}
                    <Card>
                        <CardHeader className="flex flex-row items-center justify-between gap-2">
                            <CardTitle className="flex items-center gap-2 text-base">
                                <DatabaseBackup className="h-4 w-4 text-[var(--accent-fg)]" />
                                <span>{t('complianceHub.backupSectionTitle')}</span>
                            </CardTitle>
                            <Button type="button" size="sm" disabled={backupBusy} onClick={() => void createBackup()}>
                                {t('complianceHub.createBackup')}
                            </Button>
                        </CardHeader>
                        <CardContent className="space-y-2.5">
                            {compliance.backups.length === 0 ? (
                                <p className="rounded-md border border-dashed border-[var(--border-subtle)] py-6 text-center text-xs text-[var(--text-muted)]">
                                    {t('complianceHub.emptyBackups')}
                                </p>
                            ) : (
                                compliance.backups.map((b) => {
                                    const verify = verifyResults[b.id];
                                    return (
                                        <div
                                            key={b.id}
                                            className="space-y-2 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-subtle)] p-3 text-xs"
                                        >
                                            <div className="flex flex-wrap items-center justify-between gap-2">
                                                <div className="min-w-0 flex-1 font-mono text-[var(--text-primary)] truncate">
                                                    SHA-256: {b.checksum_sha256}
                                                </div>
                                                <Button
                                                    type="button"
                                                    size="sm"
                                                    variant="outline"
                                                    className="h-7 shrink-0 text-xs"
                                                    disabled={verifyingId === b.id}
                                                    onClick={() => void verifyBackup(b.id)}
                                                >
                                                    {t('complianceHub.verifyChecksum')}
                                                </Button>
                                            </div>
                                            <div className="flex flex-wrap items-center justify-between gap-2 text-[var(--text-muted)]">
                                                <span>
                                                    {t('complianceHub.projectsCount')}: {b.entity_counts.projects ?? 0}{' '}
                                                    · {t('complianceHub.issuesCount')}: {b.entity_counts.issues ?? 0}
                                                </span>
                                                {verify && (
                                                    <Badge variant={verify.checksum_verified ? 'success' : 'danger'}>
                                                        {verify.checksum_verified
                                                            ? t('complianceHub.verifiedBadge')
                                                            : t('complianceHub.verificationFailedBadge')}
                                                    </Badge>
                                                )}
                                            </div>
                                        </div>
                                    );
                                })
                            )}
                        </CardContent>
                    </Card>

                    {/* SAML 2.0 Identity Providers */}
                    <Card>
                        <CardHeader>
                            <CardTitle className="flex items-center gap-2 text-base">
                                <ShieldPlus className="h-4 w-4 text-[var(--accent-fg)]" />
                                <span>{t('complianceHub.samlSectionTitle')}</span>
                            </CardTitle>
                        </CardHeader>
                        <CardContent className="space-y-4">
                            <form onSubmit={(e) => void createSamlProvider(e)} className="space-y-2.5">
                                <Input
                                    value={samlName}
                                    onChange={(e) => setSamlName(e.target.value)}
                                    placeholder={t('complianceHub.samlNamePlaceholder')}
                                    required
                                />
                                <Input
                                    value={samlEntityId}
                                    onChange={(e) => setSamlEntityId(e.target.value)}
                                    placeholder={t('complianceHub.samlEntityIdPlaceholder')}
                                    required
                                />
                                <Input
                                    value={samlSsoUrl}
                                    onChange={(e) => setSamlSsoUrl(e.target.value)}
                                    placeholder={t('complianceHub.samlSsoUrlPlaceholder')}
                                    required
                                />
                                <Textarea
                                    rows={3}
                                    value={samlCert}
                                    onChange={(e) => setSamlCert(e.target.value)}
                                    placeholder={t('complianceHub.samlCertPlaceholder')}
                                    required
                                />
                                <Button
                                    type="submit"
                                    size="sm"
                                    disabled={
                                        samlBusy ||
                                        !samlName.trim() ||
                                        !samlEntityId.trim() ||
                                        !samlSsoUrl.trim() ||
                                        !samlCert.trim()
                                    }
                                >
                                    {t('complianceHub.addSamlProvider')}
                                </Button>
                            </form>

                            {compliance.saml_providers.length === 0 ? (
                                <p className="rounded-md border border-dashed border-[var(--border-subtle)] py-5 text-center text-xs text-[var(--text-muted)]">
                                    {t('complianceHub.emptySaml')}
                                </p>
                            ) : (
                                <div className="space-y-2">
                                    {compliance.saml_providers.map((p) => (
                                        <div
                                            key={p.id}
                                            className="flex flex-wrap items-center justify-between gap-2 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-subtle)] px-3 py-2 text-xs"
                                        >
                                            <div className="min-w-0">
                                                <div className="font-medium text-sm text-[var(--text-primary)]">
                                                    {p.name}
                                                </div>
                                                <div className="truncate font-mono text-[var(--text-muted)]">
                                                    {p.entity_id}
                                                </div>
                                            </div>
                                            <div className="flex items-center gap-2">
                                                <Badge variant={p.is_active ? 'success' : 'outline'}>
                                                    {p.is_active
                                                        ? t('complianceHub.statusActive')
                                                        : t('complianceHub.statusRevoked')}
                                                </Badge>
                                                <a
                                                    href={`/auth/saml/${p.id}/metadata`}
                                                    target="_blank"
                                                    rel="noreferrer"
                                                    className="inline-flex items-center gap-1 rounded border border-[var(--border-default)] bg-[var(--bg-elevated)] px-2 py-1 text-xs font-medium text-[var(--accent-fg)] hover:bg-[var(--bg-hover)]"
                                                >
                                                    <span>{t('complianceHub.spMetadataLink')}</span>
                                                    <ExternalLink className="h-3 w-3" />
                                                </a>
                                            </div>
                                        </div>
                                    ))}
                                </div>
                            )}
                        </CardContent>
                    </Card>

                    {/* SIEM Audit Log Streams */}
                    <Card>
                        <CardHeader>
                            <CardTitle className="flex items-center gap-2 text-base">
                                <Activity className="h-4 w-4 text-[var(--accent-fg)]" />
                                <span>{t('complianceHub.siemSectionTitle')}</span>
                            </CardTitle>
                        </CardHeader>
                        <CardContent className="space-y-4">
                            <form onSubmit={(e) => void createSiemStream(e)} className="space-y-2.5">
                                <div className="grid gap-2 sm:grid-cols-2">
                                    <Input
                                        value={siemName}
                                        onChange={(e) => setSiemName(e.target.value)}
                                        placeholder={t('complianceHub.siemNamePlaceholder')}
                                        required
                                    />
                                    <Select value={siemProvider} onValueChange={setSiemProvider}>
                                        <SelectTrigger aria-label={t('complianceHub.siemProviderLabel')}>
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
                                </div>
                                <div className="flex gap-2">
                                    <Input
                                        value={siemUrl}
                                        onChange={(e) => {
                                            setSiemUrl(e.target.value);
                                            if (siemError) setSiemError(null);
                                        }}
                                        placeholder={t('complianceHub.siemUrlPlaceholder')}
                                        required
                                    />
                                    <Button type="submit" disabled={siemBusy || !siemName.trim() || !siemUrl.trim()}>
                                        {t('complianceHub.addSiemStream')}
                                    </Button>
                                </div>
                                {siemError && (
                                    <p className="rounded-md border border-[var(--danger-fg)]/30 bg-[var(--danger-bg)] px-2.5 py-1.5 text-xs text-[var(--danger-fg)]">
                                        {siemError}
                                    </p>
                                )}
                            </form>

                            {compliance.siem_streams.length === 0 ? (
                                <p className="rounded-md border border-dashed border-[var(--border-subtle)] py-5 text-center text-xs text-[var(--text-muted)]">
                                    {t('complianceHub.emptySiem')}
                                </p>
                            ) : (
                                <div className="space-y-2">
                                    {compliance.siem_streams.map((stream) => (
                                        <div
                                            key={stream.id}
                                            className="flex flex-wrap items-center justify-between gap-2 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-subtle)] px-3 py-2 text-xs"
                                        >
                                            <div className="min-w-0">
                                                <div className="font-medium text-sm text-[var(--text-primary)]">
                                                    {stream.name}
                                                </div>
                                                <div className="truncate font-mono text-[var(--text-muted)]">
                                                    {stream.endpoint_url}
                                                </div>
                                            </div>
                                            <Badge variant="outline">{stream.provider}</Badge>
                                        </div>
                                    ))}
                                </div>
                            )}
                        </CardContent>
                    </Card>
                </div>

                {/* Data Retention & Legal Hold */}
                <Card>
                    <CardHeader>
                        <CardTitle className="flex items-center gap-2 text-base">
                            <Lock className="h-4 w-4 text-[var(--accent-fg)]" />
                            <span>{t('complianceHub.retentionSectionTitle')}</span>
                        </CardTitle>
                    </CardHeader>
                    <CardContent className="space-y-4">
                        <form
                            onSubmit={(e) => void saveRetentionPolicy(e)}
                            className="grid gap-3 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-subtle)] p-3.5 md:grid-cols-4 md:items-end"
                        >
                            <div className="space-y-1">
                                <Label className="text-xs">{t('complianceHub.retentionScopeLabel')}</Label>
                                <Select value={retentionScope} onValueChange={handleScopeChange}>
                                    <SelectTrigger>
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        {RETENTION_SCOPES.map((scope) => (
                                            <SelectItem key={scope} value={scope}>
                                                {scope}
                                            </SelectItem>
                                        ))}
                                    </SelectContent>
                                </Select>
                            </div>
                            <div className="space-y-1">
                                <Label className="text-xs">{t('complianceHub.retentionDaysPlaceholder')}</Label>
                                <Input
                                    type="number"
                                    min={1}
                                    value={retentionDays}
                                    onChange={(e) => setRetentionDays(e.target.value)}
                                    placeholder={t('complianceHub.indefinite')}
                                />
                            </div>
                            <div className="space-y-1.5">
                                <div className="flex items-center gap-2">
                                    <Switch
                                        id="legal-hold-toggle"
                                        checked={legalHoldEnabled}
                                        onCheckedChange={setLegalHoldEnabled}
                                    />
                                    <Label htmlFor="legal-hold-toggle" className="cursor-pointer text-xs">
                                        {t('complianceHub.legalHoldToggle')}
                                    </Label>
                                </div>
                                <Input
                                    value={legalHoldReason}
                                    onChange={(e) => setLegalHoldReason(e.target.value)}
                                    placeholder={t('complianceHub.legalHoldReasonPlaceholder')}
                                />
                            </div>
                            <div className="flex justify-end">
                                <Button type="submit" disabled={retentionBusy} className="w-full md:w-auto">
                                    {retentionBusy ? t('common.saving') : t('complianceHub.saveRetention')}
                                </Button>
                            </div>
                        </form>

                        {compliance.retention_policies.length === 0 ? (
                            <p className="rounded-md border border-dashed border-[var(--border-subtle)] py-5 text-center text-xs text-[var(--text-muted)]">
                                {t('complianceHub.emptyRetention')}
                            </p>
                        ) : (
                            <div className="flex flex-wrap gap-3">
                                {compliance.retention_policies.map((pol) => (
                                    <button
                                        type="button"
                                        key={pol.id}
                                        onClick={() => handleScopeChange(pol.entity_scope)}
                                        className="space-y-1 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-subtle)] px-3.5 py-2.5 text-left text-sm transition-colors hover:bg-[var(--bg-hover)]"
                                    >
                                        <div className="font-medium text-[var(--text-primary)]">{pol.entity_scope}</div>
                                        <div className="flex flex-wrap items-center gap-2 text-xs text-[var(--text-secondary)]">
                                            <span>
                                                {pol.retention_days
                                                    ? `${pol.retention_days}d`
                                                    : t('complianceHub.indefinite')}
                                            </span>
                                            {pol.legal_hold_enabled && (
                                                <Badge variant="danger">{t('complianceHub.legalHoldActive')}</Badge>
                                            )}
                                        </div>
                                        {pol.legal_hold_reason && (
                                            <div className="text-[11px] text-[var(--text-muted)]">
                                                {pol.legal_hold_reason}
                                            </div>
                                        )}
                                    </button>
                                ))}
                            </div>
                        )}
                    </CardContent>
                </Card>
            </div>
        </OrgAdminLayout>
    );
}
