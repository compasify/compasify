import { Head, router, useForm } from '@inertiajs/react';
import { Archive, ArchiveRestore, MoreHorizontal, Trash2 } from 'lucide-react';
import { useEffect, useState } from 'react';
import {
    AgentsSettingsSection,
    AppearanceSettingsSection,
    DangerZoneSection,
    TemplatesSettingsSection,
} from '@/components/projects/settings/AppearanceTemplatesAgentsDangerSections';
import { ApprovalFlowSection } from '@/components/projects/settings/ApprovalFlowSection';
import {
    AppsSettingsSection,
    AutomationSettingsSection,
} from '@/components/projects/settings/AutomationAndAppsSections';
import {
    CustomFiltersSection,
    FeaturesSettingsSection,
} from '@/components/projects/settings/FeaturesAndFiltersSections';
import {
    GeneralSettingsSection,
    SchemesSettingsSection,
} from '@/components/projects/settings/GeneralAndSchemesSections';
import {
    AccessAndPermissionsSection,
    IssueTypesAndCategoriesSection,
} from '@/components/projects/settings/IssueTypesAndAccessSections';
import {
    EmailAuditSection,
    FieldsSettingsSection,
    NotificationsSettingsSection,
} from '@/components/projects/settings/NotificationsAndFieldsSections';
import { ProjectIntegrationsSection } from '@/components/projects/settings/ProjectIntegrationsSection';
import type { AgentRuntimeSetting } from '@/components/settings/AgentRuntimePreference';
import { DeleteProjectDialog } from '@/components/shell/ProjectTabs';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Textarea } from '@/components/ui/textarea';
import { useTranslation } from '@/i18n';
import {
    ProjectSettingsLayout,
    type ProjectSettingsSection,
    VALID_PROJECT_SETTINGS_SECTIONS,
} from '@/layouts/ProjectSettingsLayout';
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
    type ProjectAccessRequestDto,
    type ProjectAutomationRuleSummaryDto,
    type ProjectAutomationRunSummaryDto,
    type ProjectCategory,
    type ProjectCustomFieldDto,
    type ProjectCustomFilterDto,
    type ProjectDevIntegrationDto,
    type ProjectEmailAuditLogDto,
    type ProjectGovernanceBundleDto,
    type ProjectInstalledAppDto,
    type ProjectRole,
    type ProjectWorkflowSummaryDto,
    type RoleAssignmentDto,
} from '@/types/org';
import type { FieldScreenSchemeDto, IssueSecuritySchemeDto } from '@/types/search';

function getInitialSection(): ProjectSettingsSection {
    if (typeof window === 'undefined') return 'general';
    const param = new URLSearchParams(window.location.search).get('section') as ProjectSettingsSection | null;
    return param && VALID_PROJECT_SETTINGS_SECTIONS.has(param) ? param : 'general';
}

