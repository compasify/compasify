import { Head, usePage } from '@inertiajs/react';
import { ProjectTemplateGallery } from '@/components/projects/ProjectTemplateGallery';
import { useTranslation } from '@/i18n';
import { AppShell } from '@/layouts/AppShell';
import type { SharedPageProps, UserSummary } from '@/types/auth';
import type {
    NotificationSchemeDto,
    Organization,
    PermissionSchemeDto,
    ProjectCategory,
    ProjectTemplateBlueprintDto,
} from '@/types/org';

export default function ProjectsCreate({
    organization,
    schemes,
    categories = [],
    notificationSchemes = [],
    users,
    blueprints = [],
}: {
    organization: Organization;
    schemes: PermissionSchemeDto[];
    categories?: ProjectCategory[];
    notificationSchemes?: NotificationSchemeDto[];
    users: UserSummary[];
    blueprints?: ProjectTemplateBlueprintDto[];
}) {
    const { t } = useTranslation();
    const { auth, errors } = usePage<SharedPageProps>().props;
    const role = auth.activeOrganization?.role;
    const canDeleteCustomTemplate = role === 'owner' || role === 'admin';

    return (
        <AppShell>
            <Head title={t('projects.createProject')} />
            <div className="space-y-6">
                <div>
                    <h1 className="text-2xl font-bold tracking-tight">{t('projects.createProject')}</h1>
                    <p className="text-sm text-[var(--text-muted)]">
                        {organization.name} · {t('projects.keyHint')}
                    </p>
                </div>

                <ProjectTemplateGallery
                    blueprints={blueprints}
                    mode="standalone"
                    submitUrl="/projects"
                    users={users}
                    schemes={schemes}
                    categories={categories}
                    notificationSchemes={notificationSchemes}
                    canDeleteCustomTemplate={canDeleteCustomTemplate}
                    cancelHref="/projects"
                    errors={errors}
                />
            </div>
        </AppShell>
    );
}
