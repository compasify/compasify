import { Head, router, useForm } from '@inertiajs/react';
import { AlertTriangle, Blocks, Bot, FileText, Palette, Settings, Shield, Tag, Users } from 'lucide-react';
import { useEffect, useState } from 'react';
import { ProjectAvatar } from '@/components/icons/JiraIcons';
import {
    AgentsSettingsSection,
    AppearanceSettingsSection,
    DangerZoneSection,
    TemplatesSettingsSection,
} from '@/components/projects/settings/AppearanceTemplatesAgentsDangerSections';
import {
    GeneralSettingsSection,
    SchemesSettingsSection,
} from '@/components/projects/settings/GeneralAndSchemesSections';
import {
    AccessAndPermissionsSection,
    IssueTypesAndCategoriesSection,
} from '@/components/projects/settings/IssueTypesAndAccessSections';
import { ProjectIntegrationsSection } from '@/components/projects/settings/ProjectIntegrationsSection';
import type { AgentRuntimeSetting } from '@/components/settings/AgentRuntimePreference';
import { DeleteProjectDialog } from '@/components/shell/ProjectTabs';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Textarea } from '@/components/ui/textarea';
import { useTranslation } from '@/i18n';
import { ProjectLayout } from '@/layouts/ProjectLayout';
import { cn } from '@/lib/utils';
import type { UserSummary } from '@/types/auth';
import type { WorkflowSchemeDto } from '@/types/board';
import type {
    ChatConnectionDto,
    ChatProjectChannelDto,
    CiAlertReceiverDto,
    ConfluenceInstanceDto,
    ConfluenceSpaceMappingDto,
    GitLabInstanceDto,
    GitLabRepoMappingDto,
} from '@/types/enterprise-integrations';
import type { IssueTemplateDto, IssueTypeDto, PriorityDto } from '@/types/issue';
import {
    BLUEPRINT_CATEGORIES,
    type GroupDto,
    type NotificationSchemeDto,
    type PermissionSchemeDto,
    type Project,
    type ProjectCategory,
    type ProjectRole,
    type RoleAssignmentDto,
} from '@/types/org';
import type { FieldScreenSchemeDto, IssueSecuritySchemeDto } from '@/types/search';

type ProjectSettingsSection =
    | 'general'
    | 'schemes'
    | 'issues'
    | 'access'
    | 'integrations'
    | 'appearance'
    | 'templates'
    | 'agents'
    | 'danger';

const VALID_SECTIONS = new Set<ProjectSettingsSection>([
    'general',
    'schemes',
    'issues',
    'access',
    'integrations',
    'appearance',
    'templates',
    'agents',
    'danger',
]);

function getInitialSection(): ProjectSettingsSection {
    if (typeof window === 'undefined') return 'general';
    const param = new URLSearchParams(window.location.search).get('section') as ProjectSettingsSection | null;
    return param && VALID_SECTIONS.has(param) ? param : 'general';
}

