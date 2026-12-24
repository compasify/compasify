import { useForm } from '@inertiajs/react';
import { Building2, Globe } from 'lucide-react';
import { SettingsCard, SettingsSaveBar, SettingsToggle } from '@/components/settings/SettingsPrimitives';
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
        <form onSubmit={handleSubmit}>
            <SettingsCard>
                <SettingsToggle
                    id="allow-self-service-organizations"
                    icon={Building2}
                    label={t('orgs.allowSelfServiceOrganizations')}
                    description={t('orgs.allowSelfServiceOrganizationsHelp')}
                    checked={form.data.allow_self_service_organizations}
                    onCheckedChange={(checked) => form.setData('allow_self_service_organizations', checked)}
                    className="border-t-0"
                />
                <SettingsToggle
                    id="show-public-home-page"
                    icon={Globe}
                    label={t('systemSettings.general.homePageToggleLabel')}
                    description={t('systemSettings.general.homePageToggleHelp')}
                    checked={form.data.show_public_home_page}
                    onCheckedChange={(checked) => form.setData('show_public_home_page', checked)}
                />
                <SettingsSaveBar
                    dirty={isDirty}
                    processing={form.processing}
                    onDiscard={() =>
                        form.setData({
                            allow_self_service_organizations: allowSelfServiceOrganizations,
                            show_public_home_page: showPublicHomePage,
                        })
                    }
                />
            </SettingsCard>
        </form>
    );
}
