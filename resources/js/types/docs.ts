import type {
    ApprovalActions,
    ApprovalEventDto,
    ApprovalOutcome,
    ApprovalReviewerDto,
    ApprovalStepDto,
} from './approvals';
import type { UserSummary } from './auth';
import type { IssueTypeDto, MergeRequestSummary, PriorityDto, StatusDto } from './issue';
import type { Project } from './org';

export type PageScope = 'workspace' | 'project';
export type PageAccess = 'public' | 'private';
export type PageSpaceKind = 'workspace' | 'project';
export type PageContentType =
    | 'page'
    | 'blog_post'
    | 'folder'
    | 'database'
    | 'smart_link'
    | 'whiteboard'
    | 'spreadsheet'
    | 'design'
    | 'interface'
    | 'presentation';
export type PageApprovalStatus = 'draft' | 'in_review' | 'approved' | 'changes_requested';
export type PageVerificationStatus = 'unverified' | 'verified' | 'needs_review';
export type TipTapDoc = Record<string, unknown>;

export type DocsPermissionKey =
    | 'view_space'
    | 'create_edit_pages'
    | 'delete_pages'
    | 'export_pages'
    | 'comment_pages'
    | 'restrict_pages'
    | 'admin_space';

export type SpacePermissionSubjectType = 'user' | 'group' | 'project_role' | 'org_members';
export type SpaceGuestRole = 'viewer' | 'commenter' | 'editor';

export interface SpaceSidebarLink {
    id: string;
    label: string;
    url: string;
    icon?: string | null;
}

export interface PageSpaceSettings {
    approval_edit_behavior?: 'mark_edited' | 'reset_status';
    default_open_mode?: 'view' | 'edit';
    default_verify_days?: number;
    allow_public_links?: boolean;
    allow_guest_access?: boolean;
    require_change_requests?: boolean;
    require_approval_to_publish?: boolean;
}

export interface DocsProjectSummary {
    id: number;
    key: string;
    name: string;
    avatar_color: string;
    avatar_url?: string | null;
}

export interface PageSpaceDto {
    id: number;
    organization_id: number;
    key: string;
    name: string;
    description: string | null;
    kind: PageSpaceKind;
    project_id: number | null;
    home_page_id: number | null;
    icon_emoji: string | null;
    cover_color: string | null;
    is_default: boolean;
    sidebar_links: SpaceSidebarLink[];
    settings: PageSpaceSettings;
    archived_at?: string | null;
    created_at?: string;
    updated_at?: string;
    url?: string;
}

export interface DocsSpace {
    scope: PageScope;
    project: DocsProjectSummary | null;
    id?: number;
    key?: string;
    name?: string;
    description?: string | null;
    kind?: PageSpaceKind;
    project_id?: number | null;
    home_page_id?: number | null;
    icon_emoji?: string | null;
    cover_color?: string | null;
    is_default?: boolean;
    sidebar_links?: SpaceSidebarLink[];
    settings?: PageSpaceSettings;
}

export interface SpacePermissionDto {
    id?: number;
    subject_type: SpacePermissionSubjectType;
    subject_id: number;
    label?: string;
    permission: DocsPermissionKey;
}

export interface SpaceGuestDto {
    id: number;
    space_id: number;
    user_id: number;
    page_id: number | null;
    page_title?: string | null;
    role: SpaceGuestRole;
    expires_at: string | null;
    created_at: string;
    user: UserSummary;
}

export interface PagePublicLinkDto {
    id: number;
    page_id: number;
    token: string;
    url: string;
    label: string | null;
    include_subpages: boolean;
    has_password: boolean;
    allow_search_index: boolean;
    expires_at: string | null;
    revoked_at: string | null;
    last_accessed_at: string | null;
    created_at: string;
    created_by?: UserSummary | null;
}

