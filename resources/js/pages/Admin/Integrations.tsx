import { Head, router, useForm } from '@inertiajs/react';
import {
    Activity,
    Blocks,
    BookOpen,
    Check,
    Copy,
    FileText,
    GitBranch,
    GitMerge,
    Globe,
    KeyRound,
    Mail,
    MessageSquare,
    Plus,
    RefreshCw,
    Server,
    Trash2,
} from 'lucide-react';
import { type FormEvent, useEffect, useState } from 'react';
import { EmptyState } from '@/components/empty/EmptyState';
import { CatalogAndAppsTab } from '@/components/integrations/CatalogAndAppsTab';
import { ChatOpsTab } from '@/components/integrations/ChatOpsTab';
import { CiAlertsTab } from '@/components/integrations/CiAlertsTab';
import { ConfluenceTab } from '@/components/integrations/ConfluenceTab';
import { DirectoryTab } from '@/components/integrations/DirectoryTab';
import { GitLabTab } from '@/components/integrations/GitLabTab';
import { JiraArchiveImporter } from '@/components/integrations/JiraArchiveImporter';
import { LogsTab } from '@/components/integrations/LogsTab';
import { MailIngestTab } from '@/components/integrations/MailIngestTab';
import { OAuthAppsTab } from '@/components/integrations/OAuthAppsTab';
import { OidcSsoTab } from '@/components/integrations/OidcSsoTab';
import { OrganizationDomainsCard } from '@/components/integrations/OrganizationDomainsCard';
import {
    AlertDialog,
    AlertDialogAction,
    AlertDialogCancel,
    AlertDialogContent,
    AlertDialogDescription,
    AlertDialogFooter,
    AlertDialogHeader,
    AlertDialogTitle,
} from '@/components/ui/alert-dialog';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Switch } from '@/components/ui/switch';
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs';
import { useTranslation } from '@/i18n';
import { OrgAdminLayout } from '@/layouts/OrgAdminLayout';
import type { DevIntegrationDto, DevProvider } from '@/types/automation';
import type {
    DirectoryConfigDto,
    IntegrationDeliveryLogDto,
    LdapEnvStatusDto,
    OauthAppDto,
    OidcProviderDto,
    OrganizationDomainDto,
    PluginDescriptor,
    PluginInstallationDto,
    PluginSyncLogDto,
} from '@/types/integrations';
import type {
    AlertIncidentDto,
    ChatConnectionDto,
    CiAlertReceiverDto,
    ConfluenceEnvDefaultsDto,
    ConfluenceInstanceDto,
    GitLabEnvDefaultsDto,
    GitLabInstanceDto,
    MailIngestConfigDto,
} from '@/types/enterprise-integrations';
import type { ImportJobDto } from '@/types/automation';
import type { Organization, Project } from '@/types/org';
import SyncWizard from './SyncWizard';

const VALID_TABS = new Set([
    'marketplace',
    'directory',
    'oidc',
    'oauth',
    'confluence',
    'gitlab',
    'sync',
    'chatops',
    'mail',
    'ci_alerts',
    'git',
    'logs',
]);

function getInitialTab(): string {
    if (typeof window === 'undefined') return 'marketplace';
    const param = new URLSearchParams(window.location.search).get('tab');
    return param && VALID_TABS.has(param) ? param : 'marketplace';
}

