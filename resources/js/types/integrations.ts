export type PluginCategory = 'identity' | 'wiki' | 'scm_cicd' | 'chat_ops' | 'email' | 'monitoring';

export type PluginHealthState = 'healthy' | 'degraded' | 'unhealthy' | 'unknown';

export type UiExtensionSlotKind =
    | 'issue_detail_panel'
    | 'project_sidebar_tab'
    | 'issue_action_item'
    | 'issue_action_menu'
    | 'dashboard_gadget'
    | 'custom_field_renderer'
    | 'global_workspace_page'
    | 'interactive_tool_ui';

export type ExtensionSlotKind =
    | 'issue_detail_panel'
    | 'project_sidebar_tab'
    | 'issue_action_menu'
    | 'dashboard_gadget'
    | 'custom_field_renderer'
    | 'global_workspace_page'
    | 'interactive_tool_ui';

export interface UiExtensionSlotDescriptor {
    slot_id: string;
    plugin_id: string;
    kind: UiExtensionSlotKind;
    title: string;
    icon: string;
    order: number;
    requires_project_config: boolean;
}

export interface UiSlotItem {
    id: string;
    label: string;
    sublabel?: string | null;
    url?: string | null;
    badge?: string | null;
    badge_variant?: string | null;
}

export interface UiSlotPayload {
    slot_id: string;
    plugin_id: string;
    kind: UiExtensionSlotKind;
    title: string;
    icon: string;
    badge?: string | null;
    items: UiSlotItem[];
    action_url?: string | null;
    empty_message?: string | null;
    metadata?: Record<string, unknown>;
}

export interface AutomationActionDescriptor {
    action_id: string;
    plugin_id: string;
    label: string;
    description: string;
    input_schema: Record<string, unknown>;
}

export interface PluginDescriptor {
    id: string;
    name: string;
    category: PluginCategory;
    version: string;
    description: string;
    supports_org_scope: boolean;
    supports_project_scope: boolean;
    config_schema: Record<string, unknown>;
    secret_fields: string[];
    ui_slots: UiExtensionSlotDescriptor[];
    automation_actions: AutomationActionDescriptor[];
}

export interface PluginInstallationDto {
    id: number;
    organization_id: number;
    project_id: number | null;
    plugin_id: string;
    display_name: string;
    category: PluginCategory | (string & {});
    enabled: boolean;
    ssrf_allowlist: string[];
    has_custom_ca_pem: boolean;
    allow_insecure_tls: boolean;
    health_status: PluginHealthState | (string & {});
    last_health_at: string | null;
    has_secrets?: boolean;
    secret_fields_set?: string[];
    created_at: string;
    updated_at: string;
}

export interface PluginHealthStatusDto {
    state?: PluginHealthState | (string & {});
    health_status?: PluginHealthState | (string & {});
    message?: string | null;
    health_message?: string | null;
    latency_ms?: number | null;
    checked_at_iso?: string;
}

export type DirectoryTlsMode = 'none' | 'start_tls' | 'ldaps';

export type DirectoryFlavor = 'generic' | 'active_directory' | 'open_ldap' | 'free_ipa';

export interface OrganizationDomainDto {
    id: number;
    domain: string;
    verification_token: string;
    txt_host: string;
    txt_value: string;
    verified_at: string | null;
    sso_enforced: boolean;
}

export interface DirectoryConfigDto {
    id: number;
    organization_id: number;
    name: string;
    provider_type: string;
    ldap_url: string;
    tls_mode: DirectoryTlsMode | (string & {});
    custom_ca_pem: string | null;
    allow_insecure_tls: boolean;
    ssrf_allowlist: string[];
    bind_dn: string;
    has_bind_password?: boolean;
    base_dn: string;
    user_search_base: string | null;
    user_filter: string;
    group_search_base: string | null;
    group_filter: string;
    directory_flavor: DirectoryFlavor | (string & {});
    page_size: number;
    attribute_map: Record<string, unknown>;
    group_mapping: Record<string, string>;
    sync_cron: string;
    auto_provision: boolean;
    auto_suspend: boolean;
    remove_missing: boolean;
    is_active: boolean;
    last_synced_at: string | null;
    last_sync_status: string | null;
    created_at: string;
    updated_at: string;
}

export interface LdapEnvStatusDto {
    configured: boolean;
    ldap_url?: string | null;
    base_dn?: string | null;
    bind_dn?: string | null;
    tls_mode?: string | null;
    user_search_base?: string | null;
    user_filter?: string | null;
    group_search_base?: string | null;
    group_filter?: string | null;
    allow_insecure_tls?: boolean;
    has_custom_ca_pem?: boolean;
    has_bind_password?: boolean;
}

export interface DirectoryConnectionReport {
    reachable: boolean;
    bind_ok: boolean;
    tls_active: boolean;
    server_banner: string | null;
    sample_user_count: number;
    sample_group_count: number;
    latency_ms: number;
    diagnostics: string[];
}

export interface DirectoryUserPreview {
    external_subject: string;
    username: string;
    email: string;
    display_name: string;
    job_title: string | null;
    department: string | null;
    is_disabled: boolean;
    groups: string[];
}

export interface DirectoryTestAuthResponse {
    authenticated: boolean;
    user?: DirectoryUserPreview | null;
    message?: string | null;
    error?: string | null;
}

export type SyncDiffKind =
    | 'create_user'
    | 'update_user'
    | 'suspend_user'
    | 'remove_member'
    | 'reactivate_user'
    | 'sync_group'
    | 'add_group_member'
    | 'remove_group_member';