export interface PageTreeItem {
    can_move?: boolean;
    id: number;
    parent_id: number | null;
    space_id?: number | null;
    title: string;
    icon_emoji: string | null;
    access: PageAccess;
    content_type?: PageContentType;
    published_at?: string | null;
    has_restricted_ancestor?: boolean;
    approval_status?: PageApprovalStatus;
    verification_status?: PageVerificationStatus;
    is_locked: boolean;
    archived_at: string | null;
    sort_order: string;
    owned_by_id: number;
    is_favorite: boolean;
    external_url?: string | null;
    updated_at: string;
    url: string;
}

export interface PageLabelDto {
    id: number;
    organization_id: number;
    name: string;
    color: string | null;
}

export type PageWidthMode = 'narrow' | 'wide' | 'max';
export type PageTitleAlign = 'left' | 'center';
export type PageCoverWidth = 'full' | 'fixed';

export interface PageBannerStatus {
    label: string;
    color: 'neutral' | 'yellow' | 'blue' | 'green' | 'purple' | 'red';
}

export interface PageViewProps {
    full_width?: boolean;
    page_width?: PageWidthMode;
    title_align?: PageTitleAlign;
    banner_status?: PageBannerStatus | null;
    compact_density?: boolean;
    show_cover?: boolean;
    show_outline?: boolean;
    cover_image_url?: string | null;
    cover_width?: PageCoverWidth;
    cover_position?: number;
}

export interface PageProperties {
    /** Notes of a whiteboard page. */
    whiteboard?: unknown;
    summary?: string | null;
    owner?: string | null;
    external_url?: string | null;
    database_id?: number | null;
    custom?: Record<string, string>;
}

export interface RestrictedAncestorInfo {
    id: number;
    title: string;
    url?: string;
}

export interface PageDto {
    id: number;
    organization_id: number;
    space_id?: number | null;
    parent_id: number | null;
    title: string;
    slug: string;
    icon_emoji: string | null;
    logo_props: Record<string, unknown> | null;
    cover_color: string | null;
    access: PageAccess;
    content_type?: PageContentType;
    published_at?: string | null;
    approval_status?: PageApprovalStatus;
    edited_after_approval?: boolean;
    verified_at?: string | null;
    verified_by_id?: number | null;
    verified_by?: UserSummary | null;
    verified_until?: string | null;
    verification_status?: PageVerificationStatus;
    has_restricted_ancestor?: boolean;
    restricted_ancestor?: RestrictedAncestorInfo | null;
    is_locked: boolean;
    is_global: boolean;
    scope: PageScope;
    view_props: PageViewProps | null;
    properties?: PageProperties | null;
    content_json: TipTapDoc | null;
    content_version: number;
    owned_by_id: number;
    owner: UserSummary | null;
    project_id: number | null;
    project: DocsProjectSummary | null;
    archived_at: string | null;
    created_at: string;
    updated_at: string;
    is_favorite: boolean;
    labels: PageLabelDto[];
    url: string;
}

export interface DocIssuePreviewFull {
    id: number;
    key: string;
    summary: string;
    status: StatusDto;
    priority: PriorityDto;
    issue_type: IssueTypeDto;
    assignee: UserSummary | null;
    url: string;
    merge_requests?: MergeRequestSummary[];
    restricted: false;
}

export interface DocIssuePreviewRestricted {
    key: string;
    restricted: true;
}

export type DocIssuePreview = DocIssuePreviewFull | DocIssuePreviewRestricted;

export interface LinkedPage {
    id: number;
    title: string;
    icon_emoji: string | null;
    scope: PageScope;
    access: PageAccess;
    project_id: number | null;
    project_key: string | null;
    url: string;
    updated_at: string;
}

export interface PageAssetDto {
    id: number;
    page_id: number;
    filename: string;
    mime_type: string;
    size_bytes: number;
    kind: 'image' | 'video' | 'file';
    url: string;
    download_url: string;
    created_at: string;
}

export type SnapshotReason = 'auto' | 'manual' | 'pre_restore' | 'pre_major_edit' | 'approval';

export interface PageVersionSummary {
    id: number;
    version_number: number;
    title: string;
    snapshot_reason: SnapshotReason;
    version_name?: string | null;
    version_note?: string | null;
    created_at: string;
    author: UserSummary | null;
}

