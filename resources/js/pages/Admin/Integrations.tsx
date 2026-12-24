import { Head, router } from '@inertiajs/react';
import {
    Activity,
    Blocks,
    BookOpen,
    FileText,
    GitBranch,
    GitMerge,
    Globe,
    KeyRound,
    Mail,
    MessageSquare,
    RefreshCw,
    Server,
} from 'lucide-react';
import { useEffect, useState } from 'react';
import { CatalogAndAppsTab } from '@/components/integrations/CatalogAndAppsTab';
import { ChatOpsTab } from '@/components/integrations/ChatOpsTab';
import { CiAlertsTab } from '@/components/integrations/CiAlertsTab';
import { ConfluenceTab } from '@/components/integrations/ConfluenceTab';
import { DirectoryTab } from '@/components/integrations/DirectoryTab';
import { GitConnectionsTab } from '@/components/integrations/GitConnectionsTab';
import { GitLabTab } from '@/components/integrations/GitLabTab';
import { JiraArchiveImporter } from '@/components/integrations/JiraArchiveImporter';
import { LogsTab } from '@/components/integrations/LogsTab';
import { MailIngestTab } from '@/components/integrations/MailIngestTab';
import { OAuthAppsTab } from '@/components/integrations/OAuthAppsTab';
import { OidcSsoTab } from '@/components/integrations/OidcSsoTab';
import { OrganizationDomainsCard } from '@/components/integrations/OrganizationDomainsCard';
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs';
import { SettingsPageHeader } from '@/components/settings/SettingsPrimitives';
import { useTranslation } from '@/i18n';
import { OrgAdminLayout } from '@/layouts/OrgAdminLayout';
import type { DevIntegrationDto } from '@/types/automation';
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
    const { t } = useTranslation();
    const [activeTab, setActiveTab] = useState<string>(getInitialTab);

    const tabHeaderMeta: Record<string, { title: string; subtitle: string; icon: typeof Blocks }> = {
        marketplace: {
            title: t('integrations.hub.tabMarketplace'),
            subtitle: t('integrations.hub.subtitle'),
            icon: Blocks,
        },
        sync: {
            title: t('integrations.hub.tabSyncTitle'),
            subtitle: t('integrations.hub.tabSyncSubtitle'),
            icon: RefreshCw,
        },
        directory: {
            title: t('integrations.hub.tabDirectory'),
            subtitle: t('integrations.hub.tabDirectorySubtitle'),
            icon: Server,
        },
        oidc: {
            title: t('integrations.hub.tabOidc'),
            subtitle: t('integrations.hub.tabOidcSubtitle'),
            icon: Globe,
        },
        oauth: {
            title: t('integrations.hub.tabOAuth'),
            subtitle: t('integrations.hub.tabOAuthSubtitle'),
            icon: KeyRound,
        },
        confluence: {
            title: t('enterpriseIntegrations.hub.tabConfluence'),
            subtitle: t('integrations.hub.tabConfluenceSubtitle'),
            icon: BookOpen,
        },
        gitlab: {
            title: t('enterpriseIntegrations.hub.tabGitlab'),
            subtitle: t('integrations.hub.tabGitlabSubtitle'),
            icon: GitMerge,
        },
        chatops: {
            title: t('enterpriseIntegrations.hub.tabChatops'),
            subtitle: t('integrations.hub.tabChatopsSubtitle'),
            icon: MessageSquare,
        },
        mail: {
            title: t('enterpriseIntegrations.hub.tabMail'),
            subtitle: t('integrations.hub.tabMailSubtitle'),
            icon: Mail,
        },
        ci_alerts: {
            title: t('enterpriseIntegrations.hub.tabCiAlerts'),
            subtitle: t('integrations.hub.tabCiAlertsSubtitle'),
            icon: Activity,
        },
        git: {
            title: t('integrations.hub.tabGit'),
            subtitle: t('integrations.hub.tabGitSubtitle'),
            icon: GitBranch,
        },
        logs: {
            title: t('integrations.hub.tabLogs'),
            subtitle: t('integrations.hub.tabLogsSubtitle'),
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

    return (
        <OrgAdminLayout activeIntegrationTab={activeTab} onSelectIntegrationTab={selectTab}>
            <Head title={currentHeader.title} />
            <div data-testid="admin-integrations-page">
                <SettingsPageHeader icon={HeaderIcon} title={currentHeader.title} subtitle={currentHeader.subtitle} />

                <Tabs value={activeTab} onValueChange={selectTab} className="w-full">
                    <TabsList className="flex h-auto w-full flex-wrap justify-start gap-1 md:hidden">
                        <TabsTrigger value="marketplace" className="gap-1.5 text-xs" data-testid="hub-tab-marketplace">
                            <Blocks className="h-3.5 w-3.5" />
                            <span>{t('integrations.hub.tabMarketplace')}</span>
                        </TabsTrigger>
                        <TabsTrigger value="sync" className="gap-1.5 text-xs" data-testid="hub-tab-sync">
                            <RefreshCw className="h-3.5 w-3.5" />
                            <span>{t('integrations.hub.tabSync')}</span>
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

                    <TabsContent value="git">
                        <GitConnectionsTab integrations={integrations} />
                    </TabsContent>

                    <TabsContent value="logs">
                        <LogsTab org={organization.id} syncLogs={syncLogs} deliveryLogs={deliveryLogs} />
                    </TabsContent>
                </Tabs>
            </div>
        </OrgAdminLayout>
    );
}