export default function AdminIntegrations({
    organization,
    orgLoginUrl,
    organizationDomains = [],
    integrations,
    catalog = [],
    installations = [],
    directoryConfigs = [],
    oidcProviders = [],
    oauthApps = [],
    syncLogs = [],
    deliveryLogs = [],
    projects = [],
    ldapEnvStatus = null,
    ldapEnvDefaults = null,
    confluenceInstances = [],
    confluenceEnvDefaults = null,
    gitlabInstances = [],
    gitlabEnvDefaults = null,
    chatConnections = [],
    mailIngestConfigs = [],
    ciAlertReceivers = [],
    alertIncidents = [],
    jiraArchiveEnabled = false,
    importJobs = [],
}: {
    organization: Organization;
    orgLoginUrl?: string;
    organizationDomains?: OrganizationDomainDto[];
    integrations: DevIntegrationDto[];
    catalog?: PluginDescriptor[];
    installations?: PluginInstallationDto[];
    directoryConfigs?: DirectoryConfigDto[];
    oidcProviders?: OidcProviderDto[];
    oauthApps?: OauthAppDto[];
    syncLogs?: PluginSyncLogDto[];
    deliveryLogs?: IntegrationDeliveryLogDto[];
    projects?: Project[];
    ldapEnvStatus?: LdapEnvStatusDto | null;
    ldapEnvDefaults?: LdapEnvStatusDto | null;
    confluenceInstances?: ConfluenceInstanceDto[];
    confluenceEnvDefaults?: ConfluenceEnvDefaultsDto | null;
    gitlabInstances?: GitLabInstanceDto[];
    gitlabEnvDefaults?: GitLabEnvDefaultsDto | null;
    chatConnections?: ChatConnectionDto[];
    mailIngestConfigs?: MailIngestConfigDto[];
    ciAlertReceivers?: CiAlertReceiverDto[];
    alertIncidents?: AlertIncidentDto[];
    jiraArchiveEnabled?: boolean;
    importJobs?: ImportJobDto[];
}) {
    const { t, locale } = useTranslation();
    const vi = locale === 'vi';
    const [activeTab, setActiveTab] = useState<string>(getInitialTab);
    const [copiedId, setCopiedId] = useState<number | null>(null);
    const [showForm, setShowForm] = useState(integrations.length === 0);
    const [deleteTarget, setDeleteTarget] = useState<DevIntegrationDto | null>(null);

    const tabHeaderMeta: Record<string, { title: string; subtitle: string; icon: typeof Blocks }> = {
        marketplace: {
            title: t('integrations.hub.tabMarketplace'),
            subtitle: t('integrations.hub.subtitle'),
            icon: Blocks,
        },
        sync: {
            title: vi ? 'Đồng bộ & Nhập dữ liệu (Sync)' : 'Sync & Data Import',
            subtitle: vi
                ? 'Kết nối, ánh xạ và đồng bộ dự án, công việc từ Redmine, Jira và các công cụ bên ngoài.'
                : 'Connect, map, and sync projects and issues from Redmine, Jira, and external trackers.',
            icon: RefreshCw,
        },
        directory: {
            title: t('integrations.hub.tabDirectory'),
            subtitle: vi
                ? 'Đồng bộ người dùng và nhóm từ máy chủ LDAP / Active Directory.'
                : 'Sync users and groups from LDAP or Active Directory servers.',
            icon: Server,
        },
        oidc: {
            title: t('integrations.hub.tabOidc'),
            subtitle: vi
                ? 'Cấu hình đăng nhập một lần (SSO) qua OpenID Connect và tên miền tổ chức.'
                : 'Configure OpenID Connect Single Sign-On and verified organization domains.',
            icon: Globe,
        },
        oauth: {
            title: t('integrations.hub.tabOAuth'),
            subtitle: vi
                ? 'Quản lý ứng dụng OAuth 2.0 được phép truy cập API Compasify.'
                : 'Manage OAuth 2.0 applications authorized to access the Compasify API.',
            icon: KeyRound,
        },
        confluence: {
            title: t('enterpriseIntegrations.hub.tabConfluence'),
            subtitle: vi
                ? 'Kết nối không gian tài liệu Confluence Wiki với dự án.'
                : 'Connect Confluence Wiki spaces with your organization projects.',
            icon: BookOpen,
        },
        gitlab: {
            title: t('enterpriseIntegrations.hub.tabGitlab'),
            subtitle: vi
                ? 'Liên kết kho mã nguồn, merge request và pipeline CI từ GitLab.'
                : 'Link GitLab repositories, merge requests, and CI pipelines.',
            icon: GitMerge,
        },
        chatops: {
            title: t('enterpriseIntegrations.hub.tabChatops'),
            subtitle: vi
                ? 'Kết nối Slack, Microsoft Teams hoặc hệ thống chat nội bộ để nhận thông báo.'
                : 'Connect Slack, Microsoft Teams, or chat channels for notifications and actions.',
            icon: MessageSquare,
        },
        mail: {
            title: t('enterpriseIntegrations.hub.tabMail'),
            subtitle: vi
                ? 'Tự động tạo hoặc cập nhật công việc từ email gửi đến.'
                : 'Automatically create and update issues from incoming email.',
            icon: Mail,
        },
        ci_alerts: {
            title: t('enterpriseIntegrations.hub.tabCiAlerts'),
            subtitle: vi
                ? 'Tiếp nhận cảnh báo CI/CD và sự cố vận hành để theo dõi tập trung.'
                : 'Receive CI/CD alerts and operational incidents in one place.',
            icon: Activity,
        },
        git: {
            title: t('integrations.hub.tabGit'),
            subtitle: vi
                ? 'Cấu hình webhook Git và tự động chuyển trạng thái công việc theo commit/PR.'
                : 'Configure Git webhooks and smart issue transitions from commits and pull requests.',
            icon: GitBranch,
        },
        logs: {
            title: t('integrations.hub.tabLogs'),
            subtitle: vi
                ? 'Theo dõi lịch sử đồng bộ, nhật ký webhook và hoạt động của ứng dụng.'
                : 'Inspect sync logs, webhook deliveries, and app execution activity.',
            icon: FileText,
        },
    };
    const currentHeader = tabHeaderMeta[activeTab] ?? tabHeaderMeta.marketplace;
    const HeaderIcon = currentHeader.icon;

    useEffect(() => {
        function handlePopState() {
            setActiveTab(getInitialTab());
        }
        window.addEventListener('popstate', handlePopState);
        return () => window.removeEventListener('popstate', handlePopState);
    }, []);

    const selectTab = (tab: string) => {
        setActiveTab(tab);
        if (typeof window !== 'undefined') {
            const url = new URL(window.location.href);
            url.searchParams.set('tab', tab);
            window.history.replaceState(window.history.state, '', url.toString());
        }
    };

    const resolvedEnvDefaults = ldapEnvDefaults ?? ldapEnvStatus ?? null;

    const form = useForm<{
        provider: DevProvider;
        name: string;
        webhook_secret: string;
        api_token: string;
        repo_filter: string;
        smart_transitions_enabled: boolean;
        is_active: boolean;
    }>({
        provider: 'github',
        name: '',
        webhook_secret: '',
        api_token: '',
        repo_filter: '',
        smart_transitions_enabled: true,
        is_active: true,
    });

    const submit = (e: FormEvent) => {
        e.preventDefault();
        form.post('/admin/integrations', {
            preserveScroll: true,
            onSuccess: () => {
                form.reset('name', 'webhook_secret', 'api_token', 'repo_filter');
                setShowForm(false);
            },
        });
    };

    const toggleSmartTransitions = (item: DevIntegrationDto) => {
        router.patch(
            `/admin/integrations/${item.id}`,
            { smart_transitions_enabled: !item.smart_transitions_enabled },
            { preserveScroll: true },
        );
    };

    const toggleActive = (item: DevIntegrationDto) => {
        router.patch(`/admin/integrations/${item.id}`, { is_active: !item.is_active }, { preserveScroll: true });
    };

    const confirmRemove = () => {
        if (!deleteTarget) return;
        router.delete(`/admin/integrations/${deleteTarget.id}`, {
            preserveScroll: true,
            onFinish: () => setDeleteTarget(null),
        });
    };

    const copyUrl = async (item: DevIntegrationDto) => {
        try {
            await navigator.clipboard.writeText(item.webhook_url);
            setCopiedId(item.id);
            setTimeout(() => setCopiedId((prev) => (prev === item.id ? null : prev)), 2000);
        } catch {
            // Clipboard may be unavailable in insecure contexts
        }
    };

    return (
        <OrgAdminLayout activeIntegrationTab={activeTab} onSelectIntegrationTab={selectTab}>
            <Head title={currentHeader.title} />
            <div className="space-y-6" data-testid="admin-integrations-page">
                <div className="flex flex-wrap items-center justify-between gap-3 border-b border-[var(--border-subtle)] pb-5">
                    <div>
                        <h1 className="flex items-center gap-2 text-xl font-semibold tracking-tight text-[var(--text-primary)]">
                            <HeaderIcon className="h-5 w-5 text-[var(--accent-fg)]" />
                            <span>{currentHeader.title}</span>
                        </h1>
                        <p className="mt-1 text-sm text-[var(--text-muted)]">{currentHeader.subtitle}</p>
                    </div>
                </div>

                <Tabs value={activeTab} onValueChange={selectTab} className="w-full">
                    <TabsList className="flex h-auto w-full flex-wrap justify-start gap-1 md:hidden">
                        <TabsTrigger value="marketplace" className="gap-1.5 text-xs" data-testid="hub-tab-marketplace">
                            <Blocks className="h-3.5 w-3.5" />
                            <span>{t('integrations.hub.tabMarketplace')}</span>
                        </TabsTrigger>
                        <TabsTrigger value="sync" className="gap-1.5 text-xs" data-testid="hub-tab-sync">
                            Sync
                        </TabsTrigger>
                        <TabsTrigger value="directory" className="gap-1.5 text-xs" data-testid="hub-tab-directory">
                            <Server className="h-3.5 w-3.5" />
                            <span>{t('integrations.hub.tabDirectory')}</span>
                        </TabsTrigger>
                        <TabsTrigger value="oidc" className="gap-1.5 text-xs" data-testid="hub-tab-oidc">
                            <Globe className="h-3.5 w-3.5" />
                            <span>{t('integrations.hub.tabOidc')}</span>
                        </TabsTrigger>
                        <TabsTrigger value="oauth" className="gap-1.5 text-xs" data-testid="hub-tab-oauth">
                            <KeyRound className="h-3.5 w-3.5" />
                            <span>{t('integrations.hub.tabOAuth')}</span>
                        </TabsTrigger>
                        <TabsTrigger value="confluence" className="gap-1.5 text-xs" data-testid="hub-tab-confluence">
                            <BookOpen className="h-3.5 w-3.5" />
                            <span>{t('enterpriseIntegrations.hub.tabConfluence')}</span>
                        </TabsTrigger>
                        <TabsTrigger value="gitlab" className="gap-1.5 text-xs" data-testid="hub-tab-gitlab">
                            <GitMerge className="h-3.5 w-3.5" />
                            <span>{t('enterpriseIntegrations.hub.tabGitlab')}</span>
                        </TabsTrigger>
                        <TabsTrigger value="chatops" className="gap-1.5 text-xs" data-testid="hub-tab-chatops">
                            <MessageSquare className="h-3.5 w-3.5" />
                            <span>{t('enterpriseIntegrations.hub.tabChatops')}</span>
                        </TabsTrigger>
                        <TabsTrigger value="mail" className="gap-1.5 text-xs" data-testid="hub-tab-mail">
                            <Mail className="h-3.5 w-3.5" />
                            <span>{t('enterpriseIntegrations.hub.tabMail')}</span>
                        </TabsTrigger>
                        <TabsTrigger value="ci_alerts" className="gap-1.5 text-xs" data-testid="hub-tab-ci-alerts">
                            <Activity className="h-3.5 w-3.5" />
                            <span>{t('enterpriseIntegrations.hub.tabCiAlerts')}</span>
                        </TabsTrigger>
                        <TabsTrigger value="git" className="gap-1.5 text-xs" data-testid="hub-tab-git">
                            <GitBranch className="h-3.5 w-3.5" />
                            <span>{t('integrations.hub.tabGit')}</span>
                        </TabsTrigger>
                        <TabsTrigger value="logs" className="gap-1.5 text-xs" data-testid="hub-tab-logs">
                            <FileText className="h-3.5 w-3.5" />
                            <span>{t('integrations.hub.tabLogs')}</span>
                        </TabsTrigger>
                    </TabsList>

                    <TabsContent value="marketplace">
                        <CatalogAndAppsTab
                            org={organization.id}
                            catalog={catalog}
                            installations={installations}
                            projects={projects}
                            onManagedAppsChanged={() => router.reload({ only: ['jiraArchiveEnabled', 'importJobs'] })}
                        />
                    </TabsContent>

                    <TabsContent value="sync" className="space-y-6">
                        <SyncWizard />
                        {jiraArchiveEnabled && <JiraArchiveImporter initialJobs={importJobs} />}
                    </TabsContent>
                    <TabsContent value="directory">
                        <DirectoryTab configs={directoryConfigs} ldapEnvDefaults={resolvedEnvDefaults} />
                    </TabsContent>

                    <TabsContent value="oidc">
                        <OidcSsoTab providers={oidcProviders} />
                        <OrganizationDomainsCard
                            domains={organizationDomains}
                            orgLoginUrl={orgLoginUrl ?? `/login/org/${organization.slug}`}
                            hasActiveOidc={oidcProviders.some((p) => p.is_active)}
                        />
                    </TabsContent>

                    <TabsContent value="oauth">
                        <OAuthAppsTab apps={oauthApps} />
                    </TabsContent>

                    <TabsContent value="confluence">
                        <ConfluenceTab instances={confluenceInstances} envDefaults={confluenceEnvDefaults} />
                    </TabsContent>

                    <TabsContent value="gitlab">
                        <GitLabTab instances={gitlabInstances} envDefaults={gitlabEnvDefaults} />
                    </TabsContent>

                    <TabsContent value="chatops">
                        <ChatOpsTab connections={chatConnections} />
                    </TabsContent>

                    <TabsContent value="mail">
                        <MailIngestTab configs={mailIngestConfigs} projects={projects} />
                    </TabsContent>

                    <TabsContent value="ci_alerts">
                        <CiAlertsTab receivers={ciAlertReceivers} incidents={alertIncidents} projects={projects} />
                    </TabsContent>

                    <TabsContent value="git" className="space-y-4">
                        <div className="flex flex-wrap items-center justify-between gap-3">
                            <div>
                                <h2 className="text-base font-semibold text-[var(--text-primary)]">
                                    {t('platform.integrations.title')}
                                </h2>
                                <p className="mt-0.5 text-xs text-[var(--text-muted)]">
                                    {t('platform.integrations.subtitle')}
                                </p>
                            </div>
                            <Button
                                type="button"
                                onClick={() => setShowForm((v) => !v)}
                                data-testid="toggle-add-integration-btn"
                            >
                                <Plus className="mr-1.5 h-4 w-4" />
                                {t('platform.integrations.create')}
                            </Button>
                        </div>

                        {showForm && (
                            <Card>
                                <CardHeader>
                                    <CardTitle className="text-base">{t('platform.integrations.create')}</CardTitle>
                                </CardHeader>
                                <CardContent>
                                    <form onSubmit={submit} className="grid grid-cols-1 gap-4 md:grid-cols-2">
                                        <div>
                                            <label className="mb-1 block text-xs font-semibold uppercase tracking-wide text-[var(--text-muted)]">
                                                {t('platform.integrations.provider')}
                                            </label>
                                            <Select
                                                value={form.data.provider}
                                                onValueChange={(val) => form.setData('provider', val as DevProvider)}
                                            >
                                                <SelectTrigger>
                                                    <SelectValue />
                                                </SelectTrigger>
                                                <SelectContent>
                                                    <SelectItem value="github">GitHub</SelectItem>
                                                    <SelectItem value="gitlab">GitLab</SelectItem>
                                                </SelectContent>
                                            </Select>
                                        </div>
                                        <div>
                                            <label className="mb-1 block text-xs font-semibold uppercase tracking-wide text-[var(--text-muted)]">
                                                {t('platform.integrations.name')}
                                            </label>
                                            <Input
                                                value={form.data.name}
                                                onChange={(e) => form.setData('name', e.target.value)}
                                                placeholder="Core Engineering GitHub"
                                                required
                                            />
                                            {form.errors.name && (
                                                <p className="mt-1 text-xs text-[var(--danger-fg)]">
                                                    {form.errors.name}
                                                </p>
                                            )}
                                        </div>
                                        <div>
                                            <label className="mb-1 block text-xs font-semibold uppercase tracking-wide text-[var(--text-muted)]">
                                                {t('platform.integrations.webhookSecret')}
                                            </label>
                                            <Input
                                                type="password"
                                                value={form.data.webhook_secret}
                                                onChange={(e) => form.setData('webhook_secret', e.target.value)}
                                                placeholder={t('ui.integrationSecretPlaceholder')}
                                                required
                                            />
                                            {form.errors.webhook_secret && (
                                                <p className="mt-1 text-xs text-[var(--danger-fg)]">
                                                    {form.errors.webhook_secret}
                                                </p>
                                            )}
                                        </div>
                                        <div>
                                            <label className="mb-1 block text-xs font-semibold uppercase tracking-wide text-[var(--text-muted)]">
                                                {t('platform.integrations.repoFilter')}
                                            </label>
                                            <Input
                                                value={form.data.repo_filter}
                                                onChange={(e) => form.setData('repo_filter', e.target.value)}
                                                placeholder="acme/*"
                                            />
                                        </div>
                                        <div>
                                            <label className="mb-1 block text-xs font-semibold uppercase tracking-wide text-[var(--text-muted)]">
                                                {t('ui.apiTokenOptional')}
                                            </label>
                                            <Input
                                                type="password"
                                                value={form.data.api_token}
                                                onChange={(e) => form.setData('api_token', e.target.value)}
                                                placeholder="PAT"
                                            />
                                        </div>
                                        <div className="flex items-end gap-6 pb-1">
                                            <label className="flex items-center gap-2 text-sm text-[var(--text-primary)]">
                                                <Switch
                                                    checked={form.data.smart_transitions_enabled}
                                                    onCheckedChange={(checked) =>
                                                        form.setData('smart_transitions_enabled', checked)
                                                    }
                                                />
                                                <span>{t('platform.integrations.smartTransitions')}</span>
                                            </label>
                                        </div>
                                        <div className="md:col-span-2 flex justify-end gap-2">
                                            <Button type="button" variant="ghost" onClick={() => setShowForm(false)}>
                                                {t('common.cancel')}
                                            </Button>
                                            <Button type="submit" disabled={form.processing}>
                                                {t('common.save')}
                                            </Button>
                                        </div>
                                    </form>
                                </CardContent>
                            </Card>
                        )}

                        <div className="space-y-3">
                            {integrations.length === 0 ? (
                                <EmptyState
                                    variant="generic"
                                    title={t('platform.integrations.empty')}
                                    description={t('platform.integrations.subtitle')}
                                    actionLabel={!showForm ? t('platform.integrations.create') : undefined}
                                    onAction={!showForm ? () => setShowForm(true) : undefined}
                                />
                            ) : (
                                integrations.map((item) => (
                                    <Card key={item.id} data-testid={`integration-card-${item.id}`}>
                                        <CardContent className="flex flex-col gap-3 p-4 sm:flex-row sm:items-center sm:justify-between">
                                            <div className="min-w-0 space-y-1.5">
                                                <div className="flex flex-wrap items-center gap-2">
                                                    <Badge variant="outline" className="uppercase">
                                                        {item.provider}
                                                    </Badge>
                                                    <span className="font-semibold text-[var(--text-primary)]">
                                                        {item.name}
                                                    </span>
                                                    {item.repo_filter && (
                                                        <Badge variant="outline" className="font-mono text-xs">
                                                            {item.repo_filter}
                                                        </Badge>
                                                    )}
                                                    <Badge variant={item.is_active ? 'success' : 'default'}>
                                                        {item.is_active ? t('common.enabled') : t('common.disabled')}
                                                    </Badge>
                                                </div>
                                                <div className="flex flex-wrap items-center gap-2 text-xs text-[var(--text-muted)]">
                                                    <span className="font-medium">
                                                        {t('platform.integrations.webhookUrl')}:
                                                    </span>
                                                    <code className="rounded bg-[var(--bg-subtle)] px-2 py-0.5 font-mono text-[11px] text-[var(--text-primary)]">
                                                        {item.webhook_url}
                                                    </code>
                                                    <Button
                                                        type="button"
                                                        size="sm"
                                                        variant="ghost"
                                                        className="h-6 px-2"
                                                        onClick={() => void copyUrl(item)}
                                                    >
                                                        {copiedId === item.id ? (
                                                            <Check className="h-3.5 w-3.5 text-[var(--success-fg)]" />
                                                        ) : (
                                                            <Copy className="h-3.5 w-3.5" />
                                                        )}
                                                    </Button>
                                                </div>
                                            </div>
                                            <div className="flex flex-wrap items-center gap-4">
                                                <label className="flex items-center gap-2 text-xs text-[var(--text-muted)]">
                                                    <Switch
                                                        checked={item.smart_transitions_enabled}
                                                        onCheckedChange={() => toggleSmartTransitions(item)}
                                                    />
                                                    <span>{t('platform.integrations.smartTransitions')}</span>
                                                </label>
                                                <label className="flex items-center gap-2 text-xs text-[var(--text-muted)]">
                                                    <Switch
                                                        checked={item.is_active}
                                                        onCheckedChange={() => toggleActive(item)}
                                                    />
                                                    <span>{t('common.enabled')}</span>
                                                </label>
                                                <Button
                                                    type="button"
                                                    size="sm"
                                                    variant="ghost"
                                                    aria-label={t('common.delete')}
                                                    className="text-[var(--danger-fg)]"
                                                    onClick={() => setDeleteTarget(item)}
                                                >
                                                    <Trash2 className="h-4 w-4" />
                                                </Button>
                                            </div>
                                        </CardContent>
                                    </Card>
                                ))
                            )}
                        </div>
                    </TabsContent>

                    <TabsContent value="logs">
                        <LogsTab org={organization.id} syncLogs={syncLogs} deliveryLogs={deliveryLogs} />
                    </TabsContent>
                </Tabs>
            </div>

            <AlertDialog open={Boolean(deleteTarget)} onOpenChange={(open) => !open && setDeleteTarget(null)}>
                <AlertDialogContent>
                    <AlertDialogHeader>
                        <AlertDialogTitle>{t('ui.integrationDeleteTitle')}</AlertDialogTitle>
                        <AlertDialogDescription>{t('ui.integrationDeleteDesc')}</AlertDialogDescription>
                    </AlertDialogHeader>
                    <AlertDialogFooter>
                        <AlertDialogCancel>{t('common.cancel')}</AlertDialogCancel>
                        <AlertDialogAction onClick={confirmRemove}>{t('common.delete')}</AlertDialogAction>
                    </AlertDialogFooter>
                </AlertDialogContent>
            </AlertDialog>
        </OrgAdminLayout>
    );
}