export interface DiffInlineSegment {
    kind: 'unchanged' | 'added' | 'removed';
    text: string;
}

export interface DiffBlock {
    kind: 'unchanged' | 'added' | 'removed' | 'modified';
    node_type?: string;
    old_text: string | null;
    new_text: string | null;
    inline_diff?: DiffInlineSegment[];
}

export interface PageVersionDiff {
    from_version: PageVersionSummary;
    to_version: PageVersionSummary;
    title_changed: boolean;
    old_title: string;
    new_title: string;
    blocks: DiffBlock[];
}

export interface PageWatcherItem {
    id: number;
    page_id: number;
    user_id: number;
    include_subpages: boolean;
    user: UserSummary;
    created_at: string;
}

export interface InlineTaskItem {
    id: number;
    page_id: number;
    page_title: string;
    page_url: string;
    task_key: string;
    body_text: string;
    checked: boolean;
    assignee_id: number | null;
    assignee: UserSummary | null;
    due_date: string | null;
    position: number;
}

export interface ExcerptPayload {
    restricted: boolean;
    page_id?: number;
    page_title?: string | null;
    page_url?: string | null;
    excerpt_name?: string | null;
    content_json?: TipTapDoc | null;
}

export interface ContentByLabelItem {
    id: number;
    title: string;
    icon_emoji: string | null;
    scope: PageScope;
    access: PageAccess;
    url: string;
    excerpt_text?: string | null;
    updated_at: string;
}

export interface PagePropertiesReportRow {
    id: number;
    title: string;
    icon_emoji: string | null;
    url: string;
    properties: PageProperties;
    updated_at: string;
}

export interface WorkspaceTrashDocItem {
    id: number;
    title: string;
    icon_emoji: string | null;
    access: PageAccess;
    parent_id: number | null;
    deleted_at: string;
    deleted_by: number | null;
    deleted_by_user: UserSummary | null;
    can_restore: boolean;
    can_purge: boolean;
}

export interface PageVersionDetail extends PageVersionSummary {
    content_json: TipTapDoc | null;
    content_html: string | null;
}

export interface PageCommentReaction {
    emoji: string;
    count: number;
    reacted: boolean;
}

export interface PageCommentDto {
    id: number;
    page_id: number;
    parent_comment_id: number | null;
    anchor_id: string | null;
    anchor_quote: string | null;
    body_json: TipTapDoc | null;
    body_text: string | null;
    resolved_at: string | null;
    resolved_by_id: number | null;
    edited_at: string | null;
    created_at: string;
    author: UserSummary | null;
    reactions: PageCommentReaction[];
}

export interface PageShareDto {
    id: number;
    subject_type: 'user' | 'group' | 'project_role';
    subject_id: number;
    role: 'viewer' | 'editor';
    label: string;
}

export interface TemplateVariableDescriptor {
    key: string;
    name: string;
    kind: 'input' | 'builtin';
    required?: boolean;
    default_value?: string | null;
}

export interface PageTemplateDto {
    id: number;
    slug: string;
    name: string;
    description: string | null;
    category: string | null;
    icon_emoji: string | null;
    cover_color: string | null;
    content_json: TipTapDoc | null;
    space_id?: number | null;
    project_id?: number | null;
    variables_schema?: TemplateVariableDescriptor[];
    is_system: boolean;
    can_delete: boolean;
}

export type PageApprovalReviewerDto = ApprovalReviewerDto & { user: UserSummary };

/** How a version is published once it is approved. */
export interface PublishDraft {
    version_name: string | null;
    version_note: string | null;
    notify_watchers: boolean;
}

