import type { TranslationKey } from '@/i18n';
import type { ActivityDto } from '@/types/issue';

const ACTIVITY_ACTION_KEYS: Record<ActivityDto['action'], TranslationKey> = {
    created: 'issues.activityActions.created',
    updated: 'issues.activityActions.updated',
    commented: 'issues.activityActions.commented',
    worklog: 'issues.activityActions.worklog',
    linked: 'issues.activityActions.linked',
    attached: 'issues.activityActions.attached',
    moved: 'issues.activityActions.moved',
};

const ACTIVITY_FIELD_KEYS: Record<string, TranslationKey> = {
    summary: 'issues.activityFields.summary',
    description: 'issues.activityFields.description',
    issue_type_id: 'issues.activityFields.issue_type_id',
    status_id: 'issues.activityFields.status_id',
    priority_id: 'issues.activityFields.priority_id',
    resolution_id: 'issues.activityFields.resolution_id',
    assignee_id: 'issues.activityFields.assignee_id',
    team_id: 'issues.activityFields.team_id',
    reporter_id: 'issues.activityFields.reporter_id',
    parent_id: 'issues.activityFields.parent_id',
    epic_id: 'issues.activityFields.epic_id',
    sprint_id: 'issues.activityFields.sprint_id',
    story_points: 'issues.activityFields.story_points',
    original_estimate_minutes: 'issues.activityFields.original_estimate_minutes',
    remaining_estimate_minutes: 'issues.activityFields.remaining_estimate_minutes',
    time_spent_minutes: 'issues.activityFields.time_spent_minutes',
    start_date: 'issues.activityFields.start_date',
    due_date: 'issues.activityFields.due_date',
    labels: 'issues.activityFields.labels',
    components: 'issues.activityFields.components',
    fix_versions: 'issues.activityFields.fix_versions',
    affects_versions: 'issues.activityFields.affects_versions',
    security_level_id: 'issues.activityFields.security_level_id',
    flagged: 'issues.activityFields.flagged',
    archived: 'issues.activityFields.archived',
    key: 'issues.activityFields.key',
    project_id: 'issues.activityFields.project_id',
    comment: 'issues.activityFields.comment',
    attachment: 'issues.activityFields.attachment',
    link: 'issues.activityFields.link',
    web_link: 'issues.activityFields.web_link',
};

/** What a person did, in the reader's language, such as "updated due date". */
export function activityLabel(
    activity: { action: string; field_name: string | null },
    t: (key: TranslationKey) => string,
): string {
    const actionKey = ACTIVITY_ACTION_KEYS[activity.action as ActivityDto['action']];
    const action = actionKey ? t(actionKey) : activity.action;
    // "commented" already names its field.
    if (!activity.field_name || activity.action === 'commented') return action;
    const fieldKey = ACTIVITY_FIELD_KEYS[activity.field_name];
    return `${action} ${fieldKey ? t(fieldKey) : activity.field_name.replace(/_/g, ' ')}`;
}