export default function ProjectSettings({
    project,
    schemes,
    categories,
    notificationSchemes,
    workflowSchemes = [],
    fieldScreenSchemes = [],
    issueSecuritySchemes = [],
    issueTypes,
    roles,
    groups,
    users,
    roleAssignments,
    canAdminister,
    canManageSchemes,
    canManageAgents,
    agentRuntime,
    grantedPermissions,
    confluenceInstances = [],
    confluenceSpaceMappings = [],
    gitlabInstances = [],
    gitlabRepoMappings = [],
    chatConnections = [],
    chatProjectChannels = [],
    ciAlertReceivers = [],
    issueTemplates,
    priorities = [],
}: {
    project: Project;
    schemes: PermissionSchemeDto[];
    categories: ProjectCategory[];
    notificationSchemes: NotificationSchemeDto[];
    workflowSchemes?: WorkflowSchemeDto[];
    fieldScreenSchemes?: FieldScreenSchemeDto[];
    issueSecuritySchemes?: IssueSecuritySchemeDto[];
    issueTypes: IssueTypeDto[];
    roles: ProjectRole[];
    groups: GroupDto[];
    users: UserSummary[];
    roleAssignments: RoleAssignmentDto[];
    canAdminister: boolean;
    canManageSchemes: boolean;
    canManageAgents: boolean;
    agentRuntime?: AgentRuntimeSetting;
    grantedPermissions: string[];
    confluenceInstances?: ConfluenceInstanceDto[];
    confluenceSpaceMappings?: ConfluenceSpaceMappingDto[];
    gitlabInstances?: GitLabInstanceDto[];
    gitlabRepoMappings?: GitLabRepoMappingDto[];
    chatConnections?: ChatConnectionDto[];
    chatProjectChannels?: ChatProjectChannelDto[];
    ciAlertReceivers?: CiAlertReceiverDto[];
    issueTemplates?: IssueTemplateDto[];
    priorities?: PriorityDto[];
}) {
    const { t } = useTranslation();
    const [activeSection, setActiveSection] = useState<ProjectSettingsSection>(getInitialSection);
    const [saveTemplateOpen, setSaveTemplateOpen] = useState(false);
    const [deleteProjectOpen, setDeleteProjectOpen] = useState(false);

    useEffect(() => {
        function handlePopState() {
            setActiveSection(getInitialSection());
        }
        function handleSidebarSelect(event: Event) {
            const next = (event as CustomEvent<string>).detail as ProjectSettingsSection;
            if (VALID_SECTIONS.has(next)) {
                setActiveSection(next);
            }
        }
        window.addEventListener('popstate', handlePopState);
        window.addEventListener('compasify:project-settings-section', handleSidebarSelect);
        return () => {
            window.removeEventListener('popstate', handlePopState);
            window.removeEventListener('compasify:project-settings-section', handleSidebarSelect);
        };
    }, []);

    function selectSection(section: ProjectSettingsSection) {
        setActiveSection(section);
        if (typeof window !== 'undefined') {
            const url = new URL(window.location.href);
            url.searchParams.set('section', section);
            window.history.replaceState(window.history.state, '', url.toString());
            window.dispatchEvent(new CustomEvent('compasify:project-settings-section', { detail: section }));
        }
    }

    const templateForm = useForm({
        name: t('ui.projectTemplateDefault', { name: project.name }),
        description: project.description ?? '',
        category: 'custom',
    });

    const submitSaveTemplate = (e: React.FormEvent) => {
        e.preventDefault();
        templateForm.post(`/projects/${project.id}/templates`, {
            preserveScroll: true,
            onSuccess: () => setSaveTemplateOpen(false),
        });
    };

    const toggleArchive = () => {
        if (project.archived_at) {
            router.delete(`/projects/${project.id}/archive`, { preserveScroll: true });
        } else {
            router.post(`/projects/${project.id}/archive`, {}, { preserveScroll: true });
        }
    };

    const sectionNav: {
        id: ProjectSettingsSection;
        label: string;
        icon: typeof Settings;
    }[] = [
        { id: 'general', label: t('projects.settingsNav.general'), icon: Settings },
        { id: 'schemes', label: t('projects.settingsNav.schemes'), icon: Shield },
        { id: 'issues', label: t('projects.settingsNav.issues'), icon: Tag },
        { id: 'access', label: t('projects.settingsNav.access'), icon: Users },
        { id: 'integrations', label: t('projects.settingsNav.integrations'), icon: Blocks },
        { id: 'appearance', label: t('projects.settingsNav.appearance'), icon: Palette },
        { id: 'templates', label: t('projects.settingsNav.templates'), icon: FileText },
        { id: 'agents', label: t('projects.settingsNav.agents'), icon: Bot },
        { id: 'danger', label: t('projects.settingsNav.danger'), icon: AlertTriangle },
    ];

    const sectionMeta: Record<ProjectSettingsSection, { title: string; subtitle: string }> = {
        general: {
            title: t('projects.settingsHeaders.generalTitle'),
            subtitle: t('projects.settingsHeaders.generalSubtitle'),
        },
        schemes: {
            title: t('projects.settingsHeaders.schemesTitle'),
            subtitle: t('projects.settingsHeaders.schemesSubtitle'),
        },
        issues: {
            title: t('projects.settingsHeaders.issuesTitle'),
            subtitle: t('projects.settingsHeaders.issuesSubtitle'),
        },
        access: {
            title: t('projects.settingsHeaders.accessTitle'),
            subtitle: t('projects.settingsHeaders.accessSubtitle'),
        },
        integrations: {
            title: t('projects.settingsHeaders.integrationsTitle'),
            subtitle: t('projects.settingsHeaders.integrationsSubtitle'),
        },
        appearance: {
            title: t('projects.settingsHeaders.appearanceTitle'),
            subtitle: t('projects.settingsHeaders.appearanceSubtitle'),
        },
        templates: {
            title: t('projects.settingsHeaders.templatesTitle'),
            subtitle: t('projects.settingsHeaders.templatesSubtitle'),
        },
        agents: {
            title: t('projects.settingsHeaders.agentsTitle'),
            subtitle: t('projects.settingsHeaders.agentsSubtitle'),
        },
        danger: {
            title: t('projects.settingsHeaders.dangerTitle'),
            subtitle: t('projects.settingsHeaders.dangerSubtitle'),
        },
    };

    const currentMeta = sectionMeta[activeSection];

    return (
        <ProjectLayout project={project}>
            <Head title={`${project.key} · ${currentMeta.title}`} />

            <div className="mx-auto max-w-5xl space-y-6">
                {/* Mobile section switcher */}
                <div className="flex items-center gap-1.5 overflow-x-auto pb-1 md:hidden">
                    {sectionNav.map((item) => {
                        const Icon = item.icon;
                        const active = item.id === activeSection;
                        return (
                            <button
                                key={item.id}
                                type="button"
                                onClick={() => selectSection(item.id)}
                                className={cn(
                                    'inline-flex shrink-0 cursor-pointer items-center gap-1.5 rounded-md px-2.5 py-1.5 text-xs font-medium transition-colors',
                                    active
                                        ? 'bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                        : 'border border-[var(--border-default)] bg-[var(--bg-surface)] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]',
                                )}
                            >
                                <Icon className="size-3.5 shrink-0" />
                                <span>{item.label}</span>
                            </button>
                        );
                    })}
                </div>

                {/* Clean enterprise section header */}
                <header className="flex flex-wrap items-center justify-between gap-4 border-b border-[var(--border-subtle)] pb-5">
                    <div className="flex min-w-0 items-center gap-3.5">
                        <ProjectAvatar
                            projectId={project.id}
                            projectKey={project.key}
                            name={project.name}
                            color={project.avatar_color}
                            avatarUrl={project.avatar_url}
                            avatarPath={project.avatar_path}
                            size="lg"
                        />
                        <div className="min-w-0">
                            <div className="flex flex-wrap items-center gap-2">
                                <h1 className="truncate text-xl font-semibold tracking-tight text-[var(--text-primary)]">
                                    {currentMeta.title}
                                </h1>
                                <Badge variant="outline" className="font-mono text-[11px]">
                                    {project.key}
                                </Badge>
                                {project.archived_at && <Badge variant="warning">{t('projects.archivedBadge')}</Badge>}
                            </div>
                            <p className="mt-0.5 text-sm text-[var(--text-muted)]">{currentMeta.subtitle}</p>
                        </div>
                    </div>
                </header>

                {activeSection === 'general' && (
                    <GeneralSettingsSection
                        project={project}
                        users={users}
                        categories={categories}
                        canAdminister={canAdminister}
                    />
                )}

                {activeSection === 'schemes' && (
                    <SchemesSettingsSection
                        project={project}
                        schemes={schemes}
                        notificationSchemes={notificationSchemes}
                        workflowSchemes={workflowSchemes}
                        fieldScreenSchemes={fieldScreenSchemes}
                        issueSecuritySchemes={issueSecuritySchemes}
                        canManageSchemes={canManageSchemes}
                    />
                )}

                {activeSection === 'issues' && (
                    <IssueTypesAndCategoriesSection
                        project={project}
                        categories={categories}
                        issueTypes={issueTypes}
                        canAdminister={canAdminister}
                    />
                )}

                {activeSection === 'access' && (
                    <AccessAndPermissionsSection
                        project={project}
                        roles={roles}
                        groups={groups}
                        users={users}
                        roleAssignments={roleAssignments}
                        grantedPermissions={grantedPermissions}
                        canAdminister={canAdminister}
                    />
                )}

                {activeSection === 'integrations' && (
                    <ProjectIntegrationsSection
                        project={project}
                        canAdminister={canAdminister}
                        confluenceInstances={confluenceInstances}
                        confluenceSpaceMappings={confluenceSpaceMappings}
                        gitlabInstances={gitlabInstances}
                        gitlabRepoMappings={gitlabRepoMappings}
                        chatConnections={chatConnections}
                        chatProjectChannels={chatProjectChannels}
                        ciAlertReceivers={ciAlertReceivers}
                    />
                )}

                {activeSection === 'appearance' && (
                    <AppearanceSettingsSection project={project} canAdminister={canAdminister} />
                )}

                {activeSection === 'templates' && (
                    <TemplatesSettingsSection
                        project={project}
                        issueTemplates={issueTemplates}
                        issueTypes={issueTypes}
                        priorities={priorities}
                        canAdminister={canAdminister}
                        onOpenSaveTemplate={() => setSaveTemplateOpen(true)}
                    />
                )}

                {activeSection === 'agents' && (
                    <AgentsSettingsSection
                        project={project}
                        agentRuntime={agentRuntime}
                        canAdminister={canAdminister}
                        canManageAgents={canManageAgents}
                    />
                )}

                {activeSection === 'danger' && (
                    <DangerZoneSection
                        project={project}
                        canAdminister={canAdminister}
                        onToggleArchive={toggleArchive}
                        onOpenDelete={() => setDeleteProjectOpen(true)}
                    />
                )}
            </div>

            <DeleteProjectDialog project={project} open={deleteProjectOpen} onOpenChange={setDeleteProjectOpen} />

            <Dialog open={saveTemplateOpen} onOpenChange={setSaveTemplateOpen}>
                <DialogContent data-testid="save-template-dialog">
                    <DialogHeader>
                        <DialogTitle>{t('templates.saveTemplateTitle')}</DialogTitle>
                        <DialogDescription>{t('templates.saveTemplateSubtitle')}</DialogDescription>
                    </DialogHeader>
                    <form onSubmit={submitSaveTemplate} className="space-y-4">
                        <div className="space-y-1.5">
                            <Label htmlFor="tpl-name">{t('templates.templateNameLabel')}</Label>
                            <Input
                                id="tpl-name"
                                data-testid="save-template-name-input"
                                value={templateForm.data.name}
                                onChange={(e) => templateForm.setData('name', e.target.value)}
                                required
                            />
                            {templateForm.errors.name && (
                                <p className="text-xs text-[var(--danger-fg)]">{templateForm.errors.name}</p>
                            )}
                        </div>
                        <div className="space-y-1.5">
                            <Label htmlFor="tpl-cat">{t('templates.templateCategoryLabel')}</Label>
                            <Select
                                value={templateForm.data.category}
                                onValueChange={(v) => templateForm.setData('category', v)}
                            >
                                <SelectTrigger id="tpl-cat">
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    {BLUEPRINT_CATEGORIES.map((category) => (
                                        <SelectItem key={category} value={category}>
                                            {t(`templates.categories.${category}`)}
                                        </SelectItem>
                                    ))}
                                </SelectContent>
                            </Select>
                        </div>
                        <div className="space-y-1.5">
                            <Label htmlFor="tpl-desc">{t('templates.templateDescLabel')}</Label>
                            <Textarea
                                id="tpl-desc"
                                value={templateForm.data.description}
                                onChange={(e) => templateForm.setData('description', e.target.value)}
                                rows={3}
                            />
                        </div>
                        <div className="flex justify-end gap-2 pt-2">
                            <Button type="button" variant="ghost" onClick={() => setSaveTemplateOpen(false)}>
                                {t('common.cancel')}
                            </Button>
                            <Button type="submit" disabled={templateForm.processing} data-testid="save-template-submit">
                                {templateForm.processing ? t('common.saving') : t('common.save')}
                            </Button>
                        </div>
                    </form>
                </DialogContent>
            </Dialog>
        </ProjectLayout>
    );
}
