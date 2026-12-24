import { Link, router } from '@inertiajs/react';
import {
    Activity,
    BookOpen,
    ExternalLink,
    GitBranch,
    MessageSquare,
    Plus,
    ShieldAlert,
    Trash2,
    Webhook,
} from 'lucide-react';
import { type ComponentType, type FormEvent, type ReactNode, useState } from 'react';
import { toast } from 'sonner';
import { ConfirmDialog } from '@/components/approvals/ConfirmDialog';
import { connectionTitle } from '@/components/integrations/GitConnectionsTab';
import { GitLabRepoPicker } from '@/components/projects/settings/GitLabRepoPicker';
import {
    SettingsCard,
    SettingsEmpty,
    SettingsField,
    SettingsRow,
    SettingsRows,
    SettingsToggle,
} from '@/components/settings/SettingsPrimitives';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Switch } from '@/components/ui/switch';
import { useTranslation } from '@/i18n';
import type {
    ChatConnectionDto,
    ChatProjectChannelDto,
    CiAlertReceiverDto,
    ConfluenceInstanceDto,
    ConfluenceSpaceMappingDto,
    GitLabInstanceDto,
    GitLabRepoMappingDto,
} from '@/types/enterprise-integrations';
import type { Project, ProjectDevIntegrationDto } from '@/types/org';

export function normalizeGitLabRepoPath(raw: string): string {
    const trimmed = raw.trim();
    if (!trimmed) return '';

    let path = trimmed;
    const sshMatch = /^git@[^:]+:(.+)$/i.exec(trimmed);
    if (sshMatch) {
        path = sshMatch[1];
    } else if (/^https?:\/\//i.test(trimmed) || /^ssh:\/\//i.test(trimmed)) {
        try {
            path = new URL(trimmed).pathname;
        } catch {
            path = trimmed;
        }
    }

    const dashIdx = path.indexOf('/-/');
    if (dashIdx !== -1) {
        path = path.slice(0, dashIdx);
    }

    return path.replace(/^\/+|\/+$/g, '').replace(/\.git$/i, '');
}

export function matchGitLabInstanceIdByUrl(raw: string, instances: GitLabInstanceDto[]): string | null {
    const trimmed = raw.trim();
    let host: string | null = null;
    const sshMatch = /^git@([^:]+):/i.exec(trimmed);
    if (sshMatch) {
        host = sshMatch[1].toLowerCase();
    } else if (/^https?:\/\//i.test(trimmed) || /^ssh:\/\//i.test(trimmed)) {
        try {
            host = new URL(trimmed).hostname.toLowerCase();
        } catch {
            return null;
        }
    }
    if (!host) return null;
    for (const inst of instances) {
        try {
            if (new URL(inst.base_url).hostname.toLowerCase() === host) {
                return String(inst.id);
            }
        } catch {
            // ignore invalid instance URL
        }
    }
    return null;
}

/** Product names, the same in every language. */
const PROVIDER_NAMES: Record<string, string> = {
    github: 'GitHub',
    gitlab: 'GitLab',
    jenkins: 'Jenkins',
    github_actions: 'GitHub Actions',
    gitlab_ci: 'GitLab CI',
    sentry: 'Sentry',
    prometheus: 'Prometheus',
    grafana: 'Grafana',
};

function ToolchainRow({
    icon,
    title,
    description,
    count,
    children,
}: {
    icon: ComponentType<{ className?: string }>;
    title: string;
    description: string;
    count: number;
    children: ReactNode;
}) {
    const { t } = useTranslation();
    return (
        <SettingsRow
            icon={icon}
            title={title}
            meta={
                count > 0 ? (
                    <Badge variant="success">
                        {count} {t('projects.toolchain.connected')}
                    </Badge>
                ) : (
                    <span className="text-xs font-normal text-[var(--text-muted)]">
                        {t('projects.toolchain.available')}
                    </span>
                )
            }
            description={description}
            actions={children}
        />
    );
}

