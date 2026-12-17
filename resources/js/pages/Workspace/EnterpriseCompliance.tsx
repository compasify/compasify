import { Head, router } from '@inertiajs/react';
import { DatabaseBackup, KeyRound, ShieldCheck } from 'lucide-react';
import { useState } from 'react';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { useTranslation } from '@/i18n';
import { AppShell } from '@/layouts/AppShell';
import { buildJsonHeaders } from '@/lib/http';

interface CompliancePayload {
    saml_providers: { id: number; name: string; entity_id: string; is_active: boolean }[];
    scim_tokens: { id: number; name: string; is_active: boolean }[];
    siem_streams: { id: number; name: string; provider: string; endpoint_url: string }[];
    retention_policies: {
        id: number;
        entity_scope: string;
        retention_days: number | null;
        legal_hold_enabled: boolean;
    }[];
    backups: { id: number; checksum_sha256: string; entity_counts: Record<string, number>; created_at: string }[];
}

export default function EnterpriseCompliance({ compliance }: { compliance: CompliancePayload }) {
    const { t } = useTranslation();
    const [tokenName, setTokenName] = useState('');
    const [latestToken, setLatestToken] = useState<string | null>(null);
    const [busy, setBusy] = useState(false);

    const createScim = async () => {
        if (!tokenName.trim()) return;
        setBusy(true);
        try {
            const res = await fetch('/admin/scim/tokens', {
                method: 'POST',
                headers: buildJsonHeaders(),
                body: JSON.stringify({ name: tokenName.trim() }),
            });
            if (res.ok) {
                const data = await res.json();
                setLatestToken(data.plain_token);
                setTokenName('');
                router.reload({ only: ['compliance'] });
            }
        } finally {
            setBusy(false);
        }
    };

    const createBackup = async () => {
        setBusy(true);
        try {
            const res = await fetch('/admin/compliance/backups', {
                method: 'POST',
                headers: buildJsonHeaders(),
                body: JSON.stringify({}),
            });
            if (res.ok) {
                router.reload({ only: ['compliance'] });
            }
        } finally {
            setBusy(false);
        }
    };

    return (
        <AppShell>
            <Head title={t('complianceHub.title')} />
            <div className="space-y-6">
                <div>
                    <h1 className="flex items-center gap-2 text-2xl font-bold tracking-tight">
                        <ShieldCheck className="h-5 w-5 text-[var(--accent-fg)]" />
                        <span>{t('complianceHub.title')}</span>
                    </h1>
                    <p className="text-sm text-[var(--text-muted)]">{t('complianceHub.subtitle')}</p>
                </div>

                <div className="grid gap-6 lg:grid-cols-2">
                    <Card>
                        <CardHeader>
                            <CardTitle className="flex items-center gap-2 text-base">
                                <KeyRound className="h-4 w-4" />
                                <span>{t('complianceHub.scimSectionTitle')}</span>
                            </CardTitle>
                        </CardHeader>
                        <CardContent className="space-y-3">
                            <div className="flex gap-2">
                                <Input
                                    value={tokenName}
                                    onChange={(e) => setTokenName(e.target.value)}
                                    placeholder={t('complianceHub.scimPlaceholder')}
                                />
                                <Button disabled={busy || !tokenName.trim()} onClick={createScim}>
                                    {t('complianceHub.createScimToken')}
                                </Button>
                            </div>
                            {latestToken && (
                                <div className="rounded-md border border-amber-500/40 bg-amber-500/10 p-2 text-xs font-mono break-all">
                                    {latestToken}
                                </div>
                            )}
                            {compliance.scim_tokens.map((tok) => (
                                <div
                                    key={tok.id}
                                    className="flex items-center justify-between rounded-md border border-[var(--border-subtle)] px-3 py-2 text-sm"
                                >
                                    <span>{tok.name}</span>
                                    <Badge variant="outline">
                                        {tok.is_active
                                            ? t('complianceHub.statusActive')
                                            : t('complianceHub.statusRevoked')}
                                    </Badge>
                                </div>
                            ))}
                        </CardContent>
                    </Card>

                    <Card>
                        <CardHeader className="flex flex-row items-center justify-between">
                            <CardTitle className="flex items-center gap-2 text-base">
                                <DatabaseBackup className="h-4 w-4" />
                                <span>{t('complianceHub.backupSectionTitle')}</span>
                            </CardTitle>
                            <Button size="sm" disabled={busy} onClick={createBackup}>
                                {t('complianceHub.createBackup')}
                            </Button>
                        </CardHeader>
                        <CardContent className="space-y-2">
                            {compliance.backups.map((b) => (
                                <div
                                    key={b.id}
                                    className="rounded-md border border-[var(--border-subtle)] p-2.5 text-xs space-y-1"
                                >
                                    <div className="font-mono truncate">SHA-256: {b.checksum_sha256}</div>
                                    <div className="text-[var(--text-muted)]">
                                        {t('complianceHub.projectsCount')}: {b.entity_counts.projects ?? 0} ·{' '}
                                        {t('complianceHub.issuesCount')}: {b.entity_counts.issues ?? 0}
                                    </div>
                                </div>
                            ))}
                        </CardContent>
                    </Card>
                </div>

                <Card>
                    <CardHeader>
                        <CardTitle className="text-base">{t('complianceHub.retentionSectionTitle')}</CardTitle>
                    </CardHeader>
                    <CardContent className="flex flex-wrap gap-3">
                        {compliance.retention_policies.map((pol) => (
                            <div
                                key={pol.id}
                                className="rounded-md border border-[var(--border-subtle)] px-3 py-2 text-sm space-y-1"
                            >
                                <div className="font-medium">{pol.entity_scope}</div>
                                <div className="flex items-center gap-2 text-xs">
                                    <span>
                                        {pol.retention_days
                                            ? `${pol.retention_days}d`
                                            : t('complianceHub.indefinite')}
                                    </span>
                                    {pol.legal_hold_enabled && (
                                        <Badge variant="danger">{t('complianceHub.legalHoldActive')}</Badge>
                                    )}
                                </div>
                            </div>
                        ))}
                    </CardContent>
                </Card>
            </div>
        </AppShell>
    );
}
