import { router } from '@inertiajs/react';
import { ArrowUpDown, ChevronDown, ChevronRight, Clock, History, MessageSquare, Trash2 } from 'lucide-react';
import { useEffect, useMemo, useRef, useState } from 'react';
import { Avatar, AvatarFallback } from '@/components/ui/avatar';
import { Button } from '@/components/ui/button';
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs';
import { type TranslationKey, useTranslation } from '@/i18n';
import type { ActivityDto, CommentDto, WorklogDto } from '@/types/issue';
import { CommentSection } from './CommentSection';

type ActivityTab = 'all' | 'comments' | 'history' | 'worklog';
type SortOrder = 'desc' | 'asc';

type TimelineEntry =
    | { kind: 'comment'; key: string; at: string; comment: CommentDto }
    | { kind: 'activity'; key: string; at: string; activity: ActivityDto }
    | { kind: 'worklog'; key: string; at: string; worklog: WorklogDto };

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

function compareIso(a: string, b: string, order: SortOrder): number {
    const diff = (Date.parse(a) || 0) - (Date.parse(b) || 0);
    return order === 'desc' ? -diff : diff;
}

function formatMinutes(minutes: number): string {
    if (minutes <= 0) return '0m';
    const d = Math.floor(minutes / (8 * 60));
    const rem = minutes % (8 * 60);
    const h = Math.floor(rem / 60);
    const m = rem % 60;
    const parts: string[] = [];
    if (d > 0) parts.push(`${d}d`);
    if (h > 0) parts.push(`${h}h`);
    if (m > 0) parts.push(`${m}m`);
    return parts.join(' ');
}