export interface SyncDiffItem {
    kind: SyncDiffKind | (string & {});
    subject: string;
    detail: string;
}

export interface SyncSummary {
    dry_run: boolean;
    users_scanned: number;
    users_created: number;
    users_updated: number;
    users_suspended: number;
    users_removed: number;
    users_reactivated: number;
    groups_synced: number;
    memberships_added: number;
    memberships_removed: number;
    warnings: string[];
    diff_preview: SyncDiffItem[];
}

export type OidcPreset = 'generic' | 'keycloak' | 'authentik' | 'entra_id' | 'okta';

export interface OidcProviderDto {
    id: number;
    organization_id: number;
    name: string;
    slug: string;
    provider_preset: OidcPreset | (string & {});
    issuer_url: string;
    discovery_url: string;
    client_id: string;
    has_client_secret?: boolean;
    custom_ca_pem: string | null;
    allow_insecure_tls: boolean;
    ssrf_allowlist: string[];
    scopes: string[];
    group_claim: string;
    group_mapping: Record<string, string>;
    auto_provision: boolean;
    is_active: boolean;
    created_at: string;
    updated_at: string;
}

export interface OidcPublicProviderDto {
    slug: string;
    name: string;
    provider_preset: string;
}

export interface OidcDiscoveryReport {
    ok: boolean;
    issuer?: string | null;
    authorization_endpoint?: string | null;
    token_endpoint?: string | null;
    jwks_uri?: string | null;
    userinfo_endpoint?: string | null;
    discovery?: {
        issuer?: string | null;
        authorization_endpoint?: string | null;
        token_endpoint?: string | null;
        jwks_uri?: string | null;
        userinfo_endpoint?: string | null;
    } | null;
    jwks_key_count?: number | null;
    jwks_keys_count?: number | null;
    error?: string | null;
}

export interface OauthAppDto {
    id: number;
    organization_id: number;
    created_by: number;
    name: string;
    description: string | null;
    client_id: string;
    redirect_uris: string[];
    allowed_scopes: string[];
    is_confidential: boolean;
    is_active: boolean;
    created_at: string;
    updated_at: string;
}

export interface OauthCreatedAppResponse {
    app?: OauthAppDto;
    client_id?: string;
    client_secret?: string;
    name?: string;
}

export interface OauthConsentAppDto {
    id: number;
    name: string;
    description: string | null;
    client_id: string;
}

export interface PluginSyncLogDto {
    id: number;
    organization_id: number;
    plugin_installation_id: number | null;
    directory_config_id: number | null;
    plugin_id: string;
    trigger_mode: string;
    status: string;
    users_scanned: number;
    users_created: number;
    users_updated: number;
    users_suspended: number;
    groups_synced: number;
    summary_json: Record<string, unknown>;
    error_message: string | null;
    started_at: string;
    finished_at: string | null;
}

export interface IntegrationDeliveryLogDto {
    id: number;
    organization_id: number;
    plugin_installation_id: number | null;
    plugin_id: string;
    direction: string;
    event_name: string;
    target_url: string | null;
    status_code: number | null;
    duration_ms: number | null;
    payload_excerpt: Record<string, unknown>;
    error_message: string | null;
    created_at: string;
}

export type AppField = { key: string; kind: 'text' | 'boolean' | 'int64' | 'https_origin'; required: boolean };
export type HttpDestination = {
    destination: { https: { host: string; port: number } } | { config: { key: string } };
    secret_ref: string | null;
};
export type AppVersion = {
    outbound?: HttpDestination[];
    http_supported?: boolean;
    runtime: 'native' | 'wasm';
    version: string;
    state: 'approved' | 'deploying' | 'ready' | 'failed' | 'revoked';
    ready: boolean;
    grants: string[];
    config: AppField[];
    secrets: { key: string; required: boolean }[];
    schema: number;
    kv: number | null;
};
export type AppRegion = {
    request_id?: number | null;
    id: number;
    revision: number;
    records: number;
    schema_version: number;
    kv_version: number;
    state: string;
    operation: string | null;
    status: string | null;
};
export type Registration = {
    installation: number;
    generation: number;
    enabled: boolean;
    required: boolean;
    grants: string[];
    secrets: string[];
    config: Record<string, string | number | boolean>;
    policy: number | null;
    approved_by: number | null;
    records: number;
};
export type ManagedApp = {
    sync?: boolean;
    app: string;
    name?: string;
    publisher: string;
    catalog_revision: number;
    revision: number;
    org_revision: number;
    current: AppVersion | null;
    health: string | null;
    offered: AppVersion | null;
    binding: Registration | null;
    inherited: boolean;
    required: boolean;
    blocked: boolean;
    complete: boolean;
    projects: number[];
    regions: AppRegion[];
};
export type DevelopmentApp = {
    app: string;
    version: string;
    digest: string;
    revision: number;
    organization_id: number;
    installed: boolean;
    has_panel: boolean;
};
export type AppCatalog = {
    development?: DevelopmentApp[] | null;
    developmentPanelOrigin?: string | null;
    unlinked_sync?: number;
    organization_id: number;
    project_id: number | null;
    apps: ManagedApp[];
    runs: {
        id: number;
        scope: number;
        app: string;
        version: string;
        status: string;
        elapsed_ms: number | null;
        consumed_bytes: number;
    }[];
};
