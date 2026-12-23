import { Link, router } from '@inertiajs/react';
import {
    ArrowLeftRight,
    ArrowUpDown,
    ChevronDown,
    ChevronRight,
    Clock,
    Link2,
    MessageSquare,
    Plus,
    Trash2,
} from 'lucide-react';
import { type ReactNode, useEffect, useMemo, useRef, useState } from 'react';
import { initials } from '@/components/boards/boardView';
import { IssueTypeIcon, StatusBadge } from '@/components/icons/JiraIcons';
import { Avatar, AvatarFallback, AvatarImage } from '@/components/ui/avatar';
import { Button } from '@/components/ui/button';
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs';
import { Tooltip, TooltipContent, TooltipProvider, TooltipTrigger } from '@/components/ui/tooltip';
import { type TranslationKey, useTranslation } from '@/i18n';
import type { ActivityDto, CommentDto, StatusCategory, StatusDto, WorklogDto } from '@/types/issue';
import { CommentSection } from './CommentSection';

type ActivityTab = 'all' | 'comments' | 'history' | 'worklog';
type SortOrder = 'desc' | 'asc';

type TimelineEntry =
    | { kind: 'comment'; key: string; at: string; comment: CommentDto }
    | { kind: 'activity'; key: string; at: string; activity: ActivityDto }
    | { kind: 'worklog'; key: string; at: string; worklog: WorklogDto };

interface HistoryIssuePreview {
    id: number;
    key: string;
    summary: string;
    url: string;
    status?: { name: string; category?: StatusCategory };
    issue_type?: { slug: string; icon: string; color: string; name: string };
}

const ISSUE_KEY_PATTERN = /\b([A-Z][A-Z0-9_]{1,15}-\d+)\b/g;
const historyIssuePreviewCache = new Map<string, HistoryIssuePreview | null>();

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