function LinkButton({ href, children }: { href: string; children: ReactNode }) {
    return (
        <Button asChild size="sm" variant="outline">
            <Link href={href}>
                {children}
                <ExternalLink className="size-3.5" />
            </Link>
        </Button>
    );
}

function AddDialog({
    open,
    onOpenChange,
    title,
    description,
    onSubmit,
    children,
}: {
    open: boolean;
    onOpenChange: (open: boolean) => void;
    title: string;
    description: string;
    onSubmit: (event: FormEvent) => void;
    children: ReactNode;
}) {
    const { t } = useTranslation();
    return (
        <Dialog open={open} onOpenChange={onOpenChange}>
            <DialogContent
                header={
                    <DialogHeader>
                        <DialogTitle>{title}</DialogTitle>
                        <DialogDescription>{description}</DialogDescription>
                    </DialogHeader>
                }
            >
                <form onSubmit={onSubmit} className="space-y-4">
                    {children}
                    <div className="flex flex-col-reverse gap-2 sm:flex-row sm:justify-end">
                        <Button type="button" variant="outline" onClick={() => onOpenChange(false)}>
                            {t('common.cancel')}
                        </Button>
                        <Button type="submit">{t('common.add')}</Button>
                    </div>
                </form>
            </DialogContent>
        </Dialog>
    );
}

