export type DevProvider = 'github' | 'gitlab';
export type DevLinkKind = 'branch' | 'commit' | 'pull_request' | 'ci_run';

export interface IssueDevLinkDto {
    id: number;
    issue_id: number;
    dev_integration_id: number;
    kind: DevLinkKind;
    external_id: string;
    title: string;
    url: string;
    repo_name: string;
    branch_name: string | null;
    status: string;
    author_name: string | null;
    metadata: Record<string, unknown>;
    occurred_at: string;
}

export type AutomationRunStatus = 'queued' | 'running' | 'success' | 'partial' | 'failed' | 'skipped_cycle_guard';

export interface AutomationRuleDto {
    id: number;
    organization_id: number;
    project_id: number | null;
    name: string;
    description: string | null;
    is_enabled: boolean;
    trigger_type: string;
    condition_count: number;
    branch_count: number;
    action_count: number;
    trigger_config?: Record<string, unknown>;
    rule_tree?: {
        conditions?: Record<string, unknown>[];
        branches?: Record<string, unknown>[];
        actions?: Record<string, unknown>[];
    };
    webhook_token?: string | null;
    actor_user_id: number;
    last_triggered_at: string | null;
    created_at: string;
    updated_at: string;
}

export interface AutomationRuleRunDto {
    id: number;
    automation_rule_id: number;
    trigger_issue_id: number | null;
    workflow_run_id: string | null;
    status: AutomationRunStatus;
    duration_ms: number | null;
    attempts: number;
    steps_log: Array<{
        step?: string;
        branch?: string;
        action_type?: string;
        status?: string;
        duration_ms?: number;
        attempts?: number;
        detail?: string;
    }>;
    error_message: string | null;
    started_at: string;
    finished_at: string | null;
}

export interface DevIntegrationDto {
    id: number;
    organization_id: number;
    provider: DevProvider;
    name: string;
    repo_filter: string | null;
    smart_transitions_enabled: boolean;
    is_active: boolean;
    webhook_url: string;
    has_api_token: boolean;
    created_at: string;
    updated_at: string;
}

export interface ImportJobDto {
    id: number;
    organization_id: number;
    started_by: number;
    source_type: 'jira_json' | 'jira_csv';
    status: 'pending' | 'running' | 'completed' | 'failed';
    progress_percent: number;
    file_path: string;
    mapping_config: Record<string, unknown>;
    summary: {
        projects_created?: number;
        projects_reused?: number;
        users_created?: number;
        issues_imported?: number;
        comments_imported?: number;
        links_imported?: number;
        attachments_imported?: number;
        key_map?: Record<string, string>;
    };
    error_log: string[];
    started_at: string | null;
    finished_at: string | null;
    created_at: string;
}

export interface AuditLogDto {
    id: number;
    organization_id: number;
    actor_id: number | null;
    actor: { id: number; name: string; email: string } | null;
    category: string;
    action: string;
    target_type: string | null;
    target_id: number | null;
    summary: string;
    diff: Record<string, unknown>;
    ip_address: string | null;
    created_at: string;
}

export interface WebhookDeliveryDto {
    id: number;
    webhook_id: number;
    event_name: string;
    payload: Record<string, unknown>;
    response_status: number | null;
    response_body: string | null;
    attempt: number;
    delivered_at: string;
    error_message: string | null;
}

export interface WebhookDto {
    id: number;
    organization_id: number;
    project_id: number | null;
    name: string;
    url: string;
    events: string[];
    is_active: boolean;
    created_at: string;
    deliveries: WebhookDeliveryDto[];
}