const LINK_PREFIX_TRANSLATION_MAP: Record<string, TranslationKey> = {
    blocks: 'issues.linkTypes.blocks',
    'is blocked by': 'issues.linkTypes.is_blocked_by',
    precedes: 'issues.linkTypes.precedes',
    follows: 'issues.linkTypes.follows',
    clones: 'issues.linkTypes.clones',
    'is cloned by': 'issues.linkTypes.is_cloned_by',
    'connects to': 'issues.linkTypes.connects_to',
    'is connected to': 'issues.linkTypes.is_connected_to',
    duplicates: 'issues.linkTypes.duplicates',
    'is duplicated by': 'issues.linkTypes.is_duplicated_by',
    'merged into': 'issues.linkTypes.merged_into',
    'merged from': 'issues.linkTypes.merged_from',
    implements: 'issues.linkTypes.implements',
    'is implemented by': 'issues.linkTypes.is_implemented_by',
    reviews: 'issues.linkTypes.reviews',
    'is reviewed by': 'issues.linkTypes.is_reviewed_by',
    causes: 'issues.linkTypes.causes',
    'is caused by': 'issues.linkTypes.is_caused_by',
    'copied to': 'issues.linkTypes.copied_to',
    'copied from': 'issues.linkTypes.copied_from',
    'relates to': 'issues.linkTypes.relates_to',
    relatesto: 'issues.linkTypes.relates_to',
    copiedto: 'issues.linkTypes.copied_to',
    connectsto: 'issues.linkTypes.connects_to',
    mergedinto: 'issues.linkTypes.merged_into',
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

function formatRelativeTime(iso: string, locale: string, justNowLabel: string): string {
    const ts = Date.parse(iso);
    if (Number.isNaN(ts)) return iso;
    const diffSec = Math.round((ts - Date.now()) / 1000);
    const absSec = Math.abs(diffSec);
    if (absSec < 45) return justNowLabel;

    try {
        const rtf = new Intl.RelativeTimeFormat(locale || 'en', { numeric: 'auto' });
        if (absSec < 3600) return rtf.format(Math.round(diffSec / 60), 'minute');
        if (absSec < 86_400) return rtf.format(Math.round(diffSec / 3600), 'hour');
        if (absSec < 604_800) return rtf.format(Math.round(diffSec / 86_400), 'day');
        if (absSec < 2_592_000) return rtf.format(Math.round(diffSec / 604_800), 'week');
        if (absSec < 31_536_000) return rtf.format(Math.round(diffSec / 2_592_000), 'month');
        return rtf.format(Math.round(diffSec / 31_536_000), 'year');
    } catch {
        return new Date(ts).toLocaleDateString();
    }
}

function extractIssueKeys(text: string | null | undefined): string[] {
    if (!text) return [];
    const keys: string[] = [];
    const regex = new RegExp(ISSUE_KEY_PATTERN.source, 'g');
    let match: RegExpExecArray | null;
    while ((match = regex.exec(text)) !== null) {
        if (match[1]) keys.push(match[1]);
    }
    return keys;
}

function isBaselineCreationRow(act: ActivityDto): boolean {
    return act.action === 'created' && act.field_name !== null;
}

function HistoryIssueChip({
    issueKey,
    preview,
    onSelectIssue,
}: {
    issueKey: string;
    preview?: HistoryIssuePreview | null;
    onSelectIssue?: (target: { id: number; fullUrl: string }) => void;
}) {
    const fullUrl = preview?.url || `/browse/${issueKey}`;

    return (
        <Link
            href={fullUrl}
            data-testid={`history-issue-chip-${issueKey}`}
            onClick={(event) => {
                if (
                    !onSelectIssue ||
                    !preview?.id ||
                    event.button !== 0 ||
                    event.metaKey ||
                    event.ctrlKey ||
                    event.shiftKey ||
                    event.altKey
                ) {
                    return;
                }
                event.preventDefault();
                onSelectIssue({ id: preview.id, fullUrl });
            }}
            className="mx-0.5 inline-flex max-w-full items-center gap-1.5 rounded border border-[var(--border-default)] bg-[var(--bg-canvas)] px-1.5 py-0.5 align-middle text-[11px] leading-tight transition-colors hover:border-[var(--accent-primary)] hover:bg-[var(--accent-subtle)]/40"
        >
            {preview?.issue_type ? (
                <IssueTypeIcon
                    slug={preview.issue_type.slug}
                    icon={preview.issue_type.icon}
                    color={preview.issue_type.color}
                    size={12}
                    className="shrink-0"
                />
            ) : (
                <Link2 className="h-3 w-3 shrink-0 text-[var(--accent-fg)]" />
            )}
            <span className="max-w-[220px] truncate font-medium text-[var(--accent-fg)]">
                {preview?.summary ? `${issueKey}: ${preview.summary}` : issueKey}
            </span>
            {preview?.status?.name && (
                <StatusBadge
                    name={preview.status.name}
                    category={preview.status.category ?? 'to_do'}
                    className="shrink-0 px-1 py-0 text-[10px]"
                />
            )}
        </Link>
    );
}

export function ActivityStream({
    issueId,
    comments,
    activities,
    worklogs,
    statuses = [],
    canComment,
    focusCommentNonce = 0,
    defaultTab = 'comments',
    aiEnabled = false,
    aiProjectId,
    aiContextTitle,
    onSelectIssue,
    onOpenWorklog,
    onUpdated,
}: {
    issueId: number;
    comments: CommentDto[];
    activities: ActivityDto[];
    worklogs?: WorklogDto[];
    statuses?: StatusDto[];
    canComment: boolean;
    focusCommentNonce?: number;
    defaultTab?: ActivityTab;
    aiEnabled?: boolean;
    aiProjectId?: number;
    aiContextTitle?: string;
    onSelectIssue?: (target: { id: number; fullUrl: string }) => void;
    onOpenWorklog?: () => void;
    onUpdated?: () => void;
}) {
    const { t, locale } = useTranslation();
    const [activeTab, setActiveTab] = useState<ActivityTab>(defaultTab);
    const [expanded, setExpanded] = useState(true);
    const [sortOrder, setSortOrder] = useState<SortOrder>('desc');
    const [composerNonce, setComposerNonce] = useState(0);
    const [issuePreviews, setIssuePreviews] = useState<Record<string, HistoryIssuePreview | null>>(() => {
        const initial: Record<string, HistoryIssuePreview | null> = {};
        for (const [k, v] of historyIssuePreviewCache.entries()) {
            initial[k] = v;
        }
        return initial;
    });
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

    const visibleActivities = useMemo(() => activities.filter((act) => !isBaselineCreationRow(act)), [activities]);

    const referencedIssueKeys = useMemo(() => {
        const set = new Set<string>();
        for (const act of visibleActivities) {
            if (act.action === 'created' && !act.field_name) continue;
            for (const key of extractIssueKeys(act.old_display)) set.add(key);
            for (const key of extractIssueKeys(act.new_display)) set.add(key);
        }
        return Array.from(set);
    }, [visibleActivities]);

    useEffect(() => {
        if (!expanded || (activeTab !== 'history' && activeTab !== 'all')) return;
        const missing = referencedIssueKeys.filter((key) => !historyIssuePreviewCache.has(key));
        if (missing.length === 0) return;

        let cancelled = false;
        void Promise.all(
            missing.map(async (key) => {
                try {
                    const res = await fetch(`/issues/preview/${encodeURIComponent(key)}`, {
                        headers: { Accept: 'application/json' },
                    });
                    if (!res.ok) {
                        historyIssuePreviewCache.set(key, null);
                        return [key, null] as const;
                    }
                    const data = (await res.json()) as HistoryIssuePreview;
                    historyIssuePreviewCache.set(key, data);
                    return [key, data] as const;
                } catch {
                    return [key, null] as const;
                }
            }),
        ).then((entries) => {
            if (cancelled) return;
            setIssuePreviews((prev) => {
                const next = { ...prev };
                for (const [k, v] of entries) {
                    next[k] = v;
                }
                return next;
            });
        });

        return () => {
            cancelled = true;
        };
    }, [expanded, activeTab, referencedIssueKeys]);

    const statusCategoryByName = useMemo(() => {
        const map = new Map<string, StatusCategory>();
        for (const st of statuses) {
            map.set(st.name.toLowerCase(), st.category);
        }
        return map;
    }, [statuses]);

    const deleteWorklog = (worklogId: number) => {
        router.delete(`/issues/${issueId}/worklogs/${worklogId}`, {
            preserveState: true,
            preserveScroll: true,
            onSuccess: onUpdated,
        });
    };

    const formatActivityAction = (act: ActivityDto) => {
        if (act.action === 'created' && !act.field_name) {
            return t('issues.historyCreatedWorkItem');
        }
        const actionKey = ACTIVITY_ACTION_KEYS[act.action];
        const actionLabel = actionKey ? t(actionKey) : act.action;
        if (!act.field_name) return actionLabel;
        const fieldKey = ACTIVITY_FIELD_KEYS[act.field_name];
        const fieldLabel = fieldKey ? t(fieldKey) : act.field_name.replace(/_/g, ' ');
        return `${actionLabel} ${fieldLabel}`;
    };

    const renderTextWithIssueChips = (raw: string): ReactNode => {
        const parts: ReactNode[] = [];
        let lastIndex = 0;
        const regex = new RegExp(ISSUE_KEY_PATTERN.source, 'g');
        let match: RegExpExecArray | null;
        while ((match = regex.exec(raw)) !== null) {
            if (match.index > lastIndex) {
                parts.push(raw.slice(lastIndex, match.index));
            }
            const key = match[1];
            parts.push(
                <HistoryIssueChip
                    key={`${key}-${match.index}`}
                    issueKey={key}
                    preview={issuePreviews[key]}
                    onSelectIssue={onSelectIssue}
                />,
            );
            lastIndex = regex.lastIndex;
        }
        if (lastIndex < raw.length) {
            parts.push(raw.slice(lastIndex));
        }
        return parts.length > 0 ? parts : raw;
    };

    const renderRichDisplayValue = (act: ActivityDto, raw: string, isOld: boolean): ReactNode => {
        if (act.field_name === 'status_id') {
            const category = statusCategoryByName.get(raw.toLowerCase()) ?? 'to_do';
            return (
                <StatusBadge
                    name={raw}
                    category={category}
                    className={`mx-0.5 align-middle text-[10px] ${isOld ? 'opacity-75' : ''}`}
                />
            );
        }

        if (act.action === 'linked') {
            const match = raw.match(/^([a-zA-Z ]+?)\s+([A-Z][A-Z0-9_]{1,15}-\d+)$/);
            if (match) {
                const rawPrefix = match[1].trim().toLowerCase();
                const key = match[2];
                const translatedKey = LINK_PREFIX_TRANSLATION_MAP[rawPrefix];
                const prefixText = translatedKey ? t(translatedKey) : match[1].trim();
                return (
                    <span className="inline-flex flex-wrap items-center gap-1 align-middle">
                        <span className="text-[var(--text-secondary)]">{prefixText}</span>
                        <HistoryIssueChip issueKey={key} preview={issuePreviews[key]} onSelectIssue={onSelectIssue} />
                    </span>
                );
            }
        }

        const keys = extractIssueKeys(raw);
        if (keys.length > 0) {
            return (
                <span className={isOld ? 'line-through opacity-75' : undefined}>{renderTextWithIssueChips(raw)}</span>
            );
        }

        return (
            <span
                className={`mx-0.5 inline-flex items-center rounded border px-1.5 py-0.5 align-middle text-[11px] leading-tight ${
                    isOld
                        ? 'border-[var(--border-subtle)] bg-[var(--bg-subtle)] text-[var(--text-muted)] line-through'
                        : 'border-[var(--border-default)] bg-[var(--bg-surface)] font-medium text-[var(--text-primary)]'
                }`}
            >
                {raw}
            </span>
        );
    };

    const sortedComments = useMemo(
        () => [...comments].sort((a, b) => compareIso(a.created_at, b.created_at, sortOrder)),
        [comments, sortOrder],
    );
    const sortedActivities = useMemo(
        () => [...visibleActivities].sort((a, b) => compareIso(a.created_at, b.created_at, sortOrder)),
        [visibleActivities, sortOrder],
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
            ...visibleActivities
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
    }, [comments, visibleActivities, worklogs, sortOrder]);

    const renderActivityItem = (act: ActivityDto) => {
        const actorName = act.actor?.name ?? 'System';
        const showDiff =
            !(act.action === 'created' && !act.field_name) &&
            act.field_name !== 'description' &&
            Boolean(act.old_display || act.new_display);
        const relativeTime = formatRelativeTime(act.created_at, locale, t('issues.justNow'));
        const exactTime = new Date(act.created_at).toLocaleString();

        return (
            <div
                key={act.id}
                className="flex items-start gap-2.5 py-0.5 text-xs leading-6"
                data-testid={`activity-item-${act.id}`}
            >
                <Avatar className="mt-0.5 h-6 w-6 shrink-0">
                    {act.actor?.avatar_url && <AvatarImage src={act.actor.avatar_url} alt="" />}
                    <AvatarFallback className="bg-[var(--bg-subtle)] text-[10px] font-medium text-[var(--text-secondary)]">
                        {initials(actorName)}
                    </AvatarFallback>
                </Avatar>
                <div className="min-w-0 flex-1 text-[var(--text-primary)]">
                    <span className="font-semibold">{actorName}</span>{' '}
                    <span className="text-[var(--text-secondary)]">{formatActivityAction(act)}</span>
                    {showDiff && (
                        <>
                            {' '}
                            {act.old_display && act.new_display ? (
                                <>
                                    <span className="text-[var(--text-muted)]">{t('issues.historyFrom')}</span>{' '}
                                    {renderRichDisplayValue(act, act.old_display, true)}{' '}
                                    <span className="text-[var(--text-muted)]">{t('issues.historyTo')}</span>{' '}
                                    {renderRichDisplayValue(act, act.new_display, false)}
                                </>
                            ) : act.new_display ? (
                                renderRichDisplayValue(act, act.new_display, false)
                            ) : act.old_display ? (
                                renderRichDisplayValue(act, act.old_display, true)
                            ) : null}
                        </>
                    )}{' '}
                    <Tooltip>
                        <TooltipTrigger asChild>
                            <time
                                dateTime={act.created_at}
                                data-testid={`activity-time-${act.id}`}
                                className="cursor-default whitespace-nowrap text-[11px] text-[var(--text-muted)]"
                            >
                                {relativeTime}
                            </time>
                        </TooltipTrigger>
                        <TooltipContent>{exactTime}</TooltipContent>
                    </Tooltip>
                </div>
            </div>
        );
    };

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

    const activeTabLabel = useMemo(() => {
        switch (activeTab) {
            case 'all':
                return t('issues.tabAll');
            case 'comments':
                return comments.length > 0
                    ? `${t('issues.tabComments')} (${comments.length})`
                    : t('issues.tabComments');
            case 'history':
                return visibleActivities.length > 0
                    ? `${t('issues.tabHistory')} (${visibleActivities.length})`
                    : t('issues.tabHistory');
            case 'worklog':
                return worklogs && worklogs.length > 0
                    ? `${t('issues.tabWorklog')} (${worklogs.length})`
                    : t('issues.tabWorklog');
        }
    }, [activeTab, comments.length, visibleActivities.length, worklogs, t]);

    const sortLabel = t(sortOrder === 'desc' ? 'issues.newestFirst' : 'issues.oldestFirst');

    return (
        <TooltipProvider>
            <div className="space-y-2.5" data-testid="activity-stream">
                <Tabs
                    value={activeTab}
                    onValueChange={(value) => {
                        setExpanded(true);
                        setActiveTab(value as ActivityTab);
                        setComposerNonce(0);
                    }}
                >
                    <div className="flex items-center gap-2.5">
                        <button
                            type="button"
                            data-testid="activity-toggle-btn"
                            aria-expanded={expanded}
                            onClick={() => setExpanded((prev) => !prev)}
                            className="inline-flex shrink-0 cursor-pointer items-center gap-1.5 rounded py-0.5 text-xs transition-colors hover:text-[var(--text-primary)]"
                        >
                            <span className="font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                                {t('issues.activity')}
                            </span>
                            <span
                                data-testid="activity-active-tab-label"
                                className="font-normal text-[var(--text-secondary)]"
                            >
                                {activeTabLabel}
                            </span>
                            {expanded ? (
                                <ChevronDown className="size-3.5 text-[var(--text-muted)] print:hidden" />
                            ) : (
                                <ChevronRight className="size-3.5 text-[var(--text-muted)] print:hidden" />
                            )}
                        </button>

                        <div className="hidden min-w-4 flex-1 items-center gap-1 sm:flex" aria-hidden="true">
                            <span className="h-1 w-1 shrink-0 rounded-full bg-[var(--border-strong)]" />
                            <span className="flex-1 border-b border-dotted border-[var(--border-default)]" />
                        </div>

                        <div className="ml-auto flex shrink-0 items-center gap-1 print:hidden">
                            <TabsList className="h-7 gap-0.5 border-transparent bg-[var(--bg-subtle)] p-0.5">
                                <Tooltip>
                                    <TooltipTrigger asChild>
                                        <TabsTrigger
                                            value="all"
                                            data-testid="activity-tab-all"
                                            aria-label={t('issues.tabAll')}
                                            className="h-6 px-2 py-0 text-xs"
                                        >
                                            {t('issues.tabAll')}
                                        </TabsTrigger>
                                    </TooltipTrigger>
                                    <TooltipContent>{t('issues.tabAll')}</TooltipContent>
                                </Tooltip>

                                <Tooltip>
                                    <TooltipTrigger asChild>
                                        <TabsTrigger
                                            value="comments"
                                            data-testid="activity-tab-comments"
                                            aria-label={`${t('issues.tabComments')} (${comments.length})`}
                                            className="h-6 w-7 px-0 py-0"
                                        >
                                            <MessageSquare className="h-3.5 w-3.5" />
                                        </TabsTrigger>
                                    </TooltipTrigger>
                                    <TooltipContent>
                                        {t('issues.tabComments')} ({comments.length})
                                    </TooltipContent>
                                </Tooltip>

                                <Tooltip>
                                    <TooltipTrigger asChild>
                                        <TabsTrigger
                                            value="history"
                                            data-testid="activity-tab-history"
                                            aria-label={`${t('issues.tabHistory')} (${visibleActivities.length})`}
                                            className="h-6 w-7 px-0 py-0"
                                        >
                                            <ArrowLeftRight className="h-3.5 w-3.5" />
                                        </TabsTrigger>
                                    </TooltipTrigger>
                                    <TooltipContent>
                                        {t('issues.tabHistory')} ({visibleActivities.length})
                                    </TooltipContent>
                                </Tooltip>

                                {worklogs && (
                                    <Tooltip>
                                        <TooltipTrigger asChild>
                                            <TabsTrigger
                                                value="worklog"
                                                data-testid="activity-tab-worklog"
                                                aria-label={`${t('issues.tabWorklog')} (${worklogs.length})`}
                                                className="h-6 w-7 px-0 py-0"
                                            >
                                                <Clock className="h-3.5 w-3.5" />
                                            </TabsTrigger>
                                        </TooltipTrigger>
                                        <TooltipContent>
                                            {t('issues.tabWorklog')} ({worklogs.length})
                                        </TooltipContent>
                                    </Tooltip>
                                )}
                            </TabsList>

                            <Tooltip>
                                <TooltipTrigger asChild>
                                    <Button
                                        type="button"
                                        variant="ghost"
                                        size="icon"
                                        data-testid="activity-sort-btn"
                                        aria-label={sortLabel}
                                        onClick={() => setSortOrder((prev) => (prev === 'desc' ? 'asc' : 'desc'))}
                                        className="h-7 w-7 text-[var(--text-muted)] hover:text-[var(--text-primary)]"
                                    >
                                        <ArrowUpDown className="size-3.5" />
                                    </Button>
                                </TooltipTrigger>
                                <TooltipContent>{sortLabel}</TooltipContent>
                            </Tooltip>
                        </div>
                    </div>

                    {expanded && (
                        <>
                            <TabsContent value="all" className="mt-2.5 space-y-4">
                                {canComment && (
                                    <CommentSection
                                        issueId={issueId}
                                        comments={[]}
                                        canComment={canComment}
                                        hideEmpty
                                        openComposerNonce={activeTab === 'all' ? composerNonce : 0}
                                        aiEnabled={aiEnabled}
                                        aiProjectId={aiProjectId}
                                        aiContextTitle={aiContextTitle}
                                        onUpdated={onUpdated}
                                    />
                                )}
                                {mergedTimeline.length === 0 ? (
                                    <p className="py-4 text-xs text-[var(--text-muted)]">{t('issues.noActivity')}</p>
                                ) : (
                                    <div className="space-y-2.5" data-testid="activity-merged-timeline">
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
                                                        aiEnabled={aiEnabled}
                                                        aiProjectId={aiProjectId}
                                                        aiContextTitle={aiContextTitle}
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

                            <TabsContent value="comments" className="mt-2.5">
                                <CommentSection
                                    issueId={issueId}
                                    comments={sortedComments}
                                    canComment={canComment}
                                    openComposerNonce={activeTab === 'comments' ? composerNonce : 0}
                                    aiEnabled={aiEnabled}
                                    aiProjectId={aiProjectId}
                                    aiContextTitle={aiContextTitle}
                                    onUpdated={onUpdated}
                                />
                            </TabsContent>

                            <TabsContent value="history" className="mt-2.5">
                                {sortedActivities.length === 0 ? (
                                    <p className="py-4 text-xs text-[var(--text-muted)]">{t('issues.noActivity')}</p>
                                ) : (
                                    <div className="space-y-2" data-testid="activity-history-list">
                                        {sortedActivities.map(renderActivityItem)}
                                    </div>
                                )}
                            </TabsContent>

                            {worklogs && (
                                <TabsContent value="worklog" className="mt-2.5 space-y-2.5">
                                    {sortedWorklogs.length === 0 ? (
                                        <div className="flex flex-col items-center justify-center gap-2.5 rounded-md border border-dashed border-[var(--border-default)] bg-[var(--bg-surface)]/40 px-4 py-6 text-center">
                                            <p className="text-xs text-[var(--text-muted)]">{t('issues.noWorklogs')}</p>
                                            {onOpenWorklog && (
                                                <Button
                                                    type="button"
                                                    variant="outline"
                                                    size="sm"
                                                    onClick={onOpenWorklog}
                                                    data-testid="activity-log-work-btn"
                                                    className="h-8 gap-1.5 text-xs print:hidden"
                                                >
                                                    <Clock className="h-3.5 w-3.5 text-amber-500" />
                                                    <span>{t('issues.logWorkTitle')}</span>
                                                </Button>
                                            )}
                                        </div>
                                    ) : (
                                        <>
                                            {onOpenWorklog && (
                                                <div className="flex justify-end print:hidden">
                                                    <Button
                                                        type="button"
                                                        variant="outline"
                                                        size="sm"
                                                        onClick={onOpenWorklog}
                                                        data-testid="activity-log-work-btn"
                                                        className="h-7 gap-1 text-xs"
                                                    >
                                                        <Plus className="h-3.5 w-3.5" />
                                                        <span>{t('issues.logWorkTitle')}</span>
                                                    </Button>
                                                </div>
                                            )}
                                            <div className="space-y-2.5">{sortedWorklogs.map(renderWorklogItem)}</div>
                                        </>
                                    )}
                                </TabsContent>
                            )}
                        </>
                    )}
                </Tabs>
            </div>
        </TooltipProvider>
    );
}
