import type { UserSummary } from './auth';
import type { IssueTypeDto, PriorityDto, StatusDto } from './issue';
import type { Project } from './org';

export type PageScope = 'workspace' | 'project';
export type PageAccess = 'public' | 'private';
export type TipTapDoc = Record<string, unknown>;

export interface DocsProjectSummary {
    id: number;
    key: string;
    name: string;
    avatar_color: string;
    avatar_url?: string | null;
}

export interface DocsSpace {
    scope: PageScope;
    project: DocsProjectSummary | null;
}

export interface PageTreeItem {
    can_move?: boolean;
    id: number;
    parent_id: number | null;
    title: string;
    icon_emoji: string | null;
    access: PageAccess;
    is_locked: boolean;
    archived_at: string | null;
    sort_order: string;
    owned_by_id: number;
    is_favorite: boolean;
    updated_at: string;
    url: string;
}

export interface PageLabelDto {
    id: number;
    organization_id: number;
    name: string;
    color: string | null;
}

export interface PageViewProps {
    full_width?: boolean;
    show_cover?: boolean;
    show_outline?: boolean;
}

export interface PageProperties {
    summary?: string | null;
    owner?: string | null;
    custom?: Record<string, string>;
}

export interface PageDto {
    id: number;
    organization_id: number;
    parent_id: number | null;
    title: string;
    slug: string;
    icon_emoji: string | null;
    logo_props: Record<string, unknown> | null;
    cover_color: string | null;
    access: PageAccess;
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

export type SnapshotReason = 'auto' | 'manual' | 'pre_restore' | 'pre_major_edit';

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
    subject_type: 'user' | 'project_role';
    subject_id: number;
    role: 'viewer' | 'editor';
    label: string;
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
    is_system: boolean;
    can_delete: boolean;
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
}

export interface DocsIndexPayload {
    space: DocsSpace;
    project?: Project;
    tree: PageTreeItem[];
    recent: PageTreeItem[];
    templates: PageTemplateDto[];
    canCreate: boolean;
}

export interface DocsShowPayload {
    page: PageDto;
    space: DocsSpace;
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
    templates: PageTemplateDto[];
    permissions: DocsPermissions;
}

export interface CreatedPageResponse {
    id: number;
    title: string;
    scope: PageScope;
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
    project_id: number | null;
    project_key: string | null;
    access: PageAccess;
    url: string;
    updated_at?: string;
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
