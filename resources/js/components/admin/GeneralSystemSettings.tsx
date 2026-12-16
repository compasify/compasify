import { useForm } from '@inertiajs/react';
import { Building2, CheckCircle2, Globe, Lock } from 'lucide-react';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { Label } from '@/components/ui/label';
import { Switch } from '@/components/ui/switch';
import { useTranslation } from '@/i18n';

export function GeneralSystemSettings({
    allowSelfServiceOrganizations,
    showPublicHomePage = true,
}: {
    allowSelfServiceOrganizations: boolean;
    showPublicHomePage?: boolean;
}) {
    const { t } = useTranslation();
    const form = useForm({
        allow_self_service_organizations: allowSelfServiceOrganizations,
        show_public_home_page: showPublicHomePage,
    });

    const isDirty =
        form.data.allow_self_service_organizations !== allowSelfServiceOrganizations ||
        form.data.show_public_home_page !== showPublicHomePage;

    function handleSubmit(event: React.FormEvent) {
        event.preventDefault();
        form.patch('/admin/system-settings', {
            preserveScroll: true,
            preserveState: true,
        });
    }

    return (
        <form onSubmit={handleSubmit} className="space-y-6">
            <Card>
                <CardHeader>
                    <CardTitle className="flex items-center gap-2 text-base">
                        <Building2 className="size-4 text-[var(--accent-fg)]" />
                        <span>{t('systemSettings.general.orgPolicyTitle')}</span>
                    </CardTitle>
                    <CardDescription>{t('systemSettings.general.orgPolicyDesc')}</CardDescription>
                </CardHeader>

                <CardContent className="space-y-4">
                    <div className="flex items-start justify-between gap-4 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-4">
                        <div className="space-y-1">
                            <Label
                                htmlFor="allow-self-service-organizations"
                                className="text-sm font-medium text-[var(--text-primary)]"
                            >
                                {t('orgs.allowSelfServiceOrganizations')}
                            </Label>
                            <p
                                id="self-service-organizations-help"
                                className="text-xs leading-relaxed text-[var(--text-muted)]"
                            >
                                {t('orgs.allowSelfServiceOrganizationsHelp')}
                            </p>
                        </div>
                        <Switch
                            id="allow-self-service-organizations"
                            aria-describedby="self-service-organizations-help"
                            checked={form.data.allow_self_service_organizations}
                            onCheckedChange={(checked) => form.setData('allow_self_service_organizations', checked)}
                        />
                    </div>

                    <div
                        className={`flex items-start gap-2.5 rounded-md border px-3.5 py-2.5 text-xs ${
                            form.data.allow_self_service_organizations
                                ? 'border-[var(--success-fg)]/25 bg-[var(--success-bg)] text-[var(--success-fg)]'
                                : 'border-[var(--border-default)] bg-[var(--bg-subtle)] text-[var(--text-secondary)]'
                        }`}
                    >
                        {form.data.allow_self_service_organizations ? (
                            <CheckCircle2 className="mt-0.5 size-4 shrink-0" />
                        ) : (
                            <Lock className="mt-0.5 size-4 shrink-0 text-[var(--text-muted)]" />
                        )}
                        <span>
                            {form.data.allow_self_service_organizations
                                ? t('systemSettings.general.policyEnabledNote')
                                : t('systemSettings.general.policyDisabledNote')}
                        </span>
                    </div>
                </CardContent>
            </Card>

            <Card>
                <CardHeader>
                    <CardTitle className="flex items-center gap-2 text-base">
                        <Globe className="size-4 text-[var(--accent-fg)]" />
                        <span>{t('systemSettings.general.homePageTitle')}</span>
                    </CardTitle>
                    <CardDescription>{t('systemSettings.general.homePageDesc')}</CardDescription>
                </CardHeader>

                <CardContent className="space-y-4">
                    <div className="flex items-start justify-between gap-4 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-4">
                        <div className="space-y-1">
                            <Label
                                htmlFor="show-public-home-page"
                                className="text-sm font-medium text-[var(--text-primary)]"
                            >
                                {t('systemSettings.general.homePageToggleLabel')}
                            </Label>
                            <p
                                id="show-public-home-page-help"
                                className="text-xs leading-relaxed text-[var(--text-muted)]"
                            >
                                {t('systemSettings.general.homePageToggleHelp')}
                            </p>
                        </div>
                        <Switch
                            id="show-public-home-page"
                            aria-describedby="show-public-home-page-help"
                            checked={form.data.show_public_home_page}
                            onCheckedChange={(checked) => form.setData('show_public_home_page', checked)}
                        />
                    </div>

                    <div
                        className={`flex items-start gap-2.5 rounded-md border px-3.5 py-2.5 text-xs ${
                            form.data.show_public_home_page
                                ? 'border-[var(--success-fg)]/25 bg-[var(--success-bg)] text-[var(--success-fg)]'
                                : 'border-[var(--border-default)] bg-[var(--bg-subtle)] text-[var(--text-secondary)]'
                        }`}
                    >
                        {form.data.show_public_home_page ? (
                            <CheckCircle2 className="mt-0.5 size-4 shrink-0" />
                        ) : (
                            <Lock className="mt-0.5 size-4 shrink-0 text-[var(--text-muted)]" />
                        )}
                        <span>
                            {form.data.show_public_home_page
                                ? t('systemSettings.general.homePageEnabledNote')
                                : t('systemSettings.general.homePageDisabledNote')}
                        </span>
                    </div>
                </CardContent>

                <div className="flex flex-wrap items-center justify-between gap-3 rounded-b-lg border-t border-[var(--border-subtle)] bg-[var(--bg-surface)]/60 px-5 py-3">
                    <span className="text-xs text-[var(--text-muted)]">
                        {isDirty ? t('systemSettings.actions.unsavedHint') : '\u00A0'}
                    </span>
                    <div className="flex items-center gap-2">
                        {isDirty && (
                            <Button
                                type="button"
                                size="sm"
                                variant="ghost"
                                onClick={() => {
                                    form.setData({
                                        allow_self_service_organizations: allowSelfServiceOrganizations,
                                        show_public_home_page: showPublicHomePage,
                                    });
                                }}
                                disabled={form.processing}
                            >
                                {t('systemSettings.actions.discard')}
                            </Button>
                        )}
                        <Button type="submit" size="sm" disabled={form.processing || !isDirty}>
                            {form.processing ? t('common.saving') : t('common.save')}
                        </Button>
                    </div>
                </div>
            </Card>
        </form>
    );
}
