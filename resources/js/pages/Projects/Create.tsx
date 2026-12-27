import { Head, Link, usePage } from '@inertiajs/react';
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
    canManageSchemes,
    categories = [],
    notificationSchemes = [],
    users,
    blueprints = [],
}: {
    organization: Organization;
    schemes: PermissionSchemeDto[];
    canManageSchemes: boolean;
    categories?: ProjectCategory[];
    notificationSchemes?: NotificationSchemeDto[];
    users: UserSummary[];
    blueprints?: ProjectTemplateBlueprintDto[];
}) {
    const { t } = useTranslation();
    const { props, url } = usePage<SharedPageProps>();
    const { auth, errors } = props;
    const wanted = new URLSearchParams(url.split('?')[1]).get('blueprint');
    const role = auth.activeOrganization?.role;
    const canDeleteCustomTemplate = role === 'owner' || role === 'admin';

    return (
        <AppShell>
            <Head title={t('projects.createProject')} />
            <div className="space-y-6">
                <div className="space-y-1">
                    <nav aria-label={t('common.breadcrumb')} className="text-sm text-[var(--text-muted)]">
                        <Link href="/projects" className="hover:text-[var(--text-primary)] hover:underline">
                            {t('nav.projects')}
                        </Link>
                        <span className="mx-1.5">/</span>
                        <span>{organization.name}</span>
                    </nav>
                    <h1 className="text-2xl font-semibold tracking-tight text-[var(--text-primary)]">
                        {t('projects.createProject')}
                    </h1>
                    <p className="text-sm text-[var(--text-secondary)]">{t('templates.createSubtitle')}</p>
                </div>

                <ProjectTemplateGallery
                    blueprints={blueprints}
                    initialBlueprint={blueprints.find((blueprint) => blueprint.key === wanted)}
                    mode="standalone"
                    submitUrl="/projects"
                    users={users}
                    schemes={schemes}
                    canManageSchemes={canManageSchemes}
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
