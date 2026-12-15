import { router, usePage } from '@inertiajs/react';
import { Check, CheckCircle2, Copy, Globe, Plus, ShieldCheck, Trash2 } from 'lucide-react';
import { useState } from 'react';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Switch } from '@/components/ui/switch';
import { useTranslation } from '@/i18n';
import type { SharedPageProps } from '@/types/auth';
import type { OrganizationDomainDto } from '@/types/integrations';

export function OrganizationDomainsCard({
    domains,
    orgLoginUrl,
    hasActiveOidc,
}: {
    domains: OrganizationDomainDto[];
    orgLoginUrl: string;
    hasActiveOidc: boolean;
}) {
    const { t } = useTranslation();
    const { auth } = usePage<SharedPageProps>().props;
    const isSuperAdmin = Boolean(auth.user?.is_super_admin);

    const [domainInput, setDomainInput] = useState('');
    const [submitting, setSubmitting] = useState(false);
    const [error, setError] = useState<string | null>(null);
    const [busyId, setBusyId] = useState<number | null>(null);
    const [copiedKey, setCopiedKey] = useState<string | null>(null);

    const displayLoginUrl =
        typeof window !== 'undefined' && orgLoginUrl.startsWith('/')
            ? `${window.location.origin}${orgLoginUrl}`
            : orgLoginUrl;

    const copyText = async (key: string, value: string) => {
        try {
            await navigator.clipboard.writeText(value);
            setCopiedKey(key);
            setTimeout(() => setCopiedKey((prev) => (prev === key ? null : prev)), 1800);
        } catch {
            // Clipboard unavailable
        }
    };

    const addDomain = (e: React.FormEvent) => {
        e.preventDefault();
        if (!domainInput.trim()) return;
        setSubmitting(true);
        setError(null);
        router.post(
            '/admin/organization-domains',
            { domain: domainInput.trim() },
            {
                preserveScroll: true,
                onSuccess: () => setDomainInput(''),
                onError: (errs) => setError(errs.domain ?? Object.values(errs)[0] ?? null),
                onFinish: () => setSubmitting(false),
            },
        );
    };

    const verifyDomain = (id: number, forceVerify = false) => {
        setBusyId(id);
        setError(null);
        router.post(
            `/admin/organization-domains/${id}/verify`,
            { force_verify: forceVerify },
            {
                preserveScroll: true,
                onError: (errs) => setError(errs.domain ?? Object.values(errs)[0] ?? null),
                onFinish: () => setBusyId(null),
            },
        );
    };

    const toggleEnforce = (item: OrganizationDomainDto, checked: boolean) => {
        setBusyId(item.id);
        setError(null);
        router.patch(
            `/admin/organization-domains/${item.id}`,
            { sso_enforced: checked },
            {
                preserveScroll: true,
                onError: (errs) => setError(errs.sso_enforced ?? Object.values(errs)[0] ?? null),
                onFinish: () => setBusyId(null),
            },
        );
    };

    const removeDomain = (id: number) => {
        setBusyId(id);
        setError(null);
        router.delete(`/admin/organization-domains/${id}`, {
            preserveScroll: true,
            onFinish: () => setBusyId(null),
        });
    };

    return (
        <Card className="mt-6" data-testid="org-domains-card">
            <CardHeader>
                <CardTitle className="flex items-center gap-2 text-base">
                    <ShieldCheck className="h-4 w-4 text-[var(--accent-fg)]" />
                    <span>{t('integrations.domains.title')}</span>
                </CardTitle>
                <CardDescription>{t('integrations.domains.subtitle')}</CardDescription>
            </CardHeader>
            <CardContent className="space-y-5">
                <div className="space-y-1.5 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-subtle)] p-3">
                    <Label className="text-xs font-medium">{t('integrations.domains.orgLoginUrlLabel')}</Label>
                    <div className="flex items-center gap-2">
                        <code className="flex-1 truncate rounded bg-[var(--bg-base)] px-2.5 py-1.5 font-mono text-xs">
                            {displayLoginUrl}
                        </code>
                        <Button
                            type="button"
                            size="sm"
                            variant="outline"
                            onClick={() => copyText('login-url', displayLoginUrl)}
                        >
                            {copiedKey === 'login-url' ? (
                                <Check className="h-3.5 w-3.5" />
                            ) : (
                                <Copy className="h-3.5 w-3.5" />
                            )}
                        </Button>
                    </div>
                    <p className="text-xs text-[var(--text-muted)]">{t('integrations.domains.orgLoginUrlHelp')}</p>
                </div>

                <form onSubmit={addDomain} className="flex flex-col gap-2 sm:flex-row">
                    <Input
                        value={domainInput}
                        onChange={(e) => setDomainInput(e.target.value)}
                        placeholder={t('integrations.domains.domainPlaceholder')}
                        aria-label={t('integrations.domains.domainPlaceholder')}
                        data-testid="org-domain-input"
                    />
                    <Button type="submit" disabled={submitting || !domainInput.trim()} data-testid="org-domain-add">
                        <Plus className="mr-1.5 h-4 w-4" />
                        {t('integrations.domains.addDomain')}
                    </Button>
                </form>

                {error && <p className="text-xs text-[var(--danger-fg)]">{error}</p>}

                {domains.length === 0 ? (
                    <p className="text-xs text-[var(--text-muted)]">{t('integrations.domains.empty')}</p>
                ) : (
                    <div className="space-y-3">
                        {domains.map((d) => {
                            const isVerified = Boolean(d.verified_at);
                            const isBusy = busyId === d.id;

                            return (
                                <div
                                    key={d.id}
                                    className="space-y-3 rounded-md border border-[var(--border-subtle)] p-3"
                                    data-testid={`org-domain-row-${d.domain}`}
                                >
                                    <div className="flex flex-wrap items-center justify-between gap-2">
                                        <div className="flex items-center gap-2">
                                            <Globe className="h-4 w-4 text-[var(--text-muted)]" />
                                            <span className="font-mono text-sm font-medium">{d.domain}</span>
                                            <Badge variant={isVerified ? 'success' : 'warning'}>
                                                {isVerified
                                                    ? t('integrations.domains.verified')
                                                    : t('integrations.domains.pending')}
                                            </Badge>
                                        </div>
                                        <div className="flex items-center gap-2">
                                            {!isVerified && (
                                                <>
                                                    <Button
                                                        type="button"
                                                        size="sm"
                                                        variant="outline"
                                                        disabled={isBusy}
                                                        onClick={() => verifyDomain(d.id, false)}
                                                    >
                                                        <CheckCircle2 className="mr-1 h-3.5 w-3.5" />
                                                        {t('integrations.domains.verifyDns')}
                                                    </Button>
                                                    {isSuperAdmin && (
                                                        <Button
                                                            type="button"
                                                            size="sm"
                                                            variant="secondary"
                                                            disabled={isBusy}
                                                            onClick={() => verifyDomain(d.id, true)}
                                                            data-testid={`org-domain-manual-verify-${d.domain}`}
                                                        >
                                                            {t('integrations.domains.verifyManually')}
                                                        </Button>
                                                    )}
                                                </>
                                            )}
                                            <Button
                                                type="button"
                                                size="sm"
                                                variant="ghost"
                                                disabled={isBusy}
                                                onClick={() => removeDomain(d.id)}
                                                aria-label={t('common.delete')}
                                            >
                                                <Trash2 className="h-4 w-4 text-[var(--danger-fg)]" />
                                            </Button>
                                        </div>
                                    </div>

                                    {!isVerified && (
                                        <div className="space-y-1.5 rounded bg-[var(--bg-subtle)] p-2.5 text-xs">
                                            <p className="text-[var(--text-muted)]">
                                                {t('integrations.domains.dnsInstructions')}
                                            </p>
                                            <div className="flex flex-wrap items-center gap-2">
                                                <span className="font-medium">TXT Host:</span>
                                                <code className="rounded bg-[var(--bg-base)] px-1.5 py-0.5 font-mono">
                                                    {d.txt_host}
                                                </code>
                                                <Button
                                                    type="button"
                                                    size="sm"
                                                    variant="ghost"
                                                    className="h-6 px-1.5"
                                                    onClick={() => copyText(`host-${d.id}`, d.txt_host)}
                                                >
                                                    {copiedKey === `host-${d.id}` ? (
                                                        <Check className="h-3 w-3" />
                                                    ) : (
                                                        <Copy className="h-3 w-3" />
                                                    )}
                                                </Button>
                                            </div>
                                            <div className="flex flex-wrap items-center gap-2">
                                                <span className="font-medium">TXT Value:</span>
                                                <code className="rounded bg-[var(--bg-base)] px-1.5 py-0.5 font-mono">
                                                    {d.txt_value}
                                                </code>
                                                <Button
                                                    type="button"
                                                    size="sm"
                                                    variant="ghost"
                                                    className="h-6 px-1.5"
                                                    onClick={() => copyText(`val-${d.id}`, d.txt_value)}
                                                >
                                                    {copiedKey === `val-${d.id}` ? (
                                                        <Check className="h-3 w-3" />
                                                    ) : (
                                                        <Copy className="h-3 w-3" />
                                                    )}
                                                </Button>
                                            </div>
                                        </div>
                                    )}

                                    {isVerified && (
                                        <div className="flex items-center justify-between gap-4 border-t border-[var(--border-subtle)] pt-2.5">
                                            <div>
                                                <Label htmlFor={`enforce-sso-${d.id}`} className="text-xs font-medium">
                                                    {t('integrations.domains.enforceSso')}
                                                </Label>
                                                <p className="text-[11px] text-[var(--text-muted)]">
                                                    {t('integrations.domains.enforceSsoHelp')}
                                                </p>
                                            </div>
                                            <Switch
                                                id={`enforce-sso-${d.id}`}
                                                checked={d.sso_enforced}
                                                disabled={isBusy || (!d.sso_enforced && !hasActiveOidc)}
                                                onCheckedChange={(checked) => toggleEnforce(d, checked)}
                                            />
                                        </div>
                                    )}
                                </div>
                            );
                        })}
                    </div>
                )}
            </CardContent>
        </Card>
    );
}
