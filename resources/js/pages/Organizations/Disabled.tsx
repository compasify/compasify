import { Head } from '@inertiajs/react';
import { Building2 } from 'lucide-react';
import {
    type OrganizationLifecycle,
    OrganizationLifecycleActions,
    OrganizationStatusBadge,
} from '@/components/organizations/OrganizationLifecycleActions';
import {
    SettingsCard,
    SettingsEmpty,
    SettingsPageHeader,
    SettingsRow,
    SettingsRows,
} from '@/components/settings/SettingsPrimitives';
import { useTranslation } from '@/i18n';
import { AppShell } from '@/layouts/AppShell';

export default function DisabledOrganizations({
    organizations,
    deletionGraceDays,
}: {
    organizations: (OrganizationLifecycle & { slug: string })[];
    deletionGraceDays: number;
}) {
    const { t } = useTranslation();
    return (
        <AppShell>
            <Head title={t('orgs.lifecycle.listTitle')} />
            <div className="mx-auto w-full max-w-3xl">
                <SettingsPageHeader
                    icon={Building2}
                    title={t('orgs.lifecycle.listTitle')}
                    subtitle={t('orgs.lifecycle.listSubtitle')}
                />
                <SettingsCard>
                    {organizations.length === 0 ? (
                        <SettingsEmpty>{t('orgs.lifecycle.listEmpty')}</SettingsEmpty>
                    ) : (
                        <SettingsRows>
                            {organizations.map((organization) => (
                                <SettingsRow
                                    key={organization.id}
                                    title={organization.name}
                                    meta={<OrganizationStatusBadge organization={organization} />}
                                    description={<span className="font-mono">/{organization.slug}</span>}
                                    actions={
                                        <OrganizationLifecycleActions
                                            organization={organization}
                                            graceDays={deletionGraceDays}
                                        />
                                    }
                                />
                            ))}
                        </SettingsRows>
                    )}
                </SettingsCard>
            </div>
        </AppShell>
    );
}
