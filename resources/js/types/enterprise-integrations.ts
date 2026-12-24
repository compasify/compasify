export type ConfluenceAuthMode = 'pat' | 'basic';

export interface ConfluenceEnvDefaultsDto {
    configured: boolean;
    url?: string | null;
    auth_mode?: ConfluenceAuthMode | (string & {}) | null;
    username?: string | null;
    has_token?: boolean;
    has_custom_ca_pem?: boolean;
    allow_insecure_tls?: boolean;
    ssrf_allowlist?: string[];
}

export interface ConfluenceInstanceDto {
    id: number;
    organization_id: number;
    name: string;
    base_url: string;
    auth_mode: ConfluenceAuthMode | (string & {});
    username: string | null;
    has_token?: boolean;
    custom_ca_pem: string | null;
    has_custom_ca_pem?: boolean;
    allow_insecure_tls: boolean;
    ssrf_allowlist: string[];
    is_active: boolean;
    last_tested_at: string | null;
    last_status: string | null;
    created_at: string;
    updated_at: string;
}

export interface ConfluenceConnectionReportDto {
    reachable: boolean;
    authenticated: boolean;
    server_title: string | null;
    space_count: number;
    latency_ms: number;
    message: string;
}

export interface ConfluenceSpaceDto {
    key: string;
    name: string;
    space_type: string;
    url: string;
}

export interface ConfluenceSpaceMappingDto {
    id: number;
    organization_id: number;
    project_id: number;
    confluence_instance_id: number;
    instance_name?: string | null;
    space_key: string;
    space_name: string | null;
    auto_link_enabled: boolean;
    created_at: string;
    updated_at: string;
}

export interface WikiPageSummaryDto {
    id: string;
    space_key: string;
    title: string;
    url: string;
    excerpt?: string | null;
    updated_at_iso?: string | null;
}

export interface IssueConfluenceLinkDto {
    id: number;
    organization_id: number;
    issue_id: number;
    confluence_instance_id: number;
    page_id: string;
    space_key: string;
    title: string;
    page_url: string;
    excerpt: string | null;
    last_synced_at: string | null;
    created_by: number | null;
    created_at: string;
    updated_at: string;
}

export interface ConfluencePagePreviewDto {
    id: string;
    space_key: string;
    title: string;
    url: string;
    version: number;
    clean_html: string;
    markdown: string;
    plain_text: string;
    updated_at_iso: string | null;
    cached?: boolean;
}

export type ConfluenceUpdateMode = 'skip' | 'unedited' | 'overwrite';

export interface ConfluenceImportReportDto {
    files_imported: number;
    files_not_imported: number;
    files: { page: string; file: string; reason: string; detail: string | null }[];
    unsupported_macros: Record<string, number>;
    restricted_pages: number;
    page_issue_count: number;
    pages: { page: string; reason: string; detail: string | null }[];
    unmatched_people: string[];
    unmatched_people_count: number;
    comments_imported: number;
    pages_created: number;
    pages_updated: number;
    pages_already_imported: number;
    pages_kept: number;
    is_limit_reached: boolean;
    notes: string[];
    /** False when names were left out because someone else ran the import. */
    is_complete: boolean;
}

export interface ConfluenceImportBatchDto {
    id: number;
    organization_id: number;
    project_id: number;
    confluence_instance_id: number;
    space_key: string;
    started_by: number;
    status: string;
    pages_imported: number;
    total_pages?: number | null;
    pages_promoted?: number;
    report?: ConfluenceImportReportDto;
    error_message: string | null;
    created_at: string;
    updated_at: string;
}

export interface ImportedDocDraftDto {
    id: number;
    organization_id: number;
    project_id: number;
    batch_id: number;
    external_page_id: string;
    parent_external_id: string | null;
    title: string;
    source_url: string;
    is_restricted?: boolean;
    /** The draft list leaves the content out; it is loaded when a draft is opened. */
    content_json?: Record<string, unknown>;
    content_html?: string;
    content_markdown?: string;
    content_stripped?: string;
    created_by?: number;
    created_at: string;
    updated_at?: string;
    promoted_page_id?: number | null;
    promoted_page_url?: string | null;
}

export type GitLabAuthMode = 'pat' | 'oauth';

export interface GitLabEnvDefaultsDto {
    configured: boolean;
    base_url?: string | null;
    has_token?: boolean;
    has_webhook_secret?: boolean;
    has_custom_ca_pem?: boolean;
    allow_insecure_tls?: boolean;
    ssrf_allowlist?: string[];
}

export interface GitLabInstanceDto {
    id: number;
    organization_id: number;
    name: string;
    base_url: string;
    auth_mode: GitLabAuthMode | (string & {});
    has_token?: boolean;
    has_webhook_secret?: boolean;
    oauth_client_id: string | null;
    has_oauth_client_secret?: boolean;
    oauth_connected?: boolean;
    oauth_expires_at: string | null;
    custom_ca_pem: string | null;
    has_custom_ca_pem?: boolean;
    allow_insecure_tls: boolean;
    ssrf_allowlist: string[];
    is_active: boolean;
    last_tested_at: string | null;
    last_status: string | null;
    webhook_url?: string | null;
    created_at: string;
    updated_at: string;
}

export interface GitLabConnectionReportDto {
    reachable: boolean;
    authenticated: boolean;
    username: string | null;
    version: string | null;
    latency_ms: number;
    message: string;
}

export interface GitLabGroupDto {
    id: number;
    name: string;
    full_path: string;
    web_url: string;
}

export interface GitLabProjectDto {
    id: number;
    name: string;
    path_with_namespace: string;
    default_branch: string;
    web_url: string;
}

