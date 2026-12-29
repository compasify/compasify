import { Head } from '@inertiajs/react';
import { useEffect, useState } from 'react';
import {
    AccessAndMaintenanceSettings,
    type SystemAccessSettingsDto,
} from '@/components/admin/AccessAndMaintenanceSettings';
import {
    AnnouncementAndLinksSettings,
    type SystemAnnouncementSettingsDto,
} from '@/components/admin/AnnouncementAndLinksSettings';
import { AuthenticationSystemSettings } from '@/components/admin/AuthenticationSystemSettings';
import { BrandingSystemSettings, type SystemBrandingSettingsDto } from '@/components/admin/BrandingSystemSettings';
import { DefaultsSystemSettings, type SystemDefaultsSettingsDto } from '@/components/admin/DefaultsSystemSettings';
import { DevelopmentSetting } from '@/components/admin/DevelopmentPackageSettings';
import { GeneralSystemSettings } from '@/components/admin/GeneralSystemSettings';
import { MailSystemSettings, type SystemMailSettingsDto } from '@/components/admin/MailSystemSettings';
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
    storage_driver: null,
    s3_endpoint: null,
    s3_bucket: null,
    s3_region: null,
    s3_access_key_id: null,
    has_s3_secret: false,
    s3_use_path_style: false,
    s3_public_url: null,
    max_upload_file_bytes: 0,
    default_org_storage_quota_bytes: 0,
    env: {
        storage_driver: 'local',
        s3_endpoint: null,
        s3_bucket: null,
        s3_region: null,
        has_s3_access_key: false,
        has_s3_secret: false,
        s3_use_path_style: false,
        s3_public_url: null,
    },
};

const DEFAULT_BRANDING: SystemBrandingSettingsDto = {
    app_name: null,
    effective_app_name: 'Compasify',
    app_tagline: null,
    logo_light_url: null,
    logo_dark_url: null,
    logo_mark_url: null,
    favicon_url: null,
    brand_accent_color: null,
    login_welcome_message: null,
    show_powered_by: true,
};

const DEFAULT_DEFAULTS: SystemDefaultsSettingsDto = {
    default_locale: 'en',
    default_theme: 'system',
    default_ui_density: 'comfortable',
    default_timezone: 'UTC',
    default_week_start: 'monday',
};

const DEFAULT_ANNOUNCEMENT: SystemAnnouncementSettingsDto = {
    announcement_enabled: false,
    announcement_level: 'info',
    announcement_message: null,
    announcement_link_url: null,
    announcement_link_label: null,
    announcement_dismissible: true,
    guides_url: null,
    effective_guides_url: 'https://docs.compasify.com',
    support_url: null,
    support_email: null,
    terms_url: null,
    privacy_url: null,
};

const DEFAULT_ACCESS: SystemAccessSettingsDto = {
    allow_public_registration: false,
    allowed_signup_domains: [],
    allow_password_login: true,
    maintenance_mode: false,
    maintenance_message: null,
};

const DEFAULT_MAIL: SystemMailSettingsDto = {
    mail_driver: 'env',
    mail_from_address: null,
    mail_from_name: null,
    has_resend_api_key: false,
    mail_smtp_host: null,
    mail_smtp_port: 587,
    mail_smtp_username: null,
    has_smtp_password: false,
    mail_smtp_encryption: 'starttls',
    mail_smtp_custom_ca_pem: null,
    env_mail_driver: 'log',
    env_from_address: 'hello@example.com',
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
    brandingSettings = DEFAULT_BRANDING,
    defaultsSettings = DEFAULT_DEFAULTS,
    announcementSettings = DEFAULT_ANNOUNCEMENT,
    accessSettings = DEFAULT_ACCESS,
    mailSettings = DEFAULT_MAIL,
    storageSettings = DEFAULT_STORAGE,
    aiConfig = DEFAULT_AI_CONFIG,
}: {
    allowSelfServiceOrganizations: boolean;
    showPublicHomePage?: boolean;
    oidcLoginDisplayMode?: 'sso_button' | 'direct_buttons';
    allowDevelopmentPackages?: boolean;
    developmentAvailable?: boolean;
    socialProviders?: SystemSocialProviderDto[];
    brandingSettings?: SystemBrandingSettingsDto;
    defaultsSettings?: SystemDefaultsSettingsDto;
    announcementSettings?: SystemAnnouncementSettingsDto;
    accessSettings?: SystemAccessSettingsDto;
    mailSettings?: SystemMailSettingsDto;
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
    const storageDriverLabel =
        (storageSettings.storage_driver ?? storageSettings.env.storage_driver) === 's3'
            ? 'S3'
            : t('systemSettings.storage.driverLocalShort');
    const mailDriverLabel =
        mailSettings.mail_driver === 'smtp'
            ? 'SMTP'
            : mailSettings.mail_driver === 'resend'
              ? 'Resend'
              : mailSettings.mail_driver === 'log'
                ? t('systemSettings.mail.driverLogShort')
                : 'Env';

    const sectionMeta: Record<SystemSettingsInlineSection, { title: string; subtitle: string }> = {
        general: {
            title: t('systemSettings.headers.generalTitle'),
            subtitle: t('systemSettings.headers.generalSubtitle'),
        },
        branding: {
            title: t('systemSettings.headers.brandingTitle'),
            subtitle: t('systemSettings.headers.brandingSubtitle'),
        },
        defaults: {
            title: t('systemSettings.headers.defaultsTitle'),
            subtitle: t('systemSettings.headers.defaultsSubtitle'),
        },
        announcements: {
            title: t('systemSettings.headers.announcementsTitle'),
            subtitle: t('systemSettings.headers.announcementsSubtitle'),
        },
        access: {
            title: t('systemSettings.headers.accessTitle'),
            subtitle: t('systemSettings.headers.accessSubtitle'),
        },
        authentication: {
            title: t('systemSettings.headers.authenticationTitle'),
            subtitle: t('systemSettings.headers.authenticationSubtitle'),
        },
        social: {
            title: t('systemSettings.headers.socialTitle'),
            subtitle: t('systemSettings.headers.socialSubtitle'),
        },
        mail: {
            title: t('systemSettings.headers.mailTitle'),
            subtitle: t('systemSettings.headers.mailSubtitle'),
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
            mailDriverLabel={mailDriverLabel}
            maintenanceActive={accessSettings.maintenance_mode}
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

            {activeSection === 'branding' && <BrandingSystemSettings branding={brandingSettings} />}

            {activeSection === 'defaults' && <DefaultsSystemSettings defaults={defaultsSettings} />}

            {activeSection === 'announcements' && <AnnouncementAndLinksSettings settings={announcementSettings} />}

            {activeSection === 'access' && <AccessAndMaintenanceSettings settings={accessSettings} />}

            {activeSection === 'authentication' && (
                <AuthenticationSystemSettings oidcLoginDisplayMode={oidcLoginDisplayMode} />
            )}

            {activeSection === 'social' && <SocialAuthSettings providers={socialProviders} />}

            {activeSection === 'mail' && <MailSystemSettings mail={mailSettings} />}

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