function getInitialWorkTypeId(): number | null {
    if (typeof window === 'undefined') return null;
    const raw = new URLSearchParams(window.location.search).get('work_type');
    if (!raw) return null;
    const parsed = Number(raw);
    return Number.isSafeInteger(parsed) && parsed > 0 ? parsed : null;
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
    emailAuditLogs = [],
    projectInboundEmail = null,
    accessRequests = [],
    customFields = [],
    customFilters = [],
    governanceBundles = [],
    automationRules = [],
    automationRecentRuns = [],
    workflows = [],
    installedApps = [],
    devIntegrations = [],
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
    emailAuditLogs?: ProjectEmailAuditLogDto[];
    projectInboundEmail?: string | null;
    accessRequests?: ProjectAccessRequestDto[];
    customFields?: ProjectCustomFieldDto[];
    customFilters?: ProjectCustomFilterDto[];
    governanceBundles?: ProjectGovernanceBundleDto[];
    automationRules?: ProjectAutomationRuleSummaryDto[];
    automationRecentRuns?: ProjectAutomationRunSummaryDto[];
    workflows?: ProjectWorkflowSummaryDto[];
    installedApps?: ProjectInstalledAppDto[];
    devIntegrations?: ProjectDevIntegrationDto[];
}) {
    const { t } = useTranslation();
    const [activeSection, setActiveSection] = useState<ProjectSettingsSection>(getInitialSection);
    const [selectedWorkTypeId, setSelectedWorkTypeId] = useState<number | null>(getInitialWorkTypeId);
    const [addWorkTypeOpen, setAddWorkTypeOpen] = useState(false);
    const [saveTemplateOpen, setSaveTemplateOpen] = useState(false);
    const [deleteProjectOpen, setDeleteProjectOpen] = useState(false);

    useEffect(() => {
        function handlePopState() {
            setActiveSection(getInitialSection());
            setSelectedWorkTypeId(getInitialWorkTypeId());
        }
        window.addEventListener('popstate', handlePopState);
        return () => window.removeEventListener('popstate', handlePopState);
    }, []);

    function selectWorkType(id: number | null) {
        setSelectedWorkTypeId(id);
        if (typeof window !== 'undefined') {
            const url = new URL(window.location.href);
            if (id) url.searchParams.set('work_type', String(id));
            else url.searchParams.delete('work_type');
            window.history.replaceState(window.history.state, '', url.toString());
        }
    }

    function selectSection(section: ProjectSettingsSection) {
        setActiveSection(section);
        if (section !== 'issues') {
            setSelectedWorkTypeId(null);
        }
        if (typeof window !== 'undefined') {
            const url = new URL(window.location.href);
            url.searchParams.set('section', section);
            if (section !== 'issues') url.searchParams.delete('work_type');
            window.history.replaceState(window.history.state, '', url.toString());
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

    const sectionMeta: Record<ProjectSettingsSection, { title: string; subtitle: string }> = {
        general: {
            title: t('projects.settingsHeaders.generalTitle'),
            subtitle: t('projects.settingsHeaders.generalSubtitle'),
        },
        access: {
            title: t('projects.settingsHeaders.accessTitle'),
            subtitle: t('projects.settingsHeaders.accessSubtitle'),
        },
        features: {
            title: t('projects.settingsHeaders.featuresTitle'),
            subtitle: t('projects.settingsHeaders.featuresSubtitle'),
        },
        notifications: {
            title: t('projects.settingsHeaders.notificationsTitle'),
            subtitle: t('projects.settingsHeaders.notificationsSubtitle'),
        },
        'email-audit': {
            title: t('projects.settingsHeaders.emailAuditTitle'),
            subtitle: t('projects.settingsHeaders.emailAuditSubtitle'),
        },
        issues: {
            title: t('projects.settingsHeaders.issuesTitle'),
            subtitle: t('projects.settingsHeaders.issuesSubtitle'),
        },
        fields: {
            title: t('projects.settingsHeaders.fieldsTitle'),
            subtitle: t('projects.settingsHeaders.fieldsSubtitle'),
        },
        'custom-filters': {
            title: t('projects.settingsHeaders.customFiltersTitle'),
            subtitle: t('projects.settingsHeaders.customFiltersSubtitle'),
        },
        automation: {
            title: t('projects.settingsHeaders.automationTitle'),
            subtitle: t('projects.settingsHeaders.automationSubtitle'),
        },
        schemes: {
            title: t('projects.settingsHeaders.schemesTitle'),
            subtitle: t('projects.settingsHeaders.schemesSubtitle'),
        },
        approvals: {
            title: t('projects.settingsHeaders.approvalsTitle'),
            subtitle: t('projects.settingsHeaders.approvalsSubtitle'),
        },
        integrations: {
            title: t('projects.settingsHeaders.integrationsTitle'),
            subtitle: t('projects.settingsHeaders.integrationsSubtitle'),
        },
        apps: {
            title: t('projects.settingsHeaders.appsTitle'),
            subtitle: t('projects.settingsHeaders.appsSubtitle'),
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
    const pendingRequestsCount = accessRequests.filter((r) => r.status === 'pending').length;
    const emailAuditIssuesCount = emailAuditLogs.filter(
        (l) => l.status === 'actionable' || l.status === 'bounced' || l.status === 'blocked',
    ).length;

    const detailsHeaderActions =
        activeSection === 'general' && canAdminister ? (
            <DropdownMenu>
                <DropdownMenuTrigger asChild>
                    <Button
                        type="button"
                        variant="outline"
                        size="icon"
                        aria-label={t('common.moreOptions')}
                        data-testid="details-more-options-btn"
                    >
                        <MoreHorizontal className="size-4" />
                    </Button>
                </DropdownMenuTrigger>
                <DropdownMenuContent align="end">
                    <DropdownMenuItem onClick={toggleArchive} className="gap-2">
                        {project.archived_at ? (
                            <>
                                <ArchiveRestore className="size-3.5" />
                                <span>{t('projects.restoreProject')}</span>
                            </>
                        ) : (
                            <>
                                <Archive className="size-3.5" />
                                <span>{t('projects.archiveProject')}</span>
                            </>
                        )}
                    </DropdownMenuItem>
                    <DropdownMenuItem
                        onClick={() => setDeleteProjectOpen(true)}
                        className="gap-2 text-[var(--danger-fg)]"
                    >
                        <Trash2 className="size-3.5" />
                        <span>{t('projects.deleteDialog.submit')}</span>
                    </DropdownMenuItem>
                </DropdownMenuContent>
            </DropdownMenu>
        ) : undefined;

    return (
        <ProjectSettingsLayout
            project={project}
            activeSection={activeSection}
            onSelectSection={selectSection}
            issueTypes={issueTypes}
            selectedWorkTypeId={selectedWorkTypeId}
            onSelectWorkType={(id) => setSelectedWorkTypeId(id)}
            onOpenAddWorkType={() => setAddWorkTypeOpen(true)}
            pendingAccessRequestsCount={pendingRequestsCount}
            emailAuditIssuesCount={emailAuditIssuesCount}
            policiesCount={governanceBundles.length}
            canAdminister={canAdminister}
            title={currentMeta.title}
            subtitle={currentMeta.subtitle}
            headerActions={detailsHeaderActions}
        >
            <Head title={`${project.key} · ${currentMeta.title}`} />

            {activeSection === 'general' && (
                <GeneralSettingsSection
                    project={project}
                    users={users}
                    categories={categories}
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
                    accessRequests={accessRequests}
                    grantedPermissions={grantedPermissions}
                    canAdminister={canAdminister}
                />
            )}

            {activeSection === 'features' && (
                <FeaturesSettingsSection project={project} canAdminister={canAdminister} />
            )}

            {activeSection === 'notifications' && (
                <NotificationsSettingsSection
                    project={project}
                    notificationSchemes={notificationSchemes}
                    roles={roles}
                    groups={groups}
                    projectInboundEmail={projectInboundEmail}
                    canManageSchemes={canManageSchemes}
                    onGoToApps={() => selectSection('apps')}
                />
            )}

            {activeSection === 'email-audit' && <EmailAuditSection logs={emailAuditLogs} />}

            {activeSection === 'issues' && (
                <IssueTypesAndCategoriesSection
                    project={project}
                    categories={categories}
                    issueTypes={issueTypes}
                    roles={roles}
                    customFields={customFields}
                    workflows={workflows}
                    selectedWorkTypeId={selectedWorkTypeId}
                    onSelectWorkType={selectWorkType}
                    addModalOpen={addWorkTypeOpen}
                    onAddModalOpenChange={setAddWorkTypeOpen}
                    canAdminister={canAdminister}
                />
            )}

            {activeSection === 'fields' && (
                <FieldsSettingsSection
                    project={project}
                    customFields={customFields}
                    canAdminister={canAdminister}
                    canManageSchemes={canManageSchemes}
                    onConfigureLayouts={() => {
                        selectSection('issues');
                        if (issueTypes[0]) selectWorkType(issueTypes[0].id);
                    }}
                />
            )}

            {activeSection === 'custom-filters' && (
                <CustomFiltersSection project={project} customFilters={customFilters} canAdminister={canAdminister} />
            )}

            {activeSection === 'automation' && (
                <AutomationSettingsSection
                    project={project}
                    rules={automationRules}
                    recentRuns={automationRecentRuns}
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
                    governanceBundles={governanceBundles}
                    canManageSchemes={canManageSchemes}
                />
            )}

            {activeSection === 'approvals' && (
                <ApprovalFlowSection projectId={project.id} canAdminister={canAdminister} />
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
                    devIntegrations={devIntegrations}
                />
            )}

            {activeSection === 'apps' && (
                <AppsSettingsSection
                    project={project}
                    installedApps={installedApps}
                    chatConnections={chatConnections}
                    chatProjectChannels={chatProjectChannels}
                    canAdminister={canAdminister}
                    onGoToIntegrations={() => selectSection('integrations')}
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
        </ProjectSettingsLayout>
    );
}
