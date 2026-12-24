import { router, usePage } from '@inertiajs/react';
import { useState } from 'react';
import { useTranslation } from '@/i18n';
import type { SharedPageProps } from '@/types/auth';
import type { OrganizationDomainDto } from '@/types/integrations';
import { CheckCircle2, Globe, Plus } from 'lucide-react';
import {
    SettingsBody,
    SettingsCard,
    SettingsEmpty,
    SettingsNote,
    SettingsRow,
    SettingsRows,
} from '@/components/settings/SettingsPrimitives';
import { AddressLine, ConnectionDetails, DeleteButton } from '@/components/integrations/ConnectionParts';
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
import { Label } from '@/components/ui/label';
import { Switch } from '@/components/ui/switch';
import { Input } from '@/components/ui/input';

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
    const [deleteTarget, setDeleteTarget] = useState<OrganizationDomainDto | null>(null);

    const displayLoginUrl =
        typeof window !== 'undefined' && orgLoginUrl.startsWith('/')
            ? `${window.location.origin}${orgLoginUrl}`
            : orgLoginUrl;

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

    const removeDomain = () => {
        if (!deleteTarget) return;
        setBusyId(deleteTarget.id);
        setError(null);
        router.delete(`/admin/organization-domains/${deleteTarget.id}`, {
            preserveScroll: true,
            onFinish: () => setBusyId(null),
        });
    };

    return (
        <SettingsCard
            className="mt-6"
            data-testid="org-domains-card"
            title={t('integrations.domains.title')}
            count={domains.length > 0 ? domains.length : undefined}
            description={t('integrations.domains.subtitle')}
        >
            <SettingsBody>
                <div className="space-y-1 text-xs text-[var(--text-muted)]">
                    <AddressLine label={t('integrations.domains.orgLoginUrlLabel')} value={displayLoginUrl} />
                    <p>{t('integrations.domains.orgLoginUrlHelp')}</p>
                </div>

                <form onSubmit={addDomain} className="flex flex-col gap-2 sm:flex-row">
                    <Input
                        value={domainInput}
                        onChange={(e) => setDomainInput(e.target.value)}
                        placeholder={t('integrations.domains.domainPlaceholder')}
                        aria-label={t('integrations.domains.domainPlaceholder')}
                        className="max-sm:h-11"
                        data-testid="org-domain-input"
                    />
                    <Button
                        type="submit"
                        className="shrink-0 max-sm:h-11"
                        disabled={submitting || !domainInput.trim()}
                        data-testid="org-domain-add"
                    >
                        <Plus className="mr-1.5 h-4 w-4" />
                        {t('integrations.domains.addDomain')}
                    </Button>
                </form>

                {error && (
                    <SettingsNote role="alert" tone="danger">
                        {error}
                    </SettingsNote>
                )}
            </SettingsBody>

            {domains.length === 0 ? (
                <SettingsEmpty>{t('integrations.domains.empty')}</SettingsEmpty>
            ) : (
                <SettingsRows>
                    {domains.map((d) => {
                        const isVerified = Boolean(d.verified_at);
                        const isBusy = busyId === d.id;

                        return (
                            <SettingsRow
                                key={d.id}
                                data-testid={`org-domain-row-${d.domain}`}
                                icon={Globe}
                                title={d.domain}
                                meta={
                                    <Badge variant={isVerified ? 'success' : 'warning'}>
                                        {isVerified
                                            ? t('integrations.domains.verified')
                                            : t('integrations.domains.pending')}
                                    </Badge>
                                }
                                actions={
                                    <>
                                        {!isVerified && (
                                            <>
                                                <Button
                                                    type="button"
                                                    size="sm"
                                                    variant="outline"
                                                    className="max-sm:h-11"
                                                    disabled={isBusy}
                                                    onClick={() => verifyDomain(d.id, false)}
                                                >
                                                    <CheckCircle2 className="mr-1.5 h-3.5 w-3.5" />
                                                    {t('integrations.domains.verifyDns')}
                                                </Button>
                                                {isSuperAdmin && (
                                                    <Button
                                                        type="button"
                                                        size="sm"
                                                        variant="ghost"
                                                        className="max-sm:h-11"
                                                        disabled={isBusy}
                                                        onClick={() => verifyDomain(d.id, true)}
                                                        data-testid={`org-domain-manual-verify-${d.domain}`}
                                                    >
                                                        {t('integrations.domains.verifyManually')}
                                                    </Button>
                                                )}
                                            </>
                                        )}
                                        <DeleteButton
                                            name={d.domain}
                                            disabled={isBusy}
                                            onClick={() => setDeleteTarget(d)}
                                        />
                                    </>
                                }
                            >
                                {isVerified ? (
                                    <div className="mt-3 flex items-center justify-between gap-4 sm:pl-12">
                                        <div>
                                            <Label
                                                htmlFor={`enforce-sso-${d.id}`}
                                                className="text-sm font-medium tracking-normal"
                                            >
                                                {t('integrations.domains.enforceSso')}
                                            </Label>
                                            <p className="mt-0.5 text-xs text-[var(--text-muted)]">
                                                {t('integrations.domains.enforceSsoHelp')}
                                            </p>
                                        </div>
                                        <Switch
                                            id={`enforce-sso-${d.id}`}
                                            checked={d.sso_enforced}
                                            disabled={isBusy || (!d.sso_enforced && !hasActiveOidc)}
                                            className="shrink-0 disabled:pointer-events-none disabled:opacity-50"
                                            onCheckedChange={(checked) => toggleEnforce(d, checked)}
                                        />
                                    </div>
                                ) : (
                                    <ConnectionDetails>
                                        <p>{t('integrations.domains.dnsInstructions')}</p>
                                        <AddressLine
                                            label={t('integrations.connections.dnsHost')}
                                            name={d.domain}
                                            value={d.txt_host}
                                        />
                                        <AddressLine
                                            label={t('integrations.connections.dnsValue')}
                                            name={d.domain}
                                            value={d.txt_value}
                                        />
                                    </ConnectionDetails>
                                )}
                            </SettingsRow>
                        );
                    })}
                </SettingsRows>
            )}

            <AlertDialog open={deleteTarget !== null} onOpenChange={(open) => !open && setDeleteTarget(null)}>
                <AlertDialogContent>
                    <AlertDialogHeader>
                        <AlertDialogTitle>
                            {t('integrations.domains.deleteTitle', { domain: deleteTarget?.domain ?? '' })}
                        </AlertDialogTitle>
                        <AlertDialogDescription>{t('integrations.domains.deleteBody')}</AlertDialogDescription>
                    </AlertDialogHeader>
                    <AlertDialogFooter>
                        <AlertDialogCancel>{t('common.cancel')}</AlertDialogCancel>
                        <AlertDialogAction onClick={removeDomain}>{t('common.delete')}</AlertDialogAction>
                    </AlertDialogFooter>
                </AlertDialogContent>
            </AlertDialog>
        </SettingsCard>
    );
}