export function ActivityStream({
    issueId,
    comments,
    activities,
    worklogs,
    canComment,
    focusCommentNonce = 0,
    defaultTab = 'comments',
    onUpdated,
}: {
    issueId: number;
    comments: CommentDto[];
    activities: ActivityDto[];
    worklogs?: WorklogDto[];
    canComment: boolean;
    focusCommentNonce?: number;
    defaultTab?: ActivityTab;
    onUpdated?: () => void;
}) {
    const { t } = useTranslation();
    const [activeTab, setActiveTab] = useState<ActivityTab>(defaultTab);
    const [expanded, setExpanded] = useState(true);
    const [sortOrder, setSortOrder] = useState<SortOrder>('desc');
    const [composerNonce, setComposerNonce] = useState(0);
    const lastFocusRef = useRef(0);

    useEffect(() => {
        setExpanded(true);
    }, [issueId]);

    useEffect(() => {
        if (!focusCommentNonce || focusCommentNonce === lastFocusRef.current) return;
        lastFocusRef.current = focusCommentNonce;
        setExpanded(true);
        setActiveTab((prev) => (prev === 'all' || prev === 'comments' ? prev : 'comments'));
        setComposerNonce(focusCommentNonce);
    }, [focusCommentNonce]);

    const deleteWorklog = (worklogId: number) => {
        router.delete(`/issues/${issueId}/worklogs/${worklogId}`, {
            preserveState: true,
            preserveScroll: true,
            onSuccess: onUpdated,
        });
    };

    const formatActivityAction = (act: ActivityDto) => {
        const actionKey = ACTIVITY_ACTION_KEYS[act.action];
        const actionLabel = actionKey ? t(actionKey) : act.action;
        if (!act.field_name) return actionLabel;
        const fieldKey = ACTIVITY_FIELD_KEYS[act.field_name];
        const fieldLabel = fieldKey ? t(fieldKey) : act.field_name.replace(/_/g, ' ');
        return `${actionLabel} ${fieldLabel}`;
    };

    const sortedComments = useMemo(
        () => [...comments].sort((a, b) => compareIso(a.created_at, b.created_at, sortOrder)),
        [comments, sortOrder],
    );
    const sortedActivities = useMemo(
        () => [...activities].sort((a, b) => compareIso(a.created_at, b.created_at, sortOrder)),
        [activities, sortOrder],
    );
    const sortedWorklogs = useMemo(
        () =>
            [...(worklogs ?? [])].sort((a, b) =>
                compareIso(a.created_at || a.started_at, b.created_at || b.started_at, sortOrder),
            ),
        [worklogs, sortOrder],
    );
    const mergedTimeline = useMemo<TimelineEntry[]>(() => {
        const entries: TimelineEntry[] = [
            ...comments.map((comment): TimelineEntry => ({
                kind: 'comment',
                key: `comment-${comment.id}`,
                at: comment.created_at,
                comment,
            })),
            ...activities
                .filter((act) => act.action !== 'commented' && (worklogs === undefined || act.action !== 'worklog'))
                .map((activity): TimelineEntry => ({
                    kind: 'activity',
                    key: `activity-${activity.id}`,
                    at: activity.created_at,
                    activity,
                })),
            ...(worklogs ?? []).map((worklog): TimelineEntry => ({
                kind: 'worklog',
                key: `worklog-${worklog.id}`,
                at: worklog.created_at || worklog.started_at,
                worklog,
            })),
        ];
        return entries.sort((a, b) => compareIso(a.at, b.at, sortOrder));
    }, [comments, activities, worklogs, sortOrder]);

    const renderActivityItem = (act: ActivityDto) => (
        <div key={act.id} className="flex items-start gap-2.5 text-xs" data-testid={`activity-item-${act.id}`}>
            <Avatar className="h-6 w-6 shrink-0">
                <AvatarFallback className="text-[10px]">
                    {(act.actor?.name ?? 'SY').slice(0, 2).toUpperCase()}
                </AvatarFallback>
            </Avatar>
            <div className="min-w-0 flex-1">
                <p className="text-[var(--text-primary)]">
                    <span className="font-semibold">{act.actor?.name ?? 'System'}</span>{' '}
                    <span className="text-[var(--text-secondary)]">{formatActivityAction(act)}</span>
                </p>
                {(act.old_display || act.new_display) && (
                    <p className="mt-0.5 text-[11px] text-[var(--text-muted)]">
                        {act.old_display && <span className="mr-1.5 line-through">{act.old_display}</span>}
                        {act.old_display && act.new_display && <span className="mr-1.5">→</span>}
                        {act.new_display && (
                            <span className="font-medium text-[var(--text-primary)]">{act.new_display}</span>
                        )}
                    </p>
                )}
                <p className="text-[10px] text-[var(--text-muted)]">{new Date(act.created_at).toLocaleString()}</p>
            </div>
        </div>
    );

    const renderWorklogItem = (wl: WorklogDto) => (
        <div
            key={wl.id}
            data-testid={`worklog-item-${wl.id}`}
            className="flex items-start justify-between gap-2 rounded-md border border-[var(--border-default)] bg-[var(--bg-surface)] p-2.5 text-xs"
        >
            <div className="space-y-1">
                <div className="flex flex-wrap items-center gap-2">
                    <span className="font-semibold text-[var(--text-primary)]">{wl.author.name}</span>
                    <span className="text-[var(--text-secondary)]">{t('issues.loggedWork')}</span>
                    <span className="rounded bg-[var(--accent-subtle)] px-1.5 py-0.5 font-mono text-[11px] font-semibold text-[var(--accent-fg)]">
                        {formatMinutes(wl.time_spent_minutes)}
                    </span>
                    <span className="text-[10px] text-[var(--text-muted)]">
                        {new Date(wl.started_at).toLocaleString()}
                    </span>
                </div>
                {wl.description && <p className="text-[var(--text-secondary)]">{wl.description}</p>}
            </div>
            {wl.can_delete && (
                <button
                    type="button"
                    onClick={() => deleteWorklog(wl.id)}
                    className="cursor-pointer text-[var(--text-muted)] hover:text-[var(--danger-fg)] print:hidden"
                >
                    <Trash2 className="h-3.5 w-3.5" />
                </button>
            )}
        </div>
    );

    return (
        <div className="space-y-3" data-testid="activity-stream">
            <button
                type="button"
                data-testid="activity-toggle-btn"
                aria-expanded={expanded}
                onClick={() => setExpanded((prev) => !prev)}
                className="inline-flex cursor-pointer items-center gap-1 rounded py-0.5 text-xs font-semibold uppercase tracking-wider text-[var(--text-muted)] transition-colors hover:text-[var(--text-primary)]"
            >
                <span>{t('issues.activity')}</span>
                {expanded ? (
                    <ChevronDown className="size-3.5 print:hidden" />
                ) : (
                    <ChevronRight className="size-3.5 print:hidden" />
                )}
            </button>

            {expanded && (
                <Tabs
                    value={activeTab}
                    onValueChange={(value) => {
                        setActiveTab(value as ActivityTab);
                        setComposerNonce(0);
                    }}
                >
                    <div className="flex flex-wrap items-center justify-between gap-2">
                        <TabsList>
                            <TabsTrigger value="all" className="text-xs">
                                {t('issues.tabAll')}
                            </TabsTrigger>
                            <TabsTrigger value="comments" className="gap-1 text-xs">
                                <MessageSquare className="h-3 w-3" />
                                <span>
                                    {t('issues.tabComments')} ({comments.length})
                                </span>
                            </TabsTrigger>
                            <TabsTrigger value="history" className="gap-1 text-xs">
                                <History className="h-3 w-3" />
                                <span>
                                    {t('issues.tabHistory')} ({activities.length})
                                </span>
                            </TabsTrigger>
                            {worklogs && (
                                <TabsTrigger value="worklog" className="gap-1 text-xs">
                                    <Clock className="h-3 w-3" />
                                    <span>
                                        {t('issues.tabWorklog')} ({worklogs.length})
                                    </span>
                                </TabsTrigger>
                            )}
                        </TabsList>

                        <Button
                            type="button"
                            variant="ghost"
                            size="sm"
                            data-testid="activity-sort-btn"
                            aria-label={t(sortOrder === 'desc' ? 'issues.newestFirst' : 'issues.oldestFirst')}
                            onClick={() => setSortOrder((prev) => (prev === 'desc' ? 'asc' : 'desc'))}
                            className="h-7 gap-1.5 px-2 text-xs text-[var(--text-secondary)] print:hidden"
                        >
                            <ArrowUpDown className="size-3.5" />
                            <span>{t(sortOrder === 'desc' ? 'issues.newestFirst' : 'issues.oldestFirst')}</span>
                        </Button>
                    </div>

                    <TabsContent value="all" className="space-y-4 pt-3">
                        {canComment && (
                            <CommentSection
                                issueId={issueId}
                                comments={[]}
                                canComment={canComment}
                                hideEmpty
                                openComposerNonce={activeTab === 'all' ? composerNonce : 0}
                                onUpdated={onUpdated}
                            />
                        )}
                        {mergedTimeline.length === 0 ? (
                            <p className="py-4 text-xs text-[var(--text-muted)]">{t('issues.noActivity')}</p>
                        ) : (
                            <div className="space-y-3" data-testid="activity-merged-timeline">
                                {mergedTimeline.map((entry) => {
                                    if (entry.kind === 'comment') {
                                        return (
                                            <CommentSection
                                                key={entry.key}
                                                issueId={issueId}
                                                comments={[entry.comment]}
                                                canComment={canComment}
                                                showComposer={false}
                                                hideEmpty
                                                onUpdated={onUpdated}
                                            />
                                        );
                                    }
                                    if (entry.kind === 'worklog') return renderWorklogItem(entry.worklog);
                                    return renderActivityItem(entry.activity);
                                })}
                            </div>
                        )}
                    </TabsContent>

                    <TabsContent value="comments" className="pt-3">
                        <CommentSection
                            issueId={issueId}
                            comments={sortedComments}
                            canComment={canComment}
                            openComposerNonce={activeTab === 'comments' ? composerNonce : 0}
                            onUpdated={onUpdated}
                        />
                    </TabsContent>

                    <TabsContent value="history" className="pt-3">
                        {sortedActivities.length === 0 ? (
                            <p className="py-4 text-xs text-[var(--text-muted)]">{t('issues.noActivity')}</p>
                        ) : (
                            <div className="space-y-2.5">{sortedActivities.map(renderActivityItem)}</div>
                        )}
                    </TabsContent>

                    {worklogs && (
                        <TabsContent value="worklog" className="pt-3">
                            {sortedWorklogs.length === 0 ? (
                                <p className="py-4 text-xs text-[var(--text-muted)]">{t('issues.noWorklogs')}</p>
                            ) : (
                                <div className="space-y-2.5">{sortedWorklogs.map(renderWorklogItem)}</div>
                            )}
                        </TabsContent>
                    )}
                </Tabs>
            )}
        </div>
    );
}
