import { router } from '@inertiajs/react';
import { Clock, History, MessageSquare, Trash2 } from 'lucide-react';
import { Avatar, AvatarFallback } from '@/components/ui/avatar';
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs';
import { useTranslation } from '@/i18n';
import type { ActivityDto, CommentDto, WorklogDto } from '@/types/issue';
import { CommentSection } from './CommentSection';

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
    onUpdated,
}: {
    issueId: number;
    comments: CommentDto[];
    activities: ActivityDto[];
    worklogs?: WorklogDto[];
    canComment: boolean;
    onUpdated?: () => void;
}) {
    const { t } = useTranslation();

    const deleteWorklog = (worklogId: number) => {
        router.delete(`/issues/${issueId}/worklogs/${worklogId}`, {
            preserveState: true,
            preserveScroll: true,
            onSuccess: onUpdated,
        });
    };

    const renderHistoryList = () =>
        activities.length === 0 ? (
            <p className="py-4 text-xs text-[var(--text-muted)]">{t('issues.noActivity')}</p>
        ) : (
            <div className="space-y-2.5">
                {activities.map((act) => (
                    <div key={act.id} className="flex items-start gap-2.5 text-xs">
                        <Avatar className="h-6 w-6 shrink-0">
                            <AvatarFallback className="text-[10px]">
                                {(act.actor?.name ?? 'SY').slice(0, 2).toUpperCase()}
                            </AvatarFallback>
                        </Avatar>
                        <div className="min-w-0 flex-1">
                            <p className="text-[var(--text-primary)]">
                                <span className="font-semibold">{act.actor?.name ?? 'System'}</span>{' '}
                                <span className="text-[var(--text-secondary)]">
                                    {act.action}
                                    {act.field_name ? ` ${act.field_name}` : ''}
                                </span>
                            </p>
                            {(act.old_display || act.new_display) && (
                                <p className="mt-0.5 text-[11px] text-[var(--text-muted)]">
                                    {act.old_display && <span className="line-through mr-1.5">{act.old_display}</span>}
                                    {act.old_display && act.new_display && <span className="mr-1.5">→</span>}
                                    {act.new_display && (
                                        <span className="font-medium text-[var(--text-primary)]">
                                            {act.new_display}
                                        </span>
                                    )}
                                </p>
                            )}
                            <p className="text-[10px] text-[var(--text-muted)]">
                                {new Date(act.created_at).toLocaleString()}
                            </p>
                        </div>
                    </div>
                ))}
            </div>
        );

    const renderWorklogs = () =>
        !worklogs?.length ? (
            <p className="py-4 text-xs text-[var(--text-muted)]">{t('issues.noWorklogs')}</p>
        ) : (
            <div className="space-y-2.5">
                {worklogs.map((wl) => (
                    <div
                        key={wl.id}
                        className="flex items-start justify-between gap-2 rounded-md border border-[var(--border-default)] bg-[var(--bg-surface)] p-2.5 text-xs"
                    >
                        <div className="space-y-1">
                            <div className="flex items-center gap-2">
                                <span className="font-semibold text-[var(--text-primary)]">{wl.author.name}</span>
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
                                className="text-[var(--text-muted)] hover:text-[var(--danger-fg)] cursor-pointer"
                            >
                                <Trash2 className="h-3.5 w-3.5" />
                            </button>
                        )}
                    </div>
                ))}
            </div>
        );

    return (
        <div className="space-y-3" data-testid="activity-stream">
            <h3 className="text-xs font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                {t('issues.activity')}
            </h3>

            <Tabs defaultValue="comments">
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

                <TabsContent value="all" className="space-y-5 pt-3">
                    <CommentSection
                        issueId={issueId}
                        comments={comments}
                        canComment={canComment}
                        onUpdated={onUpdated}
                    />
                    <div className="border-t border-[var(--border-subtle)] pt-4 space-y-3">
                        <h4 className="text-xs font-semibold text-[var(--text-secondary)]">{t('issues.tabHistory')}</h4>
                        {renderHistoryList()}
                    </div>
                </TabsContent>

                <TabsContent value="comments" className="pt-3">
                    <CommentSection
                        issueId={issueId}
                        comments={comments}
                        canComment={canComment}
                        onUpdated={onUpdated}
                    />
                </TabsContent>

                <TabsContent value="history" className="pt-3">
                    {renderHistoryList()}
                </TabsContent>

                {worklogs && (
                    <TabsContent value="worklog" className="pt-3">
                        {renderWorklogs()}
                    </TabsContent>
                )}
            </Tabs>
        </div>
    );
}