export function ProjectIntegrationsSection({
    project,
    canAdminister,
    confluenceInstances,
    confluenceSpaceMappings,
    gitlabInstances,
    gitlabRepoMappings,
    chatConnections,
    chatProjectChannels,
    ciAlertReceivers,
    devIntegrations = [],
}: {
    project: Project;
    canAdminister: boolean;
    confluenceInstances: ConfluenceInstanceDto[];
    confluenceSpaceMappings: ConfluenceSpaceMappingDto[];
    gitlabInstances: GitLabInstanceDto[];
    gitlabRepoMappings: GitLabRepoMappingDto[];
    chatConnections: ChatConnectionDto[];
    chatProjectChannels: ChatProjectChannelDto[];
    ciAlertReceivers: CiAlertReceiverDto[];
    devIntegrations?: ProjectDevIntegrationDto[];
}) {
    const { t } = useTranslation();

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

    const [adding, setAdding] = useState<'confluence' | 'gitlab' | 'chat' | 'receiver' | null>(null);
    const [removeTarget, setRemoveTarget] = useState<{ url: string; name: string } | null>(null);
    const [syncTarget, setSyncTarget] = useState<GitLabRepoMappingDto | null>(null);
    const closeAddDialog = (open: boolean) => {
        if (!open) setAdding(null);
    };

    const setIssueSync = (mapping: GitLabRepoMappingDto, enabled: boolean) =>
        router.patch(
            `/projects/${project.id}/gitlab/repo-mappings/${mapping.id}`,
            { bidirectional_issue_sync: enabled },
            { preserveScroll: true, onError: showInertiaError },
        );

    const providerName = (provider: string, kind?: string) =>
        provider === 'generic'
            ? t(kind === 'ci' ? 'ui.genericCi' : 'ui.genericAlert')
            : (PROVIDER_NAMES[provider] ?? provider);

    const removeButton = (url: string, name: string) => (
        <Button
            type="button"
            size="icon"
            variant="ghost"
            className="text-[var(--text-muted)] hover:text-[var(--danger-fg)] max-sm:size-10"
            aria-label={`${t('common.delete')}: ${name}`}
            onClick={() => setRemoveTarget({ url, name })}
        >
            <Trash2 className="size-4" />
        </Button>
    );

    const addButton = (target: NonNullable<typeof adding>, label: string) => (
        <Button type="button" size="sm" onClick={() => setAdding(target)}>
            <Plus className="size-3.5" />
            {label}
        </Button>
    );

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
                    setAdding(null);
                },
                onError: showInertiaError,
            },
        );
    };

    const normalizedGlRepoPath = normalizeGitLabRepoPath(glRepoPath);

    const handleGlRepoPathChange = (value: string) => {
        setGlRepoPath(value);
        // These two describe the repository that was picked, not the one being typed.
        setGlProjectId('');
        setGlWebUrl('');
        const matchedInstanceId = matchGitLabInstanceIdByUrl(value, gitlabInstances);
        if (matchedInstanceId) {
            setGlInstanceId(matchedInstanceId);
        }
    };

    const addGitLabMapping = (e: React.FormEvent) => {
        e.preventDefault();
        const repoPath = normalizeGitLabRepoPath(glRepoPath);
        if (!glInstanceId || !repoPath) return;
        const rawProjectId = glProjectId.trim();
        const resolvedProjectId = rawProjectId
            ? /^https?:\/\/|^ssh:\/\/|^git@/i.test(rawProjectId)
                ? normalizeGitLabRepoPath(rawProjectId)
                : rawProjectId
            : repoPath;
        router.post(
            `/projects/${project.id}/gitlab/repo-mappings`,
            {
                gitlab_instance_id: Number(glInstanceId),
                gitlab_project_id: resolvedProjectId,
                path_with_namespace: repoPath,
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
                    setAdding(null);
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
                    setAdding(null);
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
                onSuccess: () => {
                    setRecName('');
                    setAdding(null);
                },
                onError: showInertiaError,
            },
        );
    };

    const activeDevCount = devIntegrations.filter((d) => d.is_active).length + gitlabRepoMappings.length;
    const showWebhooksCard = devIntegrations.length > 0 || gitlabRepoMappings.length === 0;

    return (
        <div className="space-y-6" data-testid="project-enterprise-integrations">
            <SettingsCard data-testid="project-toolchain-overview">
                <SettingsRows className="border-t-0">
                    <ToolchainRow
                        icon={BookOpen}
                        title={t('projects.toolchain.docsTitle')}
                        description={t('projects.toolchain.docsDesc')}
                        count={confluenceSpaceMappings.length}
                    >
                        <LinkButton href={`/projects/${project.id}/confluence`}>
                            {t('projects.toolchain.viewPages')}
                        </LinkButton>
                    </ToolchainRow>
                    <ToolchainRow
                        icon={GitBranch}
                        title={t('projects.toolchain.scmTitle')}
                        description={t('projects.toolchain.scmDesc')}
                        count={activeDevCount}
                    >
                        {!showWebhooksCard && (
                            <LinkButton href="/admin/integrations?tab=git">
                                {t('projects.toolchain.manageGitWebhooks')}
                            </LinkButton>
                        )}
                        <LinkButton href={`/projects/${project.id}/development`}>
                            {t('projects.toolchain.viewCode')}
                        </LinkButton>
                    </ToolchainRow>
                    <ToolchainRow
                        icon={ShieldAlert}
                        title={t('projects.toolchain.ciIncidentsTitle')}
                        description={t('projects.toolchain.ciIncidentsDesc')}
                        count={ciAlertReceivers.length}
                    >
                        <LinkButton href={`/projects/${project.id}/deployments`}>
                            {t('projects.toolchain.viewDeployments')}
                        </LinkButton>
                    </ToolchainRow>
                    <ToolchainRow
                        icon={MessageSquare}
                        title={t('projects.toolchain.chatTitle')}
                        description={t('projects.toolchain.chatDesc')}
                        count={chatProjectChannels.length}
                    >
                        <LinkButton href="/admin/integrations">{t('projects.toolchain.orgIntegrations')}</LinkButton>
                    </ToolchainRow>
                </SettingsRows>
            </SettingsCard>

            {/* Organization-wide webhooks; this project's own repositories are in the GitLab card */}
            {showWebhooksCard && (
                <SettingsCard
                    data-testid="project-git-webhooks-card"
                    title={t('projects.toolchain.gitWebhooksTitle')}
                    description={t('projects.toolchain.gitWebhooksDesc')}
                    action={
                        <LinkButton href="/admin/integrations?tab=git">
                            {t('projects.toolchain.manageGitWebhooks')}
                        </LinkButton>
                    }
                >
                    {devIntegrations.length === 0 ? (
                        <SettingsEmpty>{t('projects.toolchain.gitWebhooksEmpty')}</SettingsEmpty>
                    ) : (
                        <SettingsRows>
                            {devIntegrations.map((di) => {
                                const { title, filter } = connectionTitle(di);
                                return (
                                    <SettingsRow
                                        key={di.id}
                                        icon={Webhook}
                                        title={title}
                                        inactive={!di.is_active}
                                        description={[
                                            providerName(di.provider),
                                            filter ?? (di.repo_filter ? null : t('projects.toolchain.allRepos')),
                                        ]
                                            .filter(Boolean)
                                            .join(' · ')}
                                        actions={
                                            <Badge variant={di.is_active ? 'success' : 'default'}>
                                                {di.is_active
                                                    ? t('projects.toolchain.statusActive')
                                                    : t('projects.toolchain.statusPaused')}
                                            </Badge>
                                        }
                                    />
                                );
                            })}
                        </SettingsRows>
                    )}
                </SettingsCard>
            )}

            <SettingsCard
                title={t('enterpriseIntegrations.gitlab.repoMappingsTitle')}
                description={t('enterpriseIntegrations.gitlab.repoMappingsDesc')}
                action={
                    gitlabInstances.length === 0 ? (
                        <LinkButton href="/admin/integrations?tab=gitlab">
                            {t('projects.toolchain.connectGitlabInstance')}
                        </LinkButton>
                    ) : (
                        canAdminister && addButton('gitlab', t('enterpriseIntegrations.gitlab.addRepoMapping'))
                    )
                }
            >
                <AddDialog
                    open={adding === 'gitlab'}
                    onOpenChange={closeAddDialog}
                    title={t('enterpriseIntegrations.gitlab.addRepoMapping')}
                    description={t('enterpriseIntegrations.gitlab.repoMappingsDesc')}
                    onSubmit={addGitLabMapping}
                >
                    <SettingsField
                        id="gitlab-mapping-instance"
                        label={t('enterpriseIntegrations.gitlab.instanceLabel')}
                    >
                        <Select value={glInstanceId} onValueChange={setGlInstanceId}>
                            <SelectTrigger id="gitlab-mapping-instance">
                                <SelectValue placeholder={t('enterpriseIntegrations.gitlab.instanceLabel')} />
                            </SelectTrigger>
                            <SelectContent>
                                {gitlabInstances.map((inst) => (
                                    <SelectItem key={inst.id} value={String(inst.id)}>
                                        {inst.name}
                                    </SelectItem>
                                ))}
                            </SelectContent>
                        </Select>
                    </SettingsField>
                    <SettingsField id="gitlab-mapping-path" label={t('enterpriseIntegrations.gitlab.repoLabel')}>
                        <div className="flex flex-wrap items-center gap-2">
                            <Input
                                id="gitlab-mapping-path"
                                value={glRepoPath}
                                onChange={(e) => handleGlRepoPathChange(e.target.value)}
                                placeholder={t('enterpriseIntegrations.gitlab.pathWithNamespace')}
                                className="min-w-0 flex-1 basis-52"
                                required
                            />
                            <GitLabRepoPicker
                                instanceId={glInstanceId}
                                onSelect={(repo) => {
                                    setGlRepoPath(repo.path_with_namespace);
                                    setGlProjectId(String(repo.id));
                                    setGlDefaultBranch(repo.default_branch || 'main');
                                    setGlWebUrl(repo.web_url);
                                }}
                            />
                        </div>
                        {normalizedGlRepoPath && normalizedGlRepoPath !== glRepoPath.trim() && (
                            <p className="mt-1 truncate font-mono text-xs text-[var(--accent-fg)]">
                                → {normalizedGlRepoPath}
                            </p>
                        )}
                    </SettingsField>
                    <div className="grid gap-4 sm:grid-cols-2">
                        <SettingsField
                            id="gitlab-mapping-project-id"
                            label={t('enterpriseIntegrations.gitlab.gitlabProjectId')}
                        >
                            <Input
                                id="gitlab-mapping-project-id"
                                value={glProjectId}
                                onChange={(e) => setGlProjectId(e.target.value)}
                            />
                        </SettingsField>
                        <SettingsField
                            id="gitlab-mapping-branch"
                            label={t('enterpriseIntegrations.gitlab.defaultBranch')}
                        >
                            <Input
                                id="gitlab-mapping-branch"
                                value={glDefaultBranch}
                                onChange={(e) => setGlDefaultBranch(e.target.value)}
                            />
                        </SettingsField>
                    </div>
                    <div>
                        <SettingsToggle
                            id="gitlab-mapping-smart-commits"
                            label={t('enterpriseIntegrations.gitlab.smartCommitsEnabled')}
                            checked={glSmartCommits}
                            onCheckedChange={setGlSmartCommits}
                            className="px-0"
                        />
                        <SettingsToggle
                            id="gitlab-mapping-two-way"
                            label={t('enterpriseIntegrations.gitlab.bidirectionalSync')}
                            description={t('enterpriseIntegrations.gitlab.bidirectionalSyncHint')}
                            checked={glBidirectional}
                            onCheckedChange={setGlBidirectional}
                            className="px-0"
                        />
                    </div>
                </AddDialog>
                {gitlabRepoMappings.length === 0 ? (
                    <SettingsEmpty>
                        {gitlabInstances.length === 0
                            ? t('projects.toolchain.setupGitlabInstanceHint')
                            : t('enterpriseIntegrations.gitlab.noRepoMappings')}
                    </SettingsEmpty>
                ) : (
                    <SettingsRows>
                        {gitlabRepoMappings.map((rm) => (
                            <SettingsRow
                                key={rm.id}
                                icon={GitBranch}
                                title={rm.path_with_namespace}
                                meta={
                                    <Badge variant={rm.remote_webhook_id ? 'success' : 'default'}>
                                        {rm.remote_webhook_id
                                            ? t('enterpriseIntegrations.gitlab.webhookActive', {
                                                  id: rm.remote_webhook_id,
                                              })
                                            : t('enterpriseIntegrations.gitlab.webhookNone')}
                                    </Badge>
                                }
                                description={`${t('enterpriseIntegrations.gitlab.defaultBranch')}: ${rm.default_branch}`}
                            >
                                {canAdminister && (
                                    <div className="mt-3 flex flex-wrap items-center gap-2 sm:pl-12">
                                        <label className="mr-auto flex items-center gap-2 text-xs text-[var(--text-secondary)] max-sm:w-full max-sm:py-1">
                                            <Switch
                                                checked={rm.bidirectional_issue_sync}
                                                onCheckedChange={(checked) =>
                                                    checked ? setSyncTarget(rm) : setIssueSync(rm, false)
                                                }
                                            />
                                            <span>
                                                <span className="block">
                                                    {t('enterpriseIntegrations.gitlab.bidirectionalSync')}
                                                </span>
                                                <span className="block text-[var(--text-muted)]">
                                                    {t('enterpriseIntegrations.gitlab.bidirectionalSyncHint')}
                                                </span>
                                            </span>
                                        </label>
                                        {rm.remote_webhook_id ? (
                                            <Button
                                                type="button"
                                                size="sm"
                                                variant="outline"
                                                aria-label={`${t('enterpriseIntegrations.gitlab.removeWebhook')}: ${rm.path_with_namespace}`}
                                                onClick={() =>
                                                    router.delete(
                                                        `/projects/${project.id}/gitlab/repo-mappings/${rm.id}/webhook`,
                                                        { preserveScroll: true, onError: showInertiaError },
                                                    )
                                                }
                                            >
                                                <Webhook className="size-3.5" />
                                                {t('enterpriseIntegrations.gitlab.removeWebhook')}
                                            </Button>
                                        ) : (
                                            <Button
                                                type="button"
                                                size="sm"
                                                variant="outline"
                                                aria-label={`${t('enterpriseIntegrations.gitlab.registerWebhook')}: ${rm.path_with_namespace}`}
                                                onClick={() =>
                                                    router.post(
                                                        `/projects/${project.id}/gitlab/repo-mappings/${rm.id}/webhook`,
                                                        {},
                                                        { preserveScroll: true, onError: showInertiaError },
                                                    )
                                                }
                                            >
                                                <Webhook className="size-3.5" />
                                                {t('enterpriseIntegrations.gitlab.registerWebhook')}
                                            </Button>
                                        )}
                                        <Button
                                            type="button"
                                            size="sm"
                                            variant="outline"
                                            aria-label={`${t('enterpriseIntegrations.gitlab.linkHistory')}: ${rm.path_with_namespace}`}
                                            title={t('enterpriseIntegrations.gitlab.linkHistoryHint')}
                                            onClick={() =>
                                                router.post(
                                                    `/projects/${project.id}/gitlab/repo-mappings/${rm.id}/history`,
                                                    {},
                                                    { preserveScroll: true, onError: showInertiaError },
                                                )
                                            }
                                        >
                                            {t('enterpriseIntegrations.gitlab.linkHistory')}
                                        </Button>
                                        {removeButton(
                                            `/projects/${project.id}/gitlab/repo-mappings/${rm.id}`,
                                            rm.path_with_namespace,
                                        )}
                                    </div>
                                )}
                            </SettingsRow>
                        ))}
                    </SettingsRows>
                )}
            </SettingsCard>

            <SettingsCard
                title={t('enterpriseIntegrations.confluence.spaceMappingsTitle')}
                description={t('enterpriseIntegrations.confluence.spaceMappingsDesc')}
                action={
                    confluenceInstances.length === 0 ? (
                        <LinkButton href="/admin/integrations?tab=confluence">
                            {t('projects.toolchain.connectConfluenceInstance')}
                        </LinkButton>
                    ) : (
                        canAdminister && addButton('confluence', t('enterpriseIntegrations.confluence.addSpaceMapping'))
                    )
                }
            >
                <AddDialog
                    open={adding === 'confluence'}
                    onOpenChange={closeAddDialog}
                    title={t('enterpriseIntegrations.confluence.addSpaceMapping')}
                    description={t('enterpriseIntegrations.confluence.spaceMappingsDesc')}
                    onSubmit={addConfluenceMapping}
                >
                    <SettingsField
                        id="confluence-mapping-instance"
                        label={t('enterpriseIntegrations.confluence.instanceLabel')}
                    >
                        <Select value={confInstanceId} onValueChange={setConfInstanceId}>
                            <SelectTrigger id="confluence-mapping-instance">
                                <SelectValue placeholder={t('enterpriseIntegrations.confluence.instanceLabel')} />
                            </SelectTrigger>
                            <SelectContent>
                                {confluenceInstances.map((inst) => (
                                    <SelectItem key={inst.id} value={String(inst.id)}>
                                        {inst.name}
                                    </SelectItem>
                                ))}
                            </SelectContent>
                        </Select>
                    </SettingsField>
                    <SettingsField id="confluence-mapping-key" label={t('enterpriseIntegrations.confluence.spaceKey')}>
                        <Input
                            id="confluence-mapping-key"
                            value={confSpaceKey}
                            onChange={(e) => setConfSpaceKey(e.target.value)}
                            required
                        />
                    </SettingsField>
                    <SettingsField
                        id="confluence-mapping-name"
                        label={t('enterpriseIntegrations.confluence.spaceName')}
                    >
                        <Input
                            id="confluence-mapping-name"
                            value={confSpaceName}
                            onChange={(e) => setConfSpaceName(e.target.value)}
                        />
                    </SettingsField>
                </AddDialog>
                {confluenceSpaceMappings.length === 0 ? (
                    <SettingsEmpty>
                        {confluenceInstances.length === 0
                            ? t('projects.toolchain.setupConfluenceInstanceHint')
                            : t('enterpriseIntegrations.confluence.noSpaceMappings')}
                    </SettingsEmpty>
                ) : (
                    <SettingsRows>
                        {confluenceSpaceMappings.map((m) => (
                            <SettingsRow
                                key={m.id}
                                icon={BookOpen}
                                title={m.space_name || m.space_key}
                                description={<span className="font-mono">{m.space_key}</span>}
                                actions={
                                    canAdminister &&
                                    removeButton(
                                        `/projects/${project.id}/confluence/space-mappings/${m.id}`,
                                        m.space_name || m.space_key,
                                    )
                                }
                            />
                        ))}
                    </SettingsRows>
                )}
            </SettingsCard>

            <SettingsCard
                title={t('enterpriseIntegrations.ciAlerts.title')}
                description={t('enterpriseIntegrations.ciAlerts.subtitle')}
                action={canAdminister && addButton('receiver', t('enterpriseIntegrations.ciAlerts.addReceiver'))}
            >
                <AddDialog
                    open={adding === 'receiver'}
                    onOpenChange={closeAddDialog}
                    title={t('enterpriseIntegrations.ciAlerts.addReceiver')}
                    description={t('enterpriseIntegrations.ciAlerts.subtitle')}
                    onSubmit={addProjectReceiver}
                >
                    <SettingsField id="receiver-kind" label={t('enterpriseIntegrations.ciAlerts.kind')}>
                        <Select
                            value={recKind}
                            onValueChange={(v) => {
                                const k = v as 'ci' | 'alert';
                                setRecKind(k);
                                setRecProvider(k === 'ci' ? 'jenkins' : 'sentry');
                            }}
                        >
                            <SelectTrigger id="receiver-kind">
                                <SelectValue />
                            </SelectTrigger>
                            <SelectContent>
                                <SelectItem value="alert">{t('enterpriseIntegrations.ciAlerts.kindAlert')}</SelectItem>
                                <SelectItem value="ci">{t('enterpriseIntegrations.ciAlerts.kindCi')}</SelectItem>
                            </SelectContent>
                        </Select>
                    </SettingsField>
                    <SettingsField id="receiver-provider" label={t('enterpriseIntegrations.ciAlerts.provider')}>
                        <Select value={recProvider} onValueChange={setRecProvider}>
                            <SelectTrigger id="receiver-provider">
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
                    </SettingsField>
                    <SettingsField id="receiver-name" label={t('enterpriseIntegrations.ciAlerts.name')}>
                        <Input
                            id="receiver-name"
                            value={recName}
                            onChange={(e) => setRecName(e.target.value)}
                            required
                        />
                    </SettingsField>
                </AddDialog>
                {ciAlertReceivers.length === 0 ? (
                    <SettingsEmpty>{t('enterpriseIntegrations.ciAlerts.empty')}</SettingsEmpty>
                ) : (
                    <SettingsRows>
                        {ciAlertReceivers.map((rec) => (
                            <SettingsRow
                                key={rec.id}
                                icon={rec.kind === 'ci' ? Activity : ShieldAlert}
                                title={rec.name}
                                meta={
                                    <span className="text-xs font-normal text-[var(--text-muted)]">
                                        {t(
                                            rec.kind === 'ci'
                                                ? 'integrations.connections.kindCi'
                                                : 'integrations.connections.kindAlert',
                                        )}
                                        {' · '}
                                        {providerName(rec.provider, rec.kind)}
                                    </span>
                                }
                                description={<span className="font-mono">{rec.webhook_url}</span>}
                                actions={
                                    canAdminister &&
                                    removeButton(`/projects/${project.id}/ci-alert-receivers/${rec.id}`, rec.name)
                                }
                            />
                        ))}
                    </SettingsRows>
                )}
            </SettingsCard>

            <SettingsCard
                title={t('enterpriseIntegrations.chatops.projectChannelsTitle')}
                description={t('enterpriseIntegrations.chatops.projectChannelsDesc')}
                action={
                    chatConnections.length === 0 ? (
                        <LinkButton href="/admin/integrations?tab=chatops">
                            {t('projects.toolchain.connectChatConnection')}
                        </LinkButton>
                    ) : (
                        canAdminister && addButton('chat', t('enterpriseIntegrations.chatops.addChannel'))
                    )
                }
            >
                <AddDialog
                    open={adding === 'chat'}
                    onOpenChange={closeAddDialog}
                    title={t('enterpriseIntegrations.chatops.addChannel')}
                    description={t('enterpriseIntegrations.chatops.projectChannelsDesc')}
                    onSubmit={addChatChannel}
                >
                    <SettingsField id="chat-connection" label={t('enterpriseIntegrations.chatops.connectionLabel')}>
                        <Select value={chatConnId} onValueChange={setChatConnId}>
                            <SelectTrigger id="chat-connection">
                                <SelectValue placeholder={t('enterpriseIntegrations.chatops.connectionLabel')} />
                            </SelectTrigger>
                            <SelectContent>
                                {chatConnections.map((c) => (
                                    <SelectItem key={c.id} value={String(c.id)}>
                                        {c.name}
                                    </SelectItem>
                                ))}
                            </SelectContent>
                        </Select>
                    </SettingsField>
                    <SettingsField id="chat-channel-id" label={t('enterpriseIntegrations.chatops.channelId')}>
                        <Input
                            id="chat-channel-id"
                            value={chatChannelId}
                            onChange={(e) => setChatChannelId(e.target.value)}
                            required
                        />
                    </SettingsField>
                    <SettingsField id="chat-channel-name" label={t('enterpriseIntegrations.chatops.channelName')}>
                        <Input
                            id="chat-channel-name"
                            value={chatChannelName}
                            onChange={(e) => setChatChannelName(e.target.value)}
                        />
                    </SettingsField>
                </AddDialog>
                {chatProjectChannels.length === 0 ? (
                    <SettingsEmpty>
                        {chatConnections.length === 0
                            ? t('projects.toolchain.setupChatConnectionHint')
                            : t('enterpriseIntegrations.chatops.noChannels')}
                    </SettingsEmpty>
                ) : (
                    <SettingsRows>
                        {chatProjectChannels.map((ch) => (
                            <SettingsRow
                                key={ch.id}
                                icon={MessageSquare}
                                title={ch.channel_name}
                                description={<span className="font-mono">{ch.channel_id}</span>}
                                actions={
                                    canAdminister &&
                                    removeButton(`/projects/${project.id}/chat-channels/${ch.id}`, ch.channel_name)
                                }
                            />
                        ))}
                    </SettingsRows>
                )}
            </SettingsCard>

            <ConfirmDialog
                open={syncTarget !== null}
                onOpenChange={(open) => {
                    if (!open) setSyncTarget(null);
                }}
                title={t('enterpriseIntegrations.gitlab.issueSyncConfirmTitle')}
                description={t('enterpriseIntegrations.gitlab.issueSyncConfirmDesc', {
                    repo: syncTarget?.path_with_namespace ?? '',
                })}
                confirmLabel={t('enterpriseIntegrations.gitlab.issueSyncConfirm')}
                cancelLabel={t('common.cancel')}
                onConfirm={() => {
                    if (syncTarget) setIssueSync(syncTarget, true);
                    setSyncTarget(null);
                }}
            />

            <ConfirmDialog
                open={removeTarget !== null}
                onOpenChange={(open) => {
                    if (!open) setRemoveTarget(null);
                }}
                title={`${t('common.delete')}: ${removeTarget?.name ?? ''}`}
                description={t('common.confirmDeleteDesc')}
                confirmLabel={t('common.delete')}
                cancelLabel={t('common.cancel')}
                destructive
                onConfirm={() => {
                    if (!removeTarget) return;
                    router.delete(removeTarget.url, { preserveScroll: true, onError: showInertiaError });
                    setRemoveTarget(null);
                }}
            />
        </div>
    );
}