export interface GitLabRepoMappingDto {
    id: number;
    organization_id: number;
    project_id: number;
    gitlab_instance_id: number;
    instance_name?: string | null;
    gitlab_project_id: string;
    path_with_namespace: string;
    default_branch: string;
    web_url: string;
    remote_webhook_id: number | null;
    dev_integration_id: number | null;
    smart_commits_enabled: boolean;
    bidirectional_issue_sync: boolean;
    created_at: string;
    updated_at: string;
}

export interface DevPipelineJobDto {
    id: number;
    name: string;
    stage: string;
    status: string;
    web_url: string;
    duration_secs: number | null;
}

export interface DevPipelineDto {
    id: number;
    organization_id: number;
    project_id: number;
    issue_id: number | null;
    provider: string;
    external_id: string;
    repo_name: string;
    git_ref: string;
    commit_sha: string | null;
    status: string;
    web_url: string;
    duration_secs: number | null;
    jobs_json: DevPipelineJobDto[] | Record<string, unknown>[];
    occurred_at: string;
}

export interface DevDeploymentDto {
    id: number;
    organization_id: number;
    project_id: number;
    issue_id: number | null;
    provider: string;
    external_id: string;
    repo_name: string;
    environment_name: string;
    git_ref: string;
    commit_sha: string | null;
    status: string;
    web_url: string | null;
    actor_name: string | null;
    occurred_at: string;
}

export type CiAlertReceiverKind = 'ci' | 'alert';

export interface CiAlertReceiverDto {
    id: number;
    organization_id: number;
    project_id: number;
    project_key?: string | null;
    project_name?: string | null;
    kind: CiAlertReceiverKind | (string & {});
    provider: string;
    name: string;
    endpoint_token: string;
    webhook_url: string;
    has_secret?: boolean;
    default_issue_type_id: number | null;
    default_priority_id: number | null;
    is_active: boolean;
    created_at: string;
    updated_at: string;
}

export interface AlertIncidentDto {
    id: number;
    organization_id: number;
    project_id: number;
    receiver_id: number;
    issue_id: number | null;
    issue_key?: string | null;
    provider: string;
    fingerprint: string;
    severity: string;
    status: string;
    title: string;
    external_url: string | null;
    occurrence_count: number;
    first_seen_at: string;
    last_seen_at: string;
    resolved_at: string | null;
}

export type ChatPlatform = 'slack' | 'ms_teams' | 'mattermost' | 'discord';

export interface ChatConnectionDto {
    id: number;
    organization_id: number;
    platform: ChatPlatform | (string & {});
    name: string;
    api_base_url: string | null;
    has_webhook_url?: boolean;
    has_bot_token?: boolean;
    has_signing_secret?: boolean;
    public_key_hex: string | null;
    ssrf_allowlist: string[];
    custom_ca_pem: string | null;
    has_custom_ca_pem?: boolean;
    allow_insecure_tls: boolean;
    is_active: boolean;
    commands_url?: string | null;
    interactions_url?: string | null;
    events_url?: string | null;
    created_at: string;
    updated_at: string;
}

export interface ChatProjectChannelDto {
    id: number;
    organization_id: number;
    project_id: number;
    chat_connection_id: number;
    connection_name?: string | null;
    platform?: string | null;
    channel_id: string;
    channel_name: string;
    notify_events: string[];
    is_active: boolean;
    created_at: string;
    updated_at: string;
}

export interface ChatUserLinkDto {
    id: number;
    organization_id: number;
    chat_connection_id: number;
    connection_name?: string | null;
    provider: ChatPlatform | (string & {});
    external_workspace_id: string;
    external_user_id: string;
    user_id: number;
    verified_at: string;
}

export type MailIngestMode = 'imap' | 'webhook' | 'both';
export type MailTlsMode = 'implicit_tls' | 'start_tls' | 'plain';

export interface MailIngestConfigDto {
    id: number;
    organization_id: number;
    project_id: number;
    project_key?: string | null;
    project_name?: string | null;
    name: string;
    ingest_address: string;
    mode: MailIngestMode | (string & {});
    imap_host: string | null;
    imap_port: number;
    imap_tls_mode: MailTlsMode | (string & {});
    imap_username: string | null;
    has_imap_password?: boolean;
    imap_mailbox: string;
    custom_ca_pem: string | null;
    has_custom_ca_pem?: boolean;
    allow_insecure_tls: boolean;
    ssrf_allowlist: string[];
    webhook_token: string;
    webhook_url: string;
    has_webhook_secret?: boolean;
    default_issue_type_id: number | null;
    poll_cron: string;
    last_polled_at: string | null;
    last_poll_status: string | null;
    last_poll_error: string | null;
    is_active: boolean;
    created_at: string;
    updated_at: string;
}

export interface ImapConnectionReportDto {
    reachable: boolean;
    authenticated: boolean;
    tls_active?: boolean;
    mailbox?: string;
    exists_count?: number | null;
    unseen_count: number | null;
    latency_ms: number;
    message: string;
}

export type SmartLinkKind = 'confluence' | 'gitlab_mr' | 'github_pr' | 'figma' | 'grafana' | 'sentry' | 'generic';

export interface SmartLinkMetadataDto {
    url: string;
    kind: SmartLinkKind | (string & {});
    title: string | null;
    description: string | null;
    site_name: string | null;
    icon_url: string | null;
    image_url: string | null;
    provider_label: string;
}

export interface OpenMergeRequestDto {
    id: number;
    project_id: number;
    iid: number;
    title: string;
    draft: boolean;
    repo_name: string;
    source_branch: string;
    target_branch: string;
    url: string;
    author_username: string | null;
    last_activity_at: string;
}