export interface PageApprovalDto extends ApprovalActions {
    id: number;
    page_id: number;
    /** The space it was sent in. An approval counts for publishing only there. */
    space_id: number | null;
    status: PageApprovalStatus;
    /** What happened to the request; `status` only speaks the page's own vocabulary. */
    outcome: ApprovalOutcome;
    invalidated_at: string | null;
    /** The page version that was sent, when one was kept. */
    submitted_version_id: number | null;
    submitted_version_number: number | null;
    has_newer_changes: boolean;
    /** Set when the sent version is to be published once approved. */
    publish?: (PublishDraft & { published_at: string | null }) | null;
    steps: ApprovalStepDto[];
    events: ApprovalEventDto[];
    requested_by_id: number;
    requested_by?: UserSummary | null;
    due_at: string | null;
    content_version_at_request: number;
    content_version_at_decision: number | null;
    edited_after_approval: boolean;
    note: string | null;
    decided_at: string | null;
    created_at: string;
    reviewers: PageApprovalReviewerDto[];
}

export interface PageApprovalsResponse {
    approval_status: PageApprovalStatus;
    edited_after_approval: boolean;
    active: PageApprovalDto | null;
    history: PageApprovalDto[];
    can_submit: boolean;
}

export interface DocStats {
    words: number;
    characters: number;
    paragraphs: number;
    reading_time_seconds: number;
}

export interface DocHeading {
    level: number;
    text: string;
    id: string;
}

export interface DocsPermissions {
    canEdit: boolean;
    canManage: boolean;
    canComment: boolean;
    canCreate: boolean;
    canSaveTemplate: boolean;
    canExport?: boolean;
    canDelete?: boolean;
    canRestrict?: boolean;
    canAdminSpace?: boolean;
    canApprove?: boolean;
    canVerify?: boolean;
    canSuggest?: boolean;
    canApproveChangeRequests?: boolean;
}

export interface DocsGroupSummary {
    id: number;
    name: string;
    slug: string;
}

export interface DocsIndexPayload {
    space: DocsSpace;
    spaces?: PageSpaceDto[];
    project?: Project;
    tree: PageTreeItem[];
    recent: PageTreeItem[];
    mine?: {
        continueWriting: PageTreeItem[];
        sharedWithMe: PageTreeItem[];
        toReview: PageTreeItem[];
        /** The reader's pages that describe work which has since moved on. */
        needsRefresh?: { id: number; title: string; icon_emoji: string | null; url: string; changes: number }[];
    };
    blogPosts?: PageTreeItem[];
    homePage?: PageDto | null;
    templates: PageTemplateDto[];
    canCreate: boolean;
    canAdminSpace?: boolean;
    spacePermissions?: DocsPermissionKey[];
    aiEnabled?: boolean;
}

export interface DocsShowPayload {
    page: PageDto;
    space: DocsSpace;
    spaces?: PageSpaceDto[];
    project?: Project | null;
    tree: PageTreeItem[];
    issuePreviews: Record<string, DocIssuePreview>;
    links: {
        issues: DocIssuePreview[];
        backlinks: LinkedPage[];
        forward_links: LinkedPage[];
    };
    contributors: UserSummary[];
    stats: DocStats;
    headings: DocHeading[];
    assets: PageAssetDto[];
    versions: PageVersionSummary[];
    comments: PageCommentDto[];
    shares: PageShareDto[];
    watchers?: PageWatcherItem[];
    muted?: boolean;
    properties?: PageProperties | null;
    orgLabels: PageLabelDto[];
    projectRoles: { id: number; name: string }[];
    groups?: DocsGroupSummary[];
    templates: PageTemplateDto[];
    permissions: DocsPermissions;
    approval?: PageApprovalDto | null;
    publicLinks?: PagePublicLinkDto[];
    restrictedAncestor?: RestrictedAncestorInfo | null;
    requireChangeRequests?: boolean;
    /** Only in spaces that require approval before publishing. */
    publishing?: { approved_version: { id: number; version_number: number } | null } | null;
    changeRequestCount?: number;
    aiEnabled?: boolean;
}

export interface PublicSubpageTreeItem {
    id: number;
    parent_id: number | null;
    title: string;
    icon_emoji: string | null;
    url: string;
}

