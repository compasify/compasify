import { Head } from '@inertiajs/react';
import { useEffect, useState } from 'react';
import { AuthenticationSystemSettings } from '@/components/admin/AuthenticationSystemSettings';
import { DevelopmentSetting } from '@/components/admin/DevelopmentPackageSettings';
import { GeneralSystemSettings } from '@/components/admin/GeneralSystemSettings';
import { SocialAuthSettings } from '@/components/admin/SocialAuthSettings';
import { StorageSystemSettings, type SystemStorageSettingsDto } from '@/components/admin/StorageSystemSettings';
import { type AiProviderConfigSummary, AiProviderSettingsCard } from '@/components/settings/AiProviderSettingsCard';
import { useTranslation } from '@/i18n';
import {
    type SystemSettingsInlineSection,
    SystemSettingsLayout,
    VALID_SYSTEM_SECTIONS,
} from '@/layouts/SystemSettingsLayout';
import type { SystemSocialProviderDto } from '@/types/auth';

export { DevelopmentSetting };

const DEFAULT_STORAGE: SystemStorageSettingsDto = {
    storage_driver: 'local',
    s3_endpoint: null,
    s3_bucket: null,
    s3_region: 'us-east-1',
    s3_access_key_id: null,
    has_s3_secret: false,
    s3_use_path_style: false,
    s3_public_url: null,
    max_upload_file_bytes: 0,
    default_org_storage_quota_bytes: 0,
};

const DEFAULT_AI_CONFIG: AiProviderConfigSummary = {
    scope: 'system',
    organization_id: null,
    enabled: false,
    provider: 'openai',
    base_url: null,
    chat_model: null,
    embedding_model: null,
    has_api_key: false,
    allow_local_endpoint: false,
    ssrf_allowlist: [],
};

function getInitialSection(): SystemSettingsInlineSection {
    if (typeof window === 'undefined') return 'general';
    const param = new URLSearchParams(window.location.search).get('section') as SystemSettingsInlineSection | null;
    return param && VALID_SYSTEM_SECTIONS.has(param) ? param : 'general';
}

export default function SystemSettings({
    allowSelfServiceOrganizations,
    showPublicHomePage = true,
    oidcLoginDisplayMode = 'sso_button',
    allowDevelopmentPackages,
    developmentAvailable,
    socialProviders = [],
    storageSettings = DEFAULT_STORAGE,
    aiConfig = DEFAULT_AI_CONFIG,
}: {
    allowSelfServiceOrganizations: boolean;
    showPublicHomePage?: boolean;
    oidcLoginDisplayMode?: 'sso_button' | 'direct_buttons';
    allowDevelopmentPackages?: boolean;
    developmentAvailable?: boolean;
    socialProviders?: SystemSocialProviderDto[];
    storageSettings?: SystemStorageSettingsDto;
    aiConfig?: AiProviderConfigSummary;
}) {
    const { t, locale } = useTranslation();
    const [activeSection, setActiveSection] = useState<SystemSettingsInlineSection>(getInitialSection);

    useEffect(() => {
        function handlePopState() {
            setActiveSection(getInitialSection());
        }
        window.addEventListener('popstate', handlePopState);
        return () => window.removeEventListener('popstate', handlePopState);
    }, []);

    function selectSection(section: SystemSettingsInlineSection) {
        setActiveSection(section);
        if (typeof window !== 'undefined') {
            const url = new URL(window.location.href);
            url.searchParams.set('section', section);
            window.history.replaceState(window.history.state, '', url.toString());
        }
    }

    const activeSocialCount = socialProviders.filter((p) => p.effective_mode === 'live').length;
    const socialBadge = socialProviders.length > 0 ? `${activeSocialCount}/${socialProviders.length}` : undefined;
    const storageDriverLabel = storageSettings.storage_driver === 's3' ? 'S3' : 'Local';

    const sectionMeta: Record<SystemSettingsInlineSection, { title: string; subtitle: string }> = {
        general: {
            title: t('systemSettings.headers.generalTitle'),
            subtitle: t('systemSettings.headers.generalSubtitle'),
        },
        authentication: {
            title: t('systemSettings.headers.authenticationTitle'),
            subtitle: t('systemSettings.headers.authenticationSubtitle'),
        },
        social: {
            title: t('systemSettings.headers.socialTitle'),
            subtitle: t('systemSettings.headers.socialSubtitle'),
        },
        storage: {
            title: t('systemSettings.headers.storageTitle'),
            subtitle: t('systemSettings.headers.storageSubtitle'),
        },
        development: {
            title: t('systemSettings.headers.developmentTitle'),
            subtitle: t('systemSettings.headers.developmentSubtitle'),
        },
    };

    const currentMeta = sectionMeta[activeSection];

    return (
        <SystemSettingsLayout
            activeSection={activeSection}
            onSelectSection={selectSection}
            socialBadge={socialBadge}
            storageDriverLabel={storageDriverLabel}
            title={currentMeta.title}
            subtitle={currentMeta.subtitle}
        >
            <Head title={`${currentMeta.title} — ${t('nav.systemSettings')}`} />

            {activeSection === 'general' && (
                <div className="space-y-6">
                    <GeneralSystemSettings
                        allowSelfServiceOrganizations={allowSelfServiceOrganizations}
                        showPublicHomePage={showPublicHomePage}
                    />
                    <AiProviderSettingsCard scope="system" initialConfig={aiConfig} endpointBase="/admin/settings/ai" />
                </div>
            )}

            {activeSection === 'authentication' && (
                <AuthenticationSystemSettings oidcLoginDisplayMode={oidcLoginDisplayMode} />
            )}

            {activeSection === 'social' && <SocialAuthSettings providers={socialProviders} />}

            {activeSection === 'storage' && <StorageSystemSettings storage={storageSettings} />}

            {activeSection === 'development' && (
                <DevelopmentSetting
                    vi={locale === 'vi'}
                    available={developmentAvailable}
                    enabled={allowDevelopmentPackages}
                />
            )}
        </SystemSettingsLayout>
    );
}
