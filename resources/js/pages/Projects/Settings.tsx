import { Head, Link, router, useForm } from '@inertiajs/react';
import {
    Activity,
    Archive,
    ArchiveRestore,
    BookmarkPlus,
    BookOpen,
    Check,
    GitBranch,
    MessageSquare,
    Palette,
    Plus,
    Shield,
    Tag,
    Trash2,
    UserPlus,
    Webhook,
} from 'lucide-react';
import { useState } from 'react';
import { toast } from 'sonner';
import { IssueTypeIcon, ProjectAvatar } from '@/components/icons/JiraIcons';
import { ProjectIssueTemplatesPanel } from '@/components/issues/IssueTemplateSelector';
import { AgentRuntimePreference, type AgentRuntimeSetting } from '@/components/settings/AgentRuntimePreference';
import { DeleteProjectDialog } from '@/components/shell/ProjectTabs';
import { isValidHexColor, PROJECT_BACKGROUND_PRESETS } from '@/components/shell/projectViews';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Switch } from '@/components/ui/switch';
import { Textarea } from '@/components/ui/textarea';
import { useTranslation } from '@/i18n';
import { ProjectLayout } from '@/layouts/ProjectLayout';
import type { UserSummary } from '@/types/auth';
import type { WorkflowSchemeDto } from '@/types/board';
import type { IssueTemplateDto, IssueTypeDto, PriorityDto } from '@/types/issue';
import type { FieldScreenSchemeDto, IssueSecuritySchemeDto } from '@/types/search';
import type {
    ChatConnectionDto,
    ChatProjectChannelDto,
    CiAlertReceiverDto,
    ConfluenceInstanceDto,
    ConfluenceSpaceMappingDto,
    GitLabInstanceDto,
    GitLabRepoMappingDto,
} from '@/types/enterprise-integrations';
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

    const settingsForm = useForm({
        name: project.name,
        description: project.description ?? '',
        lead_id: project.lead_id ? String(project.lead_id) : '__none__',
        default_assignee: project.default_assignee,
        permission_scheme_id: String(project.permission_scheme_id),
        category_id: project.category_id ? String(project.category_id) : 'none',
        notification_scheme_id: project.notification_scheme_id ? String(project.notification_scheme_id) : 'none',
        workflow_scheme_id: project.workflow_scheme_id ? String(project.workflow_scheme_id) : 'none',
        field_screen_scheme_id: project.field_screen_scheme_id ? String(project.field_screen_scheme_id) : 'none',
        issue_security_scheme_id: project.issue_security_scheme_id ? String(project.issue_security_scheme_id) : 'none',
    });

    const roleForm = useForm({
        project_role_id: roles[0]?.id ? String(roles[0].id) : '',
        subject_type: 'user' as 'user' | 'group',
        subject_id: users[0]?.id ? String(users[0].id) : '',
    });

    const [catName, setCatName] = useState('');
    const [typeName, setTypeName] = useState('');
    const [typeLevel, setTypeLevel] = useState('1');
    const [saveTemplateOpen, setSaveTemplateOpen] = useState(false);
    const [deleteProjectOpen, setDeleteProjectOpen] = useState(false);
    const [customBgHex, setCustomBgHex] = useState(
        project.background && project.background.startsWith('#') ? project.background : '#0C66E4',
    );
    const [savingBg, setSavingBg] = useState(false);

    // Project Enterprise Integration States
    const [confInstanceId, setConfInstanceId] = useState(
        confluenceInstances[0]?.id ? String(confluenceInstances[0].id) : '',
    );
    const [confSpaceKey, setConfSpaceKey] = useState('');
    const [confSpaceName, setConfSpaceName] = useState('');

    const [glInstanceId, setGlInstanceId] = useState(gitlabInstances[0]?.id ? String(gitlabInstances[0].id) : '');
    const [glProjectId, setGlProjectId] = useState('');
    const [glRepoPath, setGlRepoPath] = useState('');
    const [glDefaultBranch, setGlDefaultBranch] = useState('main');
    const [glWebUrl, setGlWebUrl] = useState('');
    const [glSmartCommits, setGlSmartCommits] = useState(true);
    const [glBidirectional, setGlBidirectional] = useState(false);

    const [chatConnId, setChatConnId] = useState(chatConnections[0]?.id ? String(chatConnections[0].id) : '');
    const [chatChannelId, setChatChannelId] = useState('');
    const [chatChannelName, setChatChannelName] = useState('');

    const [recKind, setRecKind] = useState<'ci' | 'alert'>('alert');
    const [recProvider, setRecProvider] = useState('sentry');
    const [recName, setRecName] = useState('');

    const showInertiaError = (errors: Record<string, string | undefined>) => {
        const first = Object.values(errors)[0];
        toast.error(typeof first === 'string' ? first : t('errors.serverErrorTitle'));
    };

    const addConfluenceMapping = (e: React.FormEvent) => {
        e.preventDefault();
        if (!confInstanceId || !confSpaceKey.trim()) return;
        router.post(
            `/projects/${project.id}/confluence/space-mappings`,
            {
                confluence_instance_id: Number(confInstanceId),
                space_key: confSpaceKey.trim(),
                space_name: confSpaceName.trim() || null,
                auto_link_enabled: true,
            },
            {
                preserveScroll: true,
                onSuccess: () => {
                    setConfSpaceKey('');
                    setConfSpaceName('');
                },
                onError: showInertiaError,
            },
        );
    };

    const addGitLabMapping = (e: React.FormEvent) => {
        e.preventDefault();
        if (!glInstanceId || !glRepoPath.trim()) return;
        router.post(
            `/projects/${project.id}/gitlab/repo-mappings`,
            {
                gitlab_instance_id: Number(glInstanceId),
                gitlab_project_id: glProjectId.trim() || glRepoPath.trim(),
                path_with_namespace: glRepoPath.trim(),
                default_branch: glDefaultBranch.trim() || 'main',
                web_url: glWebUrl.trim() || '',
                smart_commits_enabled: glSmartCommits,
                bidirectional_issue_sync: glBidirectional,
            },
            {
                preserveScroll: true,
                onSuccess: () => {
                    setGlProjectId('');
                    setGlRepoPath('');
                    setGlWebUrl('');
                },
                onError: showInertiaError,
            },
        );
    };

    const addChatChannel = (e: React.FormEvent) => {
        e.preventDefault();
        if (!chatConnId || !chatChannelId.trim()) return;
        router.post(
            `/projects/${project.id}/chat-channels`,
            {
                chat_connection_id: Number(chatConnId),
                channel_id: chatChannelId.trim(),
                channel_name: chatChannelName.trim() || chatChannelId.trim(),
                notify_events: ['issue_created', 'issue_transitioned', 'issue_commented', 'alert_fired'],
                is_active: true,
            },
            {
                preserveScroll: true,
                onSuccess: () => {
                    setChatChannelId('');
                    setChatChannelName('');
                },
                onError: showInertiaError,
            },
        );
    };

    const addProjectReceiver = (e: React.FormEvent) => {
        e.preventDefault();
        if (!recName.trim()) return;
        router.post(
            `/projects/${project.id}/ci-alert-receivers`,
            {
                kind: recKind,
                provider: recProvider,
                name: recName.trim(),
                is_active: true,
            },
            {
                preserveScroll: true,
                onSuccess: () => setRecName(''),
                onError: showInertiaError,
            },
        );
    };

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

    const submitSettings = (e: React.FormEvent) => {
        e.preventDefault();
        settingsForm.transform((data) => ({
            ...data,
            lead_id: data.lead_id && data.lead_id !== '__none__' ? Number(data.lead_id) : null,
            permission_scheme_id: Number(data.permission_scheme_id),
            category_id: data.category_id !== 'none' ? Number(data.category_id) : null,
            notification_scheme_id: data.notification_scheme_id !== 'none' ? Number(data.notification_scheme_id) : null,
            workflow_scheme_id: data.workflow_scheme_id !== 'none' ? Number(data.workflow_scheme_id) : null,
            field_screen_scheme_id: data.field_screen_scheme_id !== 'none' ? Number(data.field_screen_scheme_id) : null,
            issue_security_scheme_id:
                data.issue_security_scheme_id !== 'none' ? Number(data.issue_security_scheme_id) : null,
        }));
        settingsForm.patch(`/projects/${project.id}/settings`);
    };

    const scopedIssueTypeIds = project.issue_type_ids?.length ? project.issue_type_ids : null;
    const projectUsesType = (id: number) => !scopedIssueTypeIds || scopedIssueTypeIds.includes(id);
    const toggleProjectIssueType = (id: number) => {
        const current = scopedIssueTypeIds ?? issueTypes.map((it) => it.id);
        const next = current.includes(id) ? current.filter((x) => x !== id) : [...current, id];
        router.patch(
            `/projects/${project.id}/settings`,
            { issue_type_ids: next },
            {
                preserveScroll: true,
                onError: (errors) => {
                    const first = Object.values(errors)[0];
                    if (typeof first === 'string') toast.error(first);
                },
            },
        );
    };

    const submitRole = (e: React.FormEvent) => {
        e.preventDefault();
        if (!roleForm.data.project_role_id || !roleForm.data.subject_id) return;
        router.post(`/projects/${project.id}/roles`, {
            project_role_id: Number(roleForm.data.project_role_id),
            subject_type: roleForm.data.subject_type,
            subject_id: Number(roleForm.data.subject_id),
        });
    };

    const toggleArchive = () => {
        if (project.archived_at) {
            router.delete(`/projects/${project.id}/archive`, { preserveScroll: true });
        } else {
            router.post(`/projects/${project.id}/archive`, {}, { preserveScroll: true });
        }
    };

    const applyBackground = (background: string | null) => {
        if (!canAdminister || savingBg) return;
        setSavingBg(true);
        router.patch(
            `/projects/${project.id}/settings`,
            { background },
            {
                preserveScroll: true,
                onSuccess: () => toast.success(t('projects.background.saved')),
                onError: showInertiaError,
                onFinish: () => setSavingBg(false),
            },
        );
    };

    const submitCustomBackground = (e: React.FormEvent) => {
        e.preventDefault();
        if (!isValidHexColor(customBgHex)) {
            toast.error(t('projects.background.invalidHex'));
            return;
        }
        applyBackground(customBgHex.trim());
    };

    const addCategory = (e: React.FormEvent) => {
        e.preventDefault();
        if (!catName.trim()) return;
        router.post(
            '/organizations/project-categories',
            { name: catName.trim() },
            { preserveScroll: true, onSuccess: () => setCatName('') },
        );
    };

    const addIssueType = (e: React.FormEvent) => {
        e.preventDefault();
        if (!typeName.trim()) return;
        const level = Number(typeLevel);
        router.post(
            '/organizations/issue-types',
            {
                name: typeName.trim(),
                hierarchy_level: level,
                is_subtask: level === 0,
            },
            { preserveScroll: true, onSuccess: () => setTypeName('') },
        );
    };

    return (
        <ProjectLayout project={project}>
            <Head title={`${project.key} · ${t('projects.settingsTitle')}`} />
            <div className="space-y-6">
                <div className="flex flex-wrap items-center justify-between gap-3">
                    <div className="flex items-center gap-3">
                        <ProjectAvatar
                            projectId={project.id}
                            projectKey={project.key}
                            name={project.name}
                            color={project.avatar_color}
                            avatarUrl={project.avatar_url}
                            avatarPath={project.avatar_path}
                            size="lg"
                        />
                        <div>
                            <div className="flex items-center gap-2">
                                <h1 className="text-2xl font-bold tracking-tight">{t('projects.settingsTitle')}</h1>
                                {project.archived_at && <Badge variant="warning">{t('projects.archivedBadge')}</Badge>}
                            </div>
                            <p className="text-sm text-[var(--text-muted)]">
                                {project.name} ({project.key})
                            </p>
                        </div>
                    </div>
                    {canAdminister && (
                        <div className="flex flex-wrap items-center gap-2">
                            {agentRuntime?.available && (
                                <Button variant="outline" size="sm" asChild>
                                    <Link href={`/projects/${project.id}/agent-runs`}>{t('agentConsole.title')}</Link>
                                </Button>
                            )}
                            {canManageAgents && (
                                <Button variant="outline" size="sm" asChild>
                                    <Link href={`/projects/${project.id}/agents`}>{t('projects.agents.title')}</Link>
                                </Button>
                            )}
                            <Button
                                type="button"
                                variant="outline"
                                size="sm"
                                onClick={() => setSaveTemplateOpen(true)}
                                data-testid="save-as-template-btn"
                                className="gap-1.5"
                            >
                                <BookmarkPlus className="h-4 w-4" />
                                <span>{t('templates.saveAsTemplate')}</span>
                            </Button>
                            <Button
                                type="button"
                                variant={project.archived_at ? 'outline' : 'secondary'}
                                size="sm"
                                onClick={toggleArchive}
                                data-testid="archive-project-btn"
                                className="gap-1.5"
                            >
                                {project.archived_at ? (
                                    <>
                                        <ArchiveRestore className="h-4 w-4" />
                                        <span>{t('projects.restoreProject')}</span>
                                    </>
                                ) : (
                                    <>
                                        <Archive className="h-4 w-4" />
                                        <span>{t('projects.archiveProject')}</span>
                                    </>
                                )}
                            </Button>
                        </div>
                    )}
                </div>

                {agentRuntime && (
                    <AgentRuntimePreference
                        key={String(agentRuntime.enabled)}
                        setting={agentRuntime}
                        scope="project"
                        endpoint={`/projects/${project.id}/settings/agent-runtime`}
                        canEdit={canAdminister}
                    />
                )}

                <Card>
                    <CardHeader>
                        <CardTitle>{project.name}</CardTitle>
                        <CardDescription>
                            <Badge variant="primary">{project.template}</Badge>
                        </CardDescription>
                    </CardHeader>
                    <CardContent>
                        <form onSubmit={submitSettings} className="space-y-4">
                            <div className="grid gap-4 sm:grid-cols-2">
                                <div className="space-y-1">
                                    <Label htmlFor="ps-name">{t('projects.nameLabel')}</Label>
                                    <Input
                                        id="ps-name"
                                        disabled={!canAdminister}
                                        value={settingsForm.data.name}
                                        onChange={(e) => settingsForm.setData('name', e.target.value)}
                                        required
                                    />
                                </div>

                                <div className="space-y-1">
                                    <Label>{t('projects.leadLabel')}</Label>
                                    <Select
                                        disabled={!canAdminister}
                                        value={settingsForm.data.lead_id || '__none__'}
                                        onValueChange={(val) => settingsForm.setData('lead_id', val)}
                                    >
                                        <SelectTrigger>
                                            <SelectValue placeholder={t('projects.unassigned')} />
                                        </SelectTrigger>
                                        <SelectContent>
                                            <SelectItem value="__none__">{t('projects.unassigned')}</SelectItem>
                                            {users.map((u) => (
                                                <SelectItem key={u.id} value={String(u.id)}>
                                                    {u.name}
                                                </SelectItem>
                                            ))}
                                        </SelectContent>
                                    </Select>
                                </div>

                                <div className="space-y-1">
                                    <Label>{t('projects.defaultAssigneeLabel')}</Label>
                                    <Select
                                        disabled={!canAdminister}
                                        value={settingsForm.data.default_assignee}
                                        onValueChange={(val: 'unassigned' | 'project_lead') =>
                                            settingsForm.setData('default_assignee', val)
                                        }
                                    >
                                        <SelectTrigger>
                                            <SelectValue />
                                        </SelectTrigger>
                                        <SelectContent>
                                            <SelectItem value="unassigned">{t('projects.unassigned')}</SelectItem>
                                            <SelectItem value="project_lead">{t('projects.projectLead')}</SelectItem>
                                        </SelectContent>
                                    </Select>
                                </div>

                                <div className="space-y-1">
                                    <Label>{t('projects.categoryLabel')}</Label>
                                    <Select
                                        disabled={!canAdminister}
                                        value={settingsForm.data.category_id}
                                        onValueChange={(val) => settingsForm.setData('category_id', val)}
                                    >
                                        <SelectTrigger>
                                            <SelectValue />
                                        </SelectTrigger>
                                        <SelectContent>
                                            <SelectItem value="none">{t('projects.noCategory')}</SelectItem>
                                            {categories.map((c) => (
                                                <SelectItem key={c.id} value={String(c.id)}>
                                                    {c.name}
                                                </SelectItem>
                                            ))}
                                        </SelectContent>
                                    </Select>
                                </div>

                                <div className="space-y-1">
                                    <Label>{t('projects.permissionSchemeLabel')}</Label>
                                    <Select
                                        disabled={!canManageSchemes}
                                        value={settingsForm.data.permission_scheme_id}
                                        onValueChange={(val) => settingsForm.setData('permission_scheme_id', val)}
                                    >
                                        <SelectTrigger>
                                            <SelectValue />
                                        </SelectTrigger>
                                        <SelectContent>
                                            {schemes.map((s) => (
                                                <SelectItem key={s.id} value={String(s.id)}>
                                                    {s.name}
                                                </SelectItem>
                                            ))}
                                        </SelectContent>
                                    </Select>
                                </div>

                                <div className="space-y-1">
                                    <Label>{t('projects.notificationSchemeLabel')}</Label>
                                    <Select
                                        disabled={!canManageSchemes}
                                        value={settingsForm.data.notification_scheme_id}
                                        onValueChange={(val) => settingsForm.setData('notification_scheme_id', val)}
                                    >
                                        <SelectTrigger>
                                            <SelectValue />
                                        </SelectTrigger>
                                        <SelectContent>
                                            <SelectItem value="none">{t('common.none')}</SelectItem>
                                            {notificationSchemes.map((ns) => (
                                                <SelectItem key={ns.id} value={String(ns.id)}>
                                                    {ns.name}
                                                </SelectItem>
                                            ))}
                                        </SelectContent>
                                    </Select>
                                </div>

                                <div className="space-y-1">
                                    <Label>{t('agile.workflows.schemeLabel')}</Label>
                                    <Select
                                        disabled={!canManageSchemes}
                                        value={settingsForm.data.workflow_scheme_id}
                                        onValueChange={(val) => settingsForm.setData('workflow_scheme_id', val)}
                                    >
                                        <SelectTrigger>
                                            <SelectValue />
                                        </SelectTrigger>
                                        <SelectContent>
                                            <SelectItem value="none">{t('common.none')}</SelectItem>
                                            {workflowSchemes.map((ws) => (
                                                <SelectItem key={ws.id} value={String(ws.id)}>
                                                    {ws.name}
                                                </SelectItem>
                                            ))}
                                        </SelectContent>
                                    </Select>
                                </div>

                                <div className="space-y-1">
                                    <Label>{t('nav.fieldScreens')}</Label>
                                    <Select
                                        disabled={!canManageSchemes}
                                        value={settingsForm.data.field_screen_scheme_id}
                                        onValueChange={(val) => settingsForm.setData('field_screen_scheme_id', val)}
                                    >
                                        <SelectTrigger>
                                            <SelectValue />
                                        </SelectTrigger>
                                        <SelectContent>
                                            <SelectItem value="none">{t('common.none')}</SelectItem>
                                            {fieldScreenSchemes.map((fs) => (
                                                <SelectItem key={fs.id} value={String(fs.id)}>
                                                    {fs.name}
                                                </SelectItem>
                                            ))}
                                        </SelectContent>
                                    </Select>
                                </div>

                                <div className="space-y-1">
                                    <Label>{t('nav.securitySchemes')}</Label>
                                    <Select
                                        disabled={!canManageSchemes}
                                        value={settingsForm.data.issue_security_scheme_id}
                                        onValueChange={(val) => settingsForm.setData('issue_security_scheme_id', val)}
                                    >
                                        <SelectTrigger>
                                            <SelectValue />
                                        </SelectTrigger>
                                        <SelectContent>
                                            <SelectItem value="none">{t('common.none')}</SelectItem>
                                            {issueSecuritySchemes.map((ss) => (
                                                <SelectItem key={ss.id} value={String(ss.id)}>
                                                    {ss.name}
                                                </SelectItem>
                                            ))}
                                        </SelectContent>
                                    </Select>
                                </div>
                            </div>

                            <div className="space-y-1">
                                <Label htmlFor="ps-desc">{t('projects.descriptionLabel')}</Label>
                                <Textarea
                                    id="ps-desc"
                                    disabled={!canAdminister}
                                    value={settingsForm.data.description}
                                    onChange={(e) => settingsForm.setData('description', e.target.value)}
                                    rows={2}
                                />
                            </div>

                            {Object.values(settingsForm.errors).map((error, index) => (
                                <p key={index} role="alert" className="text-sm text-rose-500">
                                    {error}
                                </p>
                            ))}
                            {canAdminister && (
                                <Button type="submit" disabled={settingsForm.processing}>
                                    {settingsForm.processing ? t('common.saving') : t('common.save')}
                                </Button>
                            )}
                        </form>
                    </CardContent>
                </Card>

                <div className="grid gap-6 md:grid-cols-2">
                    <Card>
                        <CardHeader>
                            <CardTitle className="flex items-center gap-2 text-base">
                                <Tag className="h-4 w-4 text-[var(--accent-fg)]" />
                                <span>{t('projects.categoriesTitle')}</span>
                            </CardTitle>
                        </CardHeader>
                        <CardContent className="space-y-3">
                            {canAdminister && (
                                <form onSubmit={addCategory} className="flex gap-2">
                                    <Input
                                        value={catName}
                                        onChange={(e) => setCatName(e.target.value)}
                                        placeholder={t('projects.categoryNamePlaceholder')}
                                        className="h-8 text-xs"
                                    />
                                    <Button type="submit" size="sm" className="h-8 text-xs">
                                        <Plus className="h-3.5 w-3.5" />
                                        <span>{t('common.add')}</span>
                                    </Button>
                                </form>
                            )}
                            <div className="flex flex-wrap gap-1.5">
                                {categories.map((c) => (
                                    <Badge key={c.id} variant="outline" className="gap-1.5 py-1">
                                        <span>{c.name}</span>
                                        {canAdminister && (
                                            <button
                                                type="button"
                                                aria-label={t('ui.removeCategory')}
                                                title={t('ui.removeCategory')}
                                                onClick={() =>
                                                    router.delete(`/organizations/project-categories/${c.id}`)
                                                }
                                                className="text-[var(--text-muted)] hover:text-[var(--danger-fg)] cursor-pointer"
                                            >
                                                ×
                                            </button>
                                        )}
                                    </Badge>
                                ))}
                            </div>
                        </CardContent>
                    </Card>

                    <Card>
                        <CardHeader>
                            <CardTitle className="text-base">{t('projects.issueTypesTitle')}</CardTitle>
                        </CardHeader>
                        <CardContent className="space-y-3">
                            {canAdminister && (
                                <form onSubmit={addIssueType} className="flex flex-wrap gap-2">
                                    <Input
                                        value={typeName}
                                        onChange={(e) => setTypeName(e.target.value)}
                                        placeholder={t('projects.issueTypeNamePlaceholder')}
                                        className="h-8 flex-1 text-xs"
                                    />
                                    <Select value={typeLevel} onValueChange={setTypeLevel}>
                                        <SelectTrigger className="h-8 w-36 text-xs">
                                            <SelectValue />
                                        </SelectTrigger>
                                        <SelectContent>
                                            <SelectItem value="2">{t('projects.epicLevel')}</SelectItem>
                                            <SelectItem value="1">{t('projects.standardLevel')}</SelectItem>
                                            <SelectItem value="0">{t('projects.subtaskLevel')}</SelectItem>
                                        </SelectContent>
                                    </Select>
                                    <Button type="submit" size="sm" className="h-8 text-xs">
                                        {t('common.add')}
                                    </Button>
                                </form>
                            )}
                            <p className="text-xs text-[var(--text-muted)]">{t('projects.issueTypesScopeHint')}</p>
                            <div className="flex flex-wrap gap-1.5">
                                {issueTypes.map((it) => (
                                    <Badge
                                        key={it.id}
                                        variant="outline"
                                        className={`gap-1.5 py-1 ${projectUsesType(it.id) ? '' : 'opacity-50'}`}
                                    >
                                        {canAdminister ? (
                                            <input
                                                type="checkbox"
                                                className="h-3.5 w-3.5 cursor-pointer accent-[var(--accent-fg)]"
                                                checked={projectUsesType(it.id)}
                                                onChange={() => toggleProjectIssueType(it.id)}
                                                aria-label={t('projects.useIssueTypeInProject', { name: it.name })}
                                                data-testid={`project-issue-type-${it.slug}`}
                                            />
                                        ) : null}
                                        <IssueTypeIcon slug={it.slug} icon={it.icon} color={it.color} size={13} />
                                        <span>{it.name}</span>
                                        {canAdminister && !it.is_system && (
                                            <button
                                                type="button"
                                                aria-label={t('ui.removeIssueType')}
                                                title={t('ui.removeIssueType')}
                                                onClick={() => router.delete(`/organizations/issue-types/${it.id}`)}
                                                className="text-[var(--text-muted)] hover:text-[var(--danger-fg)] cursor-pointer"
                                            >
                                                ×
                                            </button>
                                        )}
                                    </Badge>
                                ))}
                            </div>
                        </CardContent>
                    </Card>
                </div>

                <Card>
                    <CardHeader>
                        <CardTitle>{t('projects.accessRolesTitle')}</CardTitle>
                    </CardHeader>
                    <CardContent className="space-y-4">
                        {canAdminister && (
                            <form onSubmit={submitRole} className="grid gap-2.5 sm:grid-cols-4">
                                <Select
                                    value={roleForm.data.project_role_id}
                                    onValueChange={(val) => roleForm.setData('project_role_id', val)}
                                >
                                    <SelectTrigger>
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        {roles.map((r) => (
                                            <SelectItem key={r.id} value={String(r.id)}>
                                                {r.name}
                                            </SelectItem>
                                        ))}
                                    </SelectContent>
                                </Select>

                                <Select
                                    value={roleForm.data.subject_type}
                                    onValueChange={(val: 'user' | 'group') => {
                                        const defaultId =
                                            val === 'user'
                                                ? users[0]?.id
                                                    ? String(users[0].id)
                                                    : ''
                                                : groups[0]?.id
                                                  ? String(groups[0].id)
                                                  : '';
                                        roleForm.setData((prev) => ({
                                            ...prev,
                                            subject_type: val,
                                            subject_id: defaultId,
                                        }));
                                    }}
                                >
                                    <SelectTrigger>
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        <SelectItem value="user">{t('projects.subjectUser')}</SelectItem>
                                        <SelectItem value="group">{t('projects.subjectGroup')}</SelectItem>
                                    </SelectContent>
                                </Select>

                                <Select
                                    value={roleForm.data.subject_id}
                                    onValueChange={(val) => roleForm.setData('subject_id', val)}
                                >
                                    <SelectTrigger>
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        {roleForm.data.subject_type === 'user'
                                            ? users.map((u) => (
                                                  <SelectItem key={u.id} value={String(u.id)}>
                                                      {u.name}
                                                  </SelectItem>
                                              ))
                                            : groups.map((g) => (
                                                  <SelectItem key={g.id} value={String(g.id)}>
                                                      {g.name}
                                                  </SelectItem>
                                              ))}
                                    </SelectContent>
                                </Select>

                                <Button type="submit" size="sm">
                                    <UserPlus className="h-4 w-4" />
                                    <span>{t('projects.assignRole')}</span>
                                </Button>
                            </form>
                        )}

                        {roleAssignments.length === 0 ? (
                            <p className="text-sm text-[var(--text-muted)]">{t('projects.noAssignments')}</p>
                        ) : (
                            <div className="divide-y divide-[var(--border-subtle)]">
                                {roleAssignments.map((a) => (
                                    <div key={a.id} className="flex items-center justify-between py-2.5 text-sm">
                                        <div className="flex items-center gap-2.5">
                                            <Badge variant="primary">{a.role_name}</Badge>
                                            <Badge variant="outline">{a.subject_type}</Badge>
                                            <span>{a.subject_label}</span>
                                        </div>
                                        {canAdminister && (
                                            <Button
                                                type="button"
                                                size="icon"
                                                variant="ghost"
                                                aria-label={t('ui.removeRoleAssignment')}
                                                title={t('ui.removeRoleAssignment')}
                                                onClick={() =>
                                                    router.delete(`/projects/${project.id}/roles`, {
                                                        data: { assignment_id: a.id },
                                                    })
                                                }
                                            >
                                                <Trash2 className="h-4 w-4 text-[var(--danger-fg)]" />
                                            </Button>
                                        )}
                                    </div>
                                ))}
                            </div>
                        )}
                    </CardContent>
                </Card>

                <Card>
                    <CardHeader>
                        <CardTitle className="flex items-center gap-2 text-base">
                            <Shield className="h-4 w-4 text-[var(--accent-fg)]" />
                            <span>{t('projects.effectivePermissions')}</span>
                        </CardTitle>
                    </CardHeader>
                    <CardContent className="flex flex-wrap gap-1.5">
                        {grantedPermissions.map((perm) => (
                            <Badge key={perm} variant="success" className="font-mono text-[11px]">
                                {perm}
                            </Badge>
                        ))}
                    </CardContent>
                </Card>

                {/* Enterprise Project Integrations */}
                <div className="grid gap-6 lg:grid-cols-2" data-testid="project-enterprise-integrations">
                    {/* Confluence Space Mapping */}
                    <Card>
                        <CardHeader>
                            <CardTitle className="flex items-center gap-2 text-base">
                                <BookOpen className="h-4 w-4 text-[var(--accent-fg)]" />
                                <span>{t('enterpriseIntegrations.confluence.spaceMappingsTitle')}</span>
                            </CardTitle>
                            <CardDescription>
                                {t('enterpriseIntegrations.confluence.spaceMappingsDesc')}
                            </CardDescription>
                        </CardHeader>
                        <CardContent className="space-y-3">
                            {canAdminister && confluenceInstances.length > 0 && (
                                <form onSubmit={addConfluenceMapping} className="grid gap-2 sm:grid-cols-3">
                                    <Select value={confInstanceId} onValueChange={setConfInstanceId}>
                                        <SelectTrigger className="h-8 text-xs">
                                            <SelectValue
                                                placeholder={t('enterpriseIntegrations.confluence.instanceLabel')}
                                            />
                                        </SelectTrigger>
                                        <SelectContent>
                                            {confluenceInstances.map((inst) => (
                                                <SelectItem key={inst.id} value={String(inst.id)}>
                                                    {inst.name}
                                                </SelectItem>
                                            ))}
                                        </SelectContent>
                                    </Select>
                                    <Input
                                        value={confSpaceKey}
                                        onChange={(e) => setConfSpaceKey(e.target.value)}
                                        placeholder={t('enterpriseIntegrations.confluence.spaceKey')}
                                        className="h-8 text-xs"
                                        required
                                    />
                                    <div className="flex gap-1.5">
                                        <Input
                                            value={confSpaceName}
                                            onChange={(e) => setConfSpaceName(e.target.value)}
                                            placeholder={t('enterpriseIntegrations.confluence.spaceName')}
                                            className="h-8 text-xs"
                                        />
                                        <Button type="submit" size="sm" className="h-8 shrink-0 text-xs">
                                            <Plus className="h-3.5 w-3.5" />
                                        </Button>
                                    </div>
                                </form>
                            )}
                            {confluenceSpaceMappings.length === 0 ? (
                                <p className="text-xs text-[var(--text-muted)]">
                                    {t('enterpriseIntegrations.confluence.noSpaceMappings')}
                                </p>
                            ) : (
                                <div className="divide-y divide-[var(--border-subtle)] text-xs">
                                    {confluenceSpaceMappings.map((m) => (
                                        <div key={m.id} className="flex items-center justify-between py-2">
                                            <div className="flex items-center gap-2">
                                                <Badge variant="outline" className="font-mono text-[10px]">
                                                    {m.space_key}
                                                </Badge>
                                                <span>{m.space_name || m.space_key}</span>
                                            </div>
                                            {canAdminister && (
                                                <Button
                                                    type="button"
                                                    size="icon"
                                                    variant="ghost"
                                                    className="h-7 w-7 text-[var(--danger-fg)]"
                                                    onClick={() =>
                                                        router.delete(
                                                            `/projects/${project.id}/confluence/space-mappings/${m.id}`,
                                                            { preserveScroll: true, onError: showInertiaError },
                                                        )
                                                    }
                                                >
                                                    <Trash2 className="h-3.5 w-3.5" />
                                                </Button>
                                            )}
                                        </div>
                                    ))}
                                </div>
                            )}
                        </CardContent>
                    </Card>

                    {/* GitLab Repo Mapping */}
                    <Card>
                        <CardHeader>
                            <CardTitle className="flex items-center gap-2 text-base">
                                <GitBranch className="h-4 w-4 text-[var(--accent-fg)]" />
                                <span>{t('enterpriseIntegrations.gitlab.repoMappingsTitle')}</span>
                            </CardTitle>
                            <CardDescription>{t('enterpriseIntegrations.gitlab.repoMappingsDesc')}</CardDescription>
                        </CardHeader>
                        <CardContent className="space-y-3">
                            {canAdminister && gitlabInstances.length > 0 && (
                                <form onSubmit={addGitLabMapping} className="space-y-2">
                                    <div className="grid gap-2 sm:grid-cols-2">
                                        <Select value={glInstanceId} onValueChange={setGlInstanceId}>
                                            <SelectTrigger className="h-8 text-xs">
                                                <SelectValue
                                                    placeholder={t('enterpriseIntegrations.gitlab.instanceLabel')}
                                                />
                                            </SelectTrigger>
                                            <SelectContent>
                                                {gitlabInstances.map((inst) => (
                                                    <SelectItem key={inst.id} value={String(inst.id)}>
                                                        {inst.name}
                                                    </SelectItem>
                                                ))}
                                            </SelectContent>
                                        </Select>
                                        <Input
                                            value={glRepoPath}
                                            onChange={(e) => setGlRepoPath(e.target.value)}
                                            placeholder={t('enterpriseIntegrations.gitlab.pathWithNamespace')}
                                            className="h-8 text-xs"
                                            required
                                        />
                                        <Input
                                            value={glProjectId}
                                            onChange={(e) => setGlProjectId(e.target.value)}
                                            placeholder={t('enterpriseIntegrations.gitlab.gitlabProjectId')}
                                            className="h-8 text-xs"
                                        />
                                        <Input
                                            value={glDefaultBranch}
                                            onChange={(e) => setGlDefaultBranch(e.target.value)}
                                            placeholder={t('enterpriseIntegrations.gitlab.defaultBranch')}
                                            className="h-8 text-xs"
                                        />
                                    </div>
                                    <div className="flex flex-wrap items-center justify-between gap-2">
                                        <div className="flex flex-wrap items-center gap-4 text-xs">
                                            <label className="flex items-center gap-1.5">
                                                <Switch checked={glSmartCommits} onCheckedChange={setGlSmartCommits} />
                                                <span>{t('enterpriseIntegrations.gitlab.smartCommitsEnabled')}</span>
                                            </label>
                                            <label className="flex items-center gap-1.5">
                                                <Switch
                                                    checked={glBidirectional}
                                                    onCheckedChange={setGlBidirectional}
                                                />
                                                <span>{t('enterpriseIntegrations.gitlab.bidirectionalSync')}</span>
                                            </label>
                                        </div>
                                        <Button type="submit" size="sm" className="h-8 text-xs">
                                            <Plus className="mr-1 h-3.5 w-3.5" />
                                            {t('enterpriseIntegrations.gitlab.addRepoMapping')}
                                        </Button>
                                    </div>
                                </form>
                            )}
                            {gitlabRepoMappings.length === 0 ? (
                                <p className="text-xs text-[var(--text-muted)]">
                                    {t('enterpriseIntegrations.gitlab.noRepoMappings')}
                                </p>
                            ) : (
                                <div className="divide-y divide-[var(--border-subtle)] text-xs">
                                    {gitlabRepoMappings.map((rm) => (
                                        <div
                                            key={rm.id}
                                            className="flex flex-wrap items-center justify-between gap-2 py-2"
                                        >
                                            <div className="min-w-0 space-y-0.5">
                                                <div className="flex items-center gap-2">
                                                    <span className="font-mono font-semibold text-[var(--text-primary)]">
                                                        {rm.path_with_namespace}
                                                    </span>
                                                    <Badge variant="outline" className="text-[10px]">
                                                        {rm.default_branch}
                                                    </Badge>
                                                    <Badge
                                                        variant={rm.remote_webhook_id ? 'success' : 'default'}
                                                        className="text-[10px]"
                                                    >
                                                        {rm.remote_webhook_id
                                                            ? t('enterpriseIntegrations.gitlab.webhookActive', {
                                                                  id: rm.remote_webhook_id,
                                                              })
                                                            : t('enterpriseIntegrations.gitlab.webhookNone')}
                                                    </Badge>
                                                </div>
                                            </div>
                                            {canAdminister && (
                                                <div className="flex items-center gap-2">
                                                    <label className="flex items-center gap-1 text-[11px] text-[var(--text-muted)]">
                                                        <Switch
                                                            checked={rm.bidirectional_issue_sync}
                                                            onCheckedChange={(checked) =>
                                                                router.patch(
                                                                    `/projects/${project.id}/gitlab/repo-mappings/${rm.id}`,
                                                                    { bidirectional_issue_sync: checked },
                                                                    { preserveScroll: true, onError: showInertiaError },
                                                                )
                                                            }
                                                        />
                                                        <span>{t('enterpriseIntegrations.gitlab.syncShort')}</span>
                                                    </label>
                                                    {rm.remote_webhook_id ? (
                                                        <Button
                                                            type="button"
                                                            size="sm"
                                                            variant="outline"
                                                            className="h-7 text-[11px]"
                                                            onClick={() =>
                                                                router.delete(
                                                                    `/projects/${project.id}/gitlab/repo-mappings/${rm.id}/webhook`,
                                                                    { preserveScroll: true, onError: showInertiaError },
                                                                )
                                                            }
                                                        >
                                                            <Webhook className="mr-1 h-3 w-3" />
                                                            {t('enterpriseIntegrations.gitlab.removeWebhook')}
                                                        </Button>
                                                    ) : (
                                                        <Button
                                                            type="button"
                                                            size="sm"
                                                            variant="outline"
                                                            className="h-7 text-[11px]"
                                                            onClick={() =>
                                                                router.post(
                                                                    `/projects/${project.id}/gitlab/repo-mappings/${rm.id}/webhook`,
                                                                    {},
                                                                    { preserveScroll: true, onError: showInertiaError },
                                                                )
                                                            }
                                                        >
                                                            <Webhook className="mr-1 h-3 w-3" />
                                                            {t('enterpriseIntegrations.gitlab.registerWebhook')}
                                                        </Button>
                                                    )}
                                                    <Button
                                                        type="button"
                                                        size="icon"
                                                        variant="ghost"
                                                        className="h-7 w-7 text-[var(--danger-fg)]"
                                                        onClick={() =>
                                                            router.delete(
                                                                `/projects/${project.id}/gitlab/repo-mappings/${rm.id}`,
                                                                { preserveScroll: true, onError: showInertiaError },
                                                            )
                                                        }
                                                    >
                                                        <Trash2 className="h-3.5 w-3.5" />
                                                    </Button>
                                                </div>
                                            )}
                                        </div>
                                    ))}
                                </div>
                            )}
                        </CardContent>
                    </Card>

                    {/* ChatOps Project Channels */}
                    <Card>
                        <CardHeader>
                            <CardTitle className="flex items-center gap-2 text-base">
                                <MessageSquare className="h-4 w-4 text-[var(--accent-fg)]" />
                                <span>{t('enterpriseIntegrations.chatops.projectChannelsTitle')}</span>
                            </CardTitle>
                            <CardDescription>{t('enterpriseIntegrations.chatops.projectChannelsDesc')}</CardDescription>
                        </CardHeader>
                        <CardContent className="space-y-3">
                            {canAdminister && chatConnections.length > 0 && (
                                <form onSubmit={addChatChannel} className="grid gap-2 sm:grid-cols-3">
                                    <Select value={chatConnId} onValueChange={setChatConnId}>
                                        <SelectTrigger className="h-8 text-xs">
                                            <SelectValue
                                                placeholder={t('enterpriseIntegrations.chatops.connectionLabel')}
                                            />
                                        </SelectTrigger>
                                        <SelectContent>
                                            {chatConnections.map((c) => (
                                                <SelectItem key={c.id} value={String(c.id)}>
                                                    {c.name}
                                                </SelectItem>
                                            ))}
                                        </SelectContent>
                                    </Select>
                                    <Input
                                        value={chatChannelId}
                                        onChange={(e) => setChatChannelId(e.target.value)}
                                        placeholder={t('enterpriseIntegrations.chatops.channelId')}
                                        className="h-8 text-xs"
                                        required
                                    />
                                    <div className="flex gap-1.5">
                                        <Input
                                            value={chatChannelName}
                                            onChange={(e) => setChatChannelName(e.target.value)}
                                            placeholder={t('enterpriseIntegrations.chatops.channelName')}
                                            className="h-8 text-xs"
                                        />
                                        <Button type="submit" size="sm" className="h-8 shrink-0 text-xs">
                                            <Plus className="h-3.5 w-3.5" />
                                        </Button>
                                    </div>
                                </form>
                            )}
                            {chatProjectChannels.length === 0 ? (
                                <p className="text-xs text-[var(--text-muted)]">
                                    {t('enterpriseIntegrations.chatops.noChannels')}
                                </p>
                            ) : (
                                <div className="divide-y divide-[var(--border-subtle)] text-xs">
                                    {chatProjectChannels.map((ch) => (
                                        <div key={ch.id} className="flex items-center justify-between py-2">
                                            <div className="flex items-center gap-2">
                                                <Badge variant="outline" className="font-mono text-[10px]">
                                                    {ch.channel_id}
                                                </Badge>
                                                <span>{ch.channel_name}</span>
                                            </div>
                                            {canAdminister && (
                                                <Button
                                                    type="button"
                                                    size="icon"
                                                    variant="ghost"
                                                    className="h-7 w-7 text-[var(--danger-fg)]"
                                                    onClick={() =>
                                                        router.delete(
                                                            `/projects/${project.id}/chat-channels/${ch.id}`,
                                                            { preserveScroll: true, onError: showInertiaError },
                                                        )
                                                    }
                                                >
                                                    <Trash2 className="h-3.5 w-3.5" />
                                                </Button>
                                            )}
                                        </div>
                                    ))}
                                </div>
                            )}
                        </CardContent>
                    </Card>

                    {/* Project CI / Alert Receivers */}
                    <Card>
                        <CardHeader>
                            <CardTitle className="flex items-center gap-2 text-base">
                                <Activity className="h-4 w-4 text-[var(--accent-fg)]" />
                                <span>{t('enterpriseIntegrations.ciAlerts.title')}</span>
                            </CardTitle>
                            <CardDescription>{t('enterpriseIntegrations.ciAlerts.subtitle')}</CardDescription>
                        </CardHeader>
                        <CardContent className="space-y-3">
                            {canAdminister && (
                                <form onSubmit={addProjectReceiver} className="grid gap-2 sm:grid-cols-3">
                                    <Select
                                        value={recKind}
                                        onValueChange={(v) => {
                                            const k = v as 'ci' | 'alert';
                                            setRecKind(k);
                                            setRecProvider(k === 'ci' ? 'jenkins' : 'sentry');
                                        }}
                                    >
                                        <SelectTrigger className="h-8 text-xs">
                                            <SelectValue />
                                        </SelectTrigger>
                                        <SelectContent>
                                            <SelectItem value="alert">
                                                {t('enterpriseIntegrations.ciAlerts.kindAlert')}
                                            </SelectItem>
                                            <SelectItem value="ci">
                                                {t('enterpriseIntegrations.ciAlerts.kindCi')}
                                            </SelectItem>
                                        </SelectContent>
                                    </Select>
                                    <Select value={recProvider} onValueChange={setRecProvider}>
                                        <SelectTrigger className="h-8 text-xs">
                                            <SelectValue />
                                        </SelectTrigger>
                                        <SelectContent>
                                            {recKind === 'ci' ? (
                                                <>
                                                    <SelectItem value="jenkins">Jenkins</SelectItem>
                                                    <SelectItem value="github_actions">GitHub Actions</SelectItem>
                                                    <SelectItem value="gitlab_ci">GitLab CI</SelectItem>
                                                    <SelectItem value="generic">{t('ui.genericCi')}</SelectItem>
                                                </>
                                            ) : (
                                                <>
                                                    <SelectItem value="sentry">Sentry</SelectItem>
                                                    <SelectItem value="prometheus">Prometheus</SelectItem>
                                                    <SelectItem value="grafana">Grafana</SelectItem>
                                                    <SelectItem value="generic">{t('ui.genericAlert')}</SelectItem>
                                                </>
                                            )}
                                        </SelectContent>
                                    </Select>
                                    <div className="flex gap-1.5">
                                        <Input
                                            value={recName}
                                            onChange={(e) => setRecName(e.target.value)}
                                            placeholder={t('enterpriseIntegrations.ciAlerts.name')}
                                            className="h-8 text-xs"
                                            required
                                        />
                                        <Button type="submit" size="sm" className="h-8 shrink-0 text-xs">
                                            <Plus className="h-3.5 w-3.5" />
                                        </Button>
                                    </div>
                                </form>
                            )}
                            {ciAlertReceivers.length === 0 ? (
                                <p className="text-xs text-[var(--text-muted)]">
                                    {t('enterpriseIntegrations.ciAlerts.empty')}
                                </p>
                            ) : (
                                <div className="divide-y divide-[var(--border-subtle)] text-xs">
                                    {ciAlertReceivers.map((rec) => (
                                        <div key={rec.id} className="flex items-center justify-between gap-2 py-2">
                                            <div className="min-w-0">
                                                <div className="flex items-center gap-2">
                                                    <Badge variant="outline" className="text-[10px] uppercase">
                                                        {rec.kind} · {rec.provider}
                                                    </Badge>
                                                    <span className="font-medium">{rec.name}</span>
                                                </div>
                                                <p className="truncate font-mono text-[10px] text-[var(--text-muted)]">
                                                    {rec.webhook_url}
                                                </p>
                                            </div>
                                            {canAdminister && (
                                                <Button
                                                    type="button"
                                                    size="icon"
                                                    variant="ghost"
                                                    className="h-7 w-7 text-[var(--danger-fg)]"
                                                    onClick={() =>
                                                        router.delete(
                                                            `/projects/${project.id}/ci-alert-receivers/${rec.id}`,
                                                            {
                                                                preserveScroll: true,
                                                                onError: showInertiaError,
                                                            },
                                                        )
                                                    }
                                                >
                                                    <Trash2 className="h-3.5 w-3.5" />
                                                </Button>
                                            )}
                                        </div>
                                    ))}
                                </div>
                            )}
                        </CardContent>
                    </Card>
                </div>

                {/* Project Background */}
                <Card data-testid="project-settings-background-card">
                    <CardHeader>
                        <CardTitle className="flex items-center gap-2 text-base">
                            <Palette className="h-4 w-4 text-[var(--accent-fg)]" />
                            <span>{t('projects.background.title')}</span>
                        </CardTitle>
                        <CardDescription>{t('projects.background.desc')}</CardDescription>
                    </CardHeader>
                    <CardContent className="space-y-4">
                        <div className="grid grid-cols-2 gap-2 sm:grid-cols-4 md:grid-cols-8">
                            <button
                                type="button"
                                disabled={!canAdminister || savingBg}
                                onClick={() => applyBackground(null)}
                                data-testid="settings-bg-preset-none"
                                className={`flex flex-col items-center gap-1.5 rounded-lg border p-2 text-xs transition-colors ${
                                    !project.background
                                        ? 'border-[var(--accent-primary)] bg-[var(--accent-subtle)]/50'
                                        : 'border-[var(--border-default)] hover:bg-[var(--bg-hover)]'
                                } ${canAdminister ? 'cursor-pointer' : 'opacity-60'}`}
                            >
                                <span className="h-7 w-full rounded border border-dashed border-[var(--border-default)] bg-[var(--bg-surface)]" />
                                <span className="truncate w-full text-center text-[11px]">
                                    {t('projects.background.none')}
                                </span>
                            </button>

                            {PROJECT_BACKGROUND_PRESETS.map((preset) => {
                                const selected = project.background === preset.key;
                                return (
                                    <button
                                        key={preset.key}
                                        type="button"
                                        disabled={!canAdminister || savingBg}
                                        onClick={() => applyBackground(preset.key)}
                                        data-testid={`settings-bg-preset-${preset.key}`}
                                        className={`flex flex-col items-center gap-1.5 rounded-lg border p-2 text-xs transition-colors ${
                                            selected
                                                ? 'border-[var(--accent-primary)] bg-[var(--accent-subtle)]/50'
                                                : 'border-[var(--border-default)] hover:bg-[var(--bg-hover)]'
                                        } ${canAdminister ? 'cursor-pointer' : 'opacity-60'}`}
                                    >
                                        <span
                                            className="relative flex h-7 w-full items-center justify-center rounded border border-black/10"
                                            style={{ background: preset.swatch }}
                                        >
                                            {selected && <Check className="h-3.5 w-3.5 text-white drop-shadow" />}
                                        </span>
                                        <span className="truncate w-full text-center text-[11px]">
                                            {t(preset.labelKey)}
                                        </span>
                                    </button>
                                );
                            })}
                        </div>

                        {canAdminister && (
                            <form onSubmit={submitCustomBackground} className="flex max-w-sm items-end gap-2">
                                <div className="flex-1 space-y-1">
                                    <Label htmlFor="settings-bg-hex">{t('projects.background.customHex')}</Label>
                                    <Input
                                        id="settings-bg-hex"
                                        value={customBgHex}
                                        onChange={(e) => setCustomBgHex(e.target.value)}
                                        placeholder={t('projects.background.customHexPlaceholder')}
                                        className="h-8 font-mono text-xs"
                                        data-testid="settings-bg-hex-input"
                                    />
                                </div>
                                <Button
                                    type="submit"
                                    size="sm"
                                    className="h-8"
                                    disabled={savingBg}
                                    data-testid="settings-bg-hex-submit"
                                >
                                    {t('projects.background.applyCustom')}
                                </Button>
                            </form>
                        )}
                    </CardContent>
                </Card>

                {/* Issue Templates */}
                <ProjectIssueTemplatesPanel
                    project={project}
                    initialTemplates={issueTemplates}
                    issueTypes={issueTypes}
                    priorities={priorities}
                    canManage={canAdminister}
                />

                {/* Danger Zone: Permanent Deletion */}
                {canAdminister && (
                    <Card className="border-[var(--danger-fg)]/40" data-testid="project-danger-zone">
                        <CardHeader>
                            <CardTitle className="flex items-center gap-2 text-base text-[var(--danger-fg)]">
                                <Trash2 className="h-4 w-4" />
                                <span>{t('projects.deleteDialog.cardTitle')}</span>
                            </CardTitle>
                            <CardDescription>{t('projects.deleteDialog.cardDesc')}</CardDescription>
                        </CardHeader>
                        <CardContent>
                            <Button
                                type="button"
                                variant="destructive"
                                size="sm"
                                onClick={() => setDeleteProjectOpen(true)}
                                data-testid="settings-delete-project-btn"
                            >
                                <Trash2 className="h-4 w-4" />
                                <span>{t('projects.deleteDialog.submit')}</span>
                            </Button>
                        </CardContent>
                    </Card>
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