export interface PublicDocsShowPayload {
    requiresPassword: boolean;
    /** The link works, but no version of its page is approved yet. */
    notPublished?: boolean;
    token: string;
    rateLimited?: boolean;
    retryAfterSeconds?: number | null;
    link?: {
        label: string | null;
        include_subpages: boolean;
        allow_search_index: boolean;
        expires_at: string | null;
    } | null;
    page?: {
        id: number;
        title: string;
        icon_emoji: string | null;
        cover_color: string | null;
        content_json: TipTapDoc | null;
        updated_at: string;
        space_name?: string | null;
        space_key?: string | null;
        root_page_id: number;
    } | null;
    /** The pages of a design; empty while its changes wait for approval. */
    design?: { number: number; width: number; height: number; text: string; url: string }[] | null;
    /** An interface design; without a file while nothing is drawn or its changes wait for approval. */
    interface?: {
        file_url: string | null;
        is_waiting: boolean;
        fonts: { family: string; files: { weight: number; italic: boolean; url: string }[] }[];
    } | null;
    subpagesTree?: PublicSubpageTreeItem[];
    headings?: DocHeading[];
}

export interface CreatedPageResponse {
    id: number;
    title: string;
    scope: PageScope;
    space_id?: number | null;
    content_type?: PageContentType;
    access: PageAccess;
    parent_id: number | null;
    project_id: number | null;
    content_version: number;
    url: string;
}

export interface SaveContentOk {
    conflict: false;
    id: number;
    title: string;
    content_version: number;
    content_json: TipTapDoc;
    updated_at: string;
    stats: DocStats;
    headings: DocHeading[];
    edited_after_approval?: boolean;
    approval_status?: PageApprovalStatus;
    links?: DocsShowPayload['links'] | null;
}

export interface SaveContentConflict {
    conflict: true;
    current_version: number;
    current_title: string;
    current_content_json: TipTapDoc | null;
    updated_by: string | null;
    updated_at: string;
}

export interface SaveContentChangeRequestRequired {
    change_request_required: true;
    message?: string;
}

export interface PageContentSyncedPayload {
    page_id: number;
    actor_id: number;
    actor_name: string;
    title: string;
    content_version: number;
    updated_at: string;
    content_json?: TipTapDoc | null;
    requires_refresh: boolean;
}

export interface PageMetadataUpdatedPayload {
    page_id: number;
    actor_id: number;
    change: string;
    is_locked: boolean;
    access: PageAccess;
    archived: boolean;
    view_props: PageViewProps | null;
}

export interface PageCommentChangedPayload {
    page_id: number;
    comment_id: number;
    actor_id: number;
    action: string;
    anchor_id: string | null;
}

export interface IssueSearchItem {
    id: number;
    key: string;
    summary: string;
    status: StatusDto | string | null;
    issue_type: IssueTypeDto | string | null;
    url: string;
}

export interface PageSearchItem {
    id: number;
    title: string;
    icon_emoji: string | null;
    scope: PageScope;
    space_id?: number | null;
    space_key?: string | null;
    project_id: number | null;
    project_key: string | null;
    access: PageAccess;
    content_type?: PageContentType;
    approval_status?: PageApprovalStatus;
    verification_status?: PageVerificationStatus;
    snippet?: string | null;
    url: string;
    updated_at?: string;
}

export interface CqlSearchHit extends PageSearchItem {
    rank?: number;
    match_source?: 'title' | 'body' | 'comment' | 'attachment';
}

export interface PageSearchResponse {
    items: CqlSearchHit[];
    total?: number;
    cql_error?: { message: string; position?: number | null } | null;
}

export interface DocsLabelDirectoryItem extends PageLabelDto {
    page_count: number;
}

export interface DocsLabelsPayload {
    labels: DocsLabelDirectoryItem[];
    selectedLabel?: PageLabelDto | null;
    pages?: CqlSearchHit[];
    spaces?: PageSpaceDto[];
    spaceKey?: string | null;
}

export interface DocsAnalyticsDailyPoint {
    day: string;
    views: number;
    unique_readers: number;
}

