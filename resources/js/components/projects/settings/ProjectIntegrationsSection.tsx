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
import { useState } from 'react';
import { toast } from 'sonner';
import { GitLabRepoPicker } from '@/components/projects/settings/GitLabRepoPicker';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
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

    const activeDevCount = devIntegrations.filter((d) => d.is_active).length + gitlabRepoMappings.length;

    return (
        <div className="space-y-6" data-testid="project-enterprise-integrations">
            {/* Jira-style Toolchain Lifecycle Overview */}
            <div className="grid gap-3 sm:grid-cols-2 lg:grid-cols-4" data-testid="project-toolchain-overview">
                <Card>
                    <CardContent className="space-y-1.5 pt-4">
                        <div className="flex items-center justify-between">
                            <BookOpen className="size-4 text-[var(--accent-fg)]" />
                            <Badge
                                variant={confluenceSpaceMappings.length > 0 ? 'success' : 'outline'}
                                className="text-[10px]"
                            >
                                {confluenceSpaceMappings.length > 0
                                    ? `${confluenceSpaceMappings.length} ${t('projects.toolchain.connected')}`
                                    : t('projects.toolchain.available')}
                            </Badge>
                        </div>
                        <p className="text-xs font-semibold text-[var(--text-primary)]">
                            {t('projects.toolchain.docsTitle')}
                        </p>
                        <p className="text-[11px] text-[var(--text-muted)]">{t('projects.toolchain.docsDesc')}</p>
                        <Link
                            href={`/projects/${project.id}/confluence`}
                            className="inline-flex items-center gap-1 pt-1 text-[11px] font-medium text-[var(--accent-fg)] hover:underline"
                        >
                            <span>{t('projects.toolchain.viewPages')}</span>
                            <ExternalLink className="size-3" />
                        </Link>
                    </CardContent>
                </Card>

                <Card>
                    <CardContent className="space-y-1.5 pt-4">
                        <div className="flex items-center justify-between">
                            <GitBranch className="size-4 text-[var(--accent-fg)]" />
                            <Badge variant={activeDevCount > 0 ? 'success' : 'outline'} className="text-[10px]">
                                {activeDevCount > 0
                                    ? `${activeDevCount} ${t('projects.toolchain.connected')}`
                                    : t('projects.toolchain.available')}
                            </Badge>
                        </div>
                        <p className="text-xs font-semibold text-[var(--text-primary)]">
                            {t('projects.toolchain.scmTitle')}
                        </p>
                        <p className="text-[11px] text-[var(--text-muted)]">{t('projects.toolchain.scmDesc')}</p>
                        <div className="flex flex-wrap items-center gap-3 pt-1">
                            <Link
                                href={`/projects/${project.id}/development`}
                                className="inline-flex items-center gap-1 text-[11px] font-medium text-[var(--accent-fg)] hover:underline"
                            >
                                <span>{t('projects.toolchain.viewCode')}</span>
                                <ExternalLink className="size-3" />
                            </Link>
                            <Link
                                href="/admin/integrations?tab=git"
                                className="inline-flex items-center gap-1 text-[11px] font-medium text-[var(--text-secondary)] hover:text-[var(--accent-fg)] hover:underline"
                            >
                                <span>{t('projects.toolchain.manageGitWebhooks')}</span>
                                <ExternalLink className="size-3" />
                            </Link>
                        </div>
                    </CardContent>
                </Card>

                <Card>
                    <CardContent className="space-y-1.5 pt-4">
                        <div className="flex items-center justify-between">
                            <ShieldAlert className="size-4 text-[var(--accent-fg)]" />
                            <Badge
                                variant={ciAlertReceivers.length > 0 ? 'success' : 'outline'}
                                className="text-[10px]"
                            >
                                {ciAlertReceivers.length > 0
                                    ? `${ciAlertReceivers.length} ${t('projects.toolchain.connected')}`
                                    : t('projects.toolchain.available')}
                            </Badge>
                        </div>
                        <p className="text-xs font-semibold text-[var(--text-primary)]">
                            {t('projects.toolchain.ciIncidentsTitle')}
                        </p>
                        <p className="text-[11px] text-[var(--text-muted)]">
                            {t('projects.toolchain.ciIncidentsDesc')}
                        </p>
                        <Link
                            href={`/projects/${project.id}/deployments`}
                            className="inline-flex items-center gap-1 pt-1 text-[11px] font-medium text-[var(--accent-fg)] hover:underline"
                        >
                            <span>{t('projects.toolchain.viewDeployments')}</span>
                            <ExternalLink className="size-3" />
                        </Link>
                    </CardContent>
                </Card>

                <Card>
                    <CardContent className="space-y-1.5 pt-4">
                        <div className="flex items-center justify-between">
                            <MessageSquare className="size-4 text-[var(--accent-fg)]" />
                            <Badge
                                variant={chatProjectChannels.length > 0 ? 'success' : 'outline'}
                                className="text-[10px]"
                            >
                                {chatProjectChannels.length > 0
                                    ? `${chatProjectChannels.length} ${t('projects.toolchain.connected')}`
                                    : t('projects.toolchain.available')}
                            </Badge>
                        </div>
                        <p className="text-xs font-semibold text-[var(--text-primary)]">
                            {t('projects.toolchain.chatTitle')}
                        </p>
                        <p className="text-[11px] text-[var(--text-muted)]">{t('projects.toolchain.chatDesc')}</p>
                        <Link
                            href="/admin/integrations"
                            className="inline-flex items-center gap-1 pt-1 text-[11px] font-medium text-[var(--accent-fg)] hover:underline"
                        >
                            <span>{t('projects.toolchain.orgIntegrations')}</span>
                            <ExternalLink className="size-3" />
                        </Link>
                    </CardContent>
                </Card>
            </div>

            {/* Organization-wide webhooks; this project's own repositories are in the GitLab card */}
            {(devIntegrations.length > 0 || gitlabRepoMappings.length === 0) && (
                <Card data-testid="project-git-webhooks-card">
                    <CardHeader className="flex flex-row flex-wrap items-start justify-between gap-3">
                        <div className="space-y-1">
                            <CardTitle className="flex items-center gap-2 text-base">
                                <Webhook className="size-4 text-[var(--accent-fg)]" />
                                <span>{t('projects.toolchain.gitWebhooksTitle')}</span>
                            </CardTitle>
                            <CardDescription>{t('projects.toolchain.gitWebhooksDesc')}</CardDescription>
                        </div>
                        <Button asChild size="sm" variant="outline" className="h-8 shrink-0 gap-1.5 text-xs">
                            <Link href="/admin/integrations?tab=git">
                                <span>{t('projects.toolchain.manageGitWebhooks')}</span>
                                <ExternalLink className="size-3.5" />
                            </Link>
                        </Button>
                    </CardHeader>
                    <CardContent>
                        {devIntegrations.length === 0 ? (
                            <div className="flex flex-wrap items-center justify-between gap-3 rounded-lg border border-dashed border-[var(--border-default)] bg-[var(--bg-surface)] px-3.5 py-3 text-xs">
                                <p className="text-[var(--text-muted)]">{t('projects.toolchain.gitWebhooksEmpty')}</p>
                                <Button asChild size="sm" className="h-8 shrink-0 gap-1.5 text-xs">
                                    <Link href="/admin/integrations?tab=git">
                                        <Plus className="size-3.5" />
                                        <span>{t('projects.toolchain.manageGitWebhooks')}</span>
                                    </Link>
                                </Button>
                            </div>
                        ) : (
                            <div className="divide-y divide-[var(--border-subtle)] text-xs">
                                {devIntegrations.map((di) => (
                                    <div key={di.id} className="flex flex-wrap items-center justify-between gap-2 py-2">
                                        <div className="flex min-w-0 flex-wrap items-center gap-2">
                                            <Badge variant="outline" className="text-[10px] uppercase">
                                                {di.provider}
                                            </Badge>
                                            <span className="font-semibold text-[var(--text-primary)]">{di.name}</span>
                                            <span className="font-mono text-[11px] text-[var(--text-muted)]">
                                                {di.repo_filter || t('projects.toolchain.allRepos')}
                                            </span>
                                        </div>
                                        <Badge variant={di.is_active ? 'success' : 'default'} className="text-[10px]">
                                            {di.is_active
                                                ? t('projects.toolchain.statusActive')
                                                : t('projects.toolchain.statusPaused')}
                                        </Badge>
                                    </div>
                                ))}
                            </div>
                        )}
                    </CardContent>
                </Card>
            )}

            <div className="grid gap-6 lg:grid-cols-2">
                {/* Confluence Space Mapping */}
                <Card>
                    <CardHeader>
                        <CardTitle className="flex items-center gap-2 text-base">
                            <BookOpen className="size-4 text-[var(--accent-fg)]" />
                            <span>{t('enterpriseIntegrations.confluence.spaceMappingsTitle')}</span>
                        </CardTitle>
                        <CardDescription>{t('enterpriseIntegrations.confluence.spaceMappingsDesc')}</CardDescription>
                    </CardHeader>
                    <CardContent className="space-y-3">
                        {confluenceInstances.length === 0 ? (
                            <div className="flex flex-wrap items-center justify-between gap-3 rounded-lg border border-dashed border-[var(--border-default)] bg-[var(--bg-surface)] px-3.5 py-3 text-xs">
                                <p className="text-[var(--text-muted)]">
                                    {t('projects.toolchain.setupConfluenceInstanceHint')}
                                </p>
                                <Button asChild size="sm" variant="outline" className="h-8 shrink-0 gap-1.5 text-xs">
                                    <Link href="/admin/integrations?tab=confluence">
                                        <span>{t('projects.toolchain.connectConfluenceInstance')}</span>
                                        <ExternalLink className="size-3.5" />
                                    </Link>
                                </Button>
                            </div>
                        ) : (
                            canAdminister && (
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
                                            <Plus className="size-3.5" />
                                        </Button>
                                    </div>
                                </form>
                            )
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
                                                <Trash2 className="size-3.5" />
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
                            <GitBranch className="size-4 text-[var(--accent-fg)]" />
                            <span>{t('enterpriseIntegrations.gitlab.repoMappingsTitle')}</span>
                        </CardTitle>
                        <CardDescription>{t('enterpriseIntegrations.gitlab.repoMappingsDesc')}</CardDescription>
                    </CardHeader>
                    <CardContent className="space-y-3">
                        {gitlabInstances.length === 0 ? (
                            <div className="flex flex-wrap items-center justify-between gap-3 rounded-lg border border-dashed border-[var(--border-default)] bg-[var(--bg-surface)] px-3.5 py-3 text-xs">
                                <p className="text-[var(--text-muted)]">
                                    {t('projects.toolchain.setupGitlabInstanceHint')}
                                </p>
                                <Button asChild size="sm" variant="outline" className="h-8 shrink-0 gap-1.5 text-xs">
                                    <Link href="/admin/integrations?tab=gitlab">
                                        <span>{t('projects.toolchain.connectGitlabInstance')}</span>
                                        <ExternalLink className="size-3.5" />
                                    </Link>
                                </Button>
                            </div>
                        ) : (
                            canAdminister && (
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
                                        <div className="col-span-full min-w-0 space-y-1">
                                            <div className="flex items-center gap-1.5">
                                                <Input
                                                    value={glRepoPath}
                                                    onChange={(e) => handleGlRepoPathChange(e.target.value)}
                                                    placeholder={t('enterpriseIntegrations.gitlab.pathWithNamespace')}
                                                    className="h-8 min-w-0 flex-1 text-xs"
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
                                                <p className="truncate font-mono text-[11px] text-[var(--accent-fg)]">
                                                    → {normalizedGlRepoPath}
                                                </p>
                                            )}
                                        </div>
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
                                            <Plus className="mr-1 size-3.5" />
                                            {t('enterpriseIntegrations.gitlab.addRepoMapping')}
                                        </Button>
                                    </div>
                                </form>
                            )
                        )}
                        {gitlabRepoMappings.length === 0 ? (
                            <p className="text-xs text-[var(--text-muted)]">
                                {t('enterpriseIntegrations.gitlab.noRepoMappings')}
                            </p>
                        ) : (
                            <div className="divide-y divide-[var(--border-subtle)] text-xs">
                                {gitlabRepoMappings.map((rm) => (
                                    <div key={rm.id} className="flex flex-wrap items-center justify-between gap-2 py-2">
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
                                                        <Webhook className="mr-1 size-3" />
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
                                                        <Webhook className="mr-1 size-3" />
                                                        {t('enterpriseIntegrations.gitlab.registerWebhook')}
                                                    </Button>
                                                )}
                                                <Button
                                                    type="button"
                                                    size="sm"
                                                    variant="outline"
                                                    className="h-7 text-[11px]"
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
                                                    <Trash2 className="size-3.5" />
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
                            <MessageSquare className="size-4 text-[var(--accent-fg)]" />
                            <span>{t('enterpriseIntegrations.chatops.projectChannelsTitle')}</span>
                        </CardTitle>
                        <CardDescription>{t('enterpriseIntegrations.chatops.projectChannelsDesc')}</CardDescription>
                    </CardHeader>
                    <CardContent className="space-y-3">
                        {chatConnections.length === 0 ? (
                            <div className="flex flex-wrap items-center justify-between gap-3 rounded-lg border border-dashed border-[var(--border-default)] bg-[var(--bg-surface)] px-3.5 py-3 text-xs">
                                <p className="text-[var(--text-muted)]">
                                    {t('projects.toolchain.setupChatConnectionHint')}
                                </p>
                                <Button asChild size="sm" variant="outline" className="h-8 shrink-0 gap-1.5 text-xs">
                                    <Link href="/admin/integrations?tab=chatops">
                                        <span>{t('projects.toolchain.connectChatConnection')}</span>
                                        <ExternalLink className="size-3.5" />
                                    </Link>
                                </Button>
                            </div>
                        ) : (
                            canAdminister && (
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
                                            <Plus className="size-3.5" />
                                        </Button>
                                    </div>
                                </form>
                            )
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
                                                    router.delete(`/projects/${project.id}/chat-channels/${ch.id}`, {
                                                        preserveScroll: true,
                                                        onError: showInertiaError,
                                                    })
                                                }
                                            >
                                                <Trash2 className="size-3.5" />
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
                            <Activity className="size-4 text-[var(--accent-fg)]" />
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
                                        <Plus className="size-3.5" />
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
                                                <Trash2 className="size-3.5" />
                                            </Button>
                                        )}
                                    </div>
                                ))}
                            </div>
                        )}
                    </CardContent>
                </Card>
            </div>
        </div>
    );
}