export interface DocsAnalyticsTopPage {
    id: number;
    title: string;
    icon_emoji: string | null;
    space_key?: string | null;
    url: string;
    views: number;
    unique_readers: number;
    updated_at: string;
}

export interface DocsZeroResultQuery {
    query_text: string;
    search_count: number;
    last_searched_at: string;
}

export interface DocsStalePage {
    id: number;
    title: string;
    icon_emoji: string | null;
    space_key?: string | null;
    url: string;
    updated_at: string;
    days_stale: number;
    verification_status?: PageVerificationStatus;
    owner?: UserSummary | null;
}

export interface SpaceRetentionPolicyDto {
    id?: number;
    space_id: number;
    is_enabled: boolean;
    trash_retention_days: number | null;
    draft_retention_days: number | null;
    archive_stale_days: number | null;
    updated_at?: string | null;
}

export interface DocsAnalyticsPayload {
    space?: DocsSpace | null;
    spaces?: PageSpaceDto[];
    rangeDays: number;
    staleDays: number;
    canManageGovernance: boolean;
    summary: {
        total_views: number;
        unique_readers: number;
        stale_pages_count: number;
        zero_result_count: number;
    };
    daily: DocsAnalyticsDailyPoint[];
    topPages: DocsAnalyticsTopPage[];
    zeroResultQueries: DocsZeroResultQuery[];
    stalePages: DocsStalePage[];
    retentionPolicy?: SpaceRetentionPolicyDto | null;
}

export type StatusBadgeColor = 'neutral' | 'blue' | 'green' | 'yellow' | 'red' | 'purple';

export type DocEditorViewMode = 'rich' | 'source' | 'split';

export type ImportSourceFormat = 'markdown' | 'html' | 'docx' | 'zip' | 'confluence_archive';

export type ImportConflictStrategy = 'skip' | 'overwrite' | 'create_copy';

export type ImportBatchStatus = 'preview' | 'pending' | 'running' | 'completed' | 'failed';

export type ImportWarning = string | { code?: string; path?: string | null; message: string };

export interface ImportPreviewNode {
    temp_id: string;
    parent_temp_id: string | null;
    title: string;
    source_path: string;
    conflict: 'none' | 'exists';
    existing_page_id: number | null;
    warnings: ImportWarning[];
}

export interface ImportPreviewResponse {
    batch_id: number;
    source_format?: ImportSourceFormat;
    total_pages: number;
    assets_count: number;
    tree: ImportPreviewNode[];
    warnings: ImportWarning[];
}

export interface ImportCreatedPage {
    id: number;
    title: string;
    parent_id: number | null;
    url: string;
    action?: 'created' | 'updated' | 'skipped';
}

export interface ImportSummary {
    batch_id: number;
    status: 'completed' | 'failed';
    created: number;
    updated: number;
    skipped: number;
    assets_stored: number;
    pages: ImportCreatedPage[];
    warnings: ImportWarning[];
}

export interface ImportBatchAcceptedResponse {
    batch_id: number;
    status: 'pending' | 'running';
    total_pages: number;
    channel: string;
}

export interface ImportBatchProgress {
    batch_id: number;
    status: ImportBatchStatus;
    processed_pages: number;
    total_pages: number;
    created_count: number;
    updated_count: number;
    skipped_count: number;
    assets_count?: number;
    warnings: ImportWarning[];
    summary?: ImportSummary | null;
    error_message?: string | null;
}

export type DocsCommandIconKey =
    | 'file-plus'
    | 'eye'
    | 'code'
    | 'columns'
    | 'focus'
    | 'maximize'
    | 'copy'
    | 'upload'
    | 'download'
    | 'share'
    | 'history';

export interface DocsCommandAction {
    id: string;
    label: string;
    shortcut?: string;
    icon?: DocsCommandIconKey;
    disabled?: boolean;
    onSelect: () => void;
}

export const DOCS_COMMAND_ACTIONS_EVENT = 'compasify:docs-command-actions';
