import { CircleUser, ExternalLink, Eye, FolderKanban, Trash2 } from 'lucide-react';
import { useCallback, useEffect, useState } from 'react';
import { toast } from 'sonner';
import { SettingsOptions } from '@/components/admin/SettingsParts';
import { ConfirmDialog } from '@/components/approvals/ConfirmDialog';
import { Button } from '@/components/ui/button';
import { CopyableText } from '@/components/ui/copyable-text';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { useTranslation } from '@/i18n';
import { buildJsonHeaders } from '@/lib/http';

type FeedScope = 'project' | 'my_tasks' | 'assigned_and_watching';

interface CalendarFeed {
    id: number;
    name: string;
    scope: FeedScope;
    last_accessed_at: string | null;
}

const SCOPE_TITLE = {
    project: 'calendarSync.scopeProject',
    my_tasks: 'calendarSync.scopeMyTasks',
    assigned_and_watching: 'calendarSync.scopeWatching',
} as const;

/** Hands out a private link that other calendar apps read, and lists the links already in use. */
export function CalendarSyncDialog({
    open,
    onOpenChange,
    project,
}: {
    open: boolean;
    onOpenChange: (open: boolean) => void;
    project: { id: number; name: string };
}) {
    const { t, locale } = useTranslation();
    const [feeds, setFeeds] = useState<CalendarFeed[]>([]);
    const [scope, setScope] = useState<FeedScope>('project');
    const [createdUrl, setCreatedUrl] = useState<string | null>(null);
    const [revoking, setRevoking] = useState<CalendarFeed | null>(null);
    const [busy, setBusy] = useState(false);

    const loadFeeds = useCallback(async () => {
        try {
            const res = await fetch('/calendar/feeds', { headers: { Accept: 'application/json' } });
            if (!res.ok) throw new Error();
            setFeeds(((await res.json()) as { feeds: CalendarFeed[] }).feeds);
        } catch {
            toast.error(t('calendarSync.loadFailed'));
        }
    }, [t]);

    useEffect(() => {
        if (!open) return;
        setCreatedUrl(null);
        void loadFeeds();
    }, [open, loadFeeds]);

    const createFeed = async () => {
        setBusy(true);
        try {
            const res = await fetch('/calendar/feeds', {
                method: 'POST',
                headers: buildJsonHeaders(),
                body: JSON.stringify({
                    // Calendar apps show this as the calendar's name.
                    name: scope === 'project' ? project.name : t(SCOPE_TITLE[scope]),
                    scope,
                    project_id: scope === 'project' ? project.id : null,
                }),
            });
            if (!res.ok) throw new Error();
            const { feed_url } = (await res.json()) as { feed_url: string };
            setCreatedUrl(`${window.location.origin}${feed_url}`);
            void loadFeeds();
        } catch {
            toast.error(t('calendarSync.createFailed'));
        } finally {
            setBusy(false);
        }
    };

    const revokeFeed = async (feed: CalendarFeed) => {
        try {
            const res = await fetch(`/calendar/feeds/${feed.id}`, { method: 'DELETE', headers: buildJsonHeaders() });
            if (!res.ok) throw new Error();
            setFeeds((current) => current.filter((item) => item.id !== feed.id));
            // The link on screen may be the one just turned off.
            setCreatedUrl(null);
            toast.success(t('calendarSync.revoked'));
        } catch {
            toast.error(t('calendarSync.revokeFailed'));
        }
    };

    const apps = createdUrl
        ? [
              {
                  name: 'Google Calendar',
                  hint: t('calendarSync.googleHint'),
                  href: 'https://calendar.google.com/calendar/u/0/r/settings/addbyurl',
              },
              {
                  name: 'Outlook',
                  hint: t('calendarSync.outlookHint'),
                  href: 'https://outlook.office.com/calendar/addcalendar',
              },
              {
                  name: 'Apple Calendar',
                  hint: t('calendarSync.appleHint'),
                  href: createdUrl.replace(/^https?:/, 'webcal:'),
              },
          ]
        : [];

    return (
        <>
            <Dialog open={open} onOpenChange={onOpenChange}>
                <DialogContent className="max-w-lg" data-testid="calendar-sync-dialog">
                    <DialogHeader>
                        <DialogTitle>{t(createdUrl ? 'calendarSync.readyTitle' : 'calendarSync.title')}</DialogTitle>
                        <DialogDescription>
                            {t(createdUrl ? 'calendarSync.readyDescription' : 'calendarSync.description')}
                        </DialogDescription>
                    </DialogHeader>

                    <div className="scrollbar-thin max-h-[65vh] space-y-5 overflow-y-auto">
                        {createdUrl ? (
                            <>
                                <div className="space-y-1.5">
                                    <CopyableText
                                        text={createdUrl}
                                        label={t('calendarSync.readyTitle')}
                                        data-testid="calendar-feed-url"
                                    />
                                    <p className="text-xs text-[var(--text-muted)]">{t('calendarSync.keepPrivate')}</p>
                                </div>
                                <div className="space-y-1.5">
                                    <ul className="divide-y divide-[var(--border-subtle)] rounded-lg border border-[var(--border-default)]">
                                        {apps.map((app) => (
                                            <li key={app.name} className="flex items-center gap-3 px-4 py-3">
                                                <div className="min-w-0 flex-1">
                                                    <p className="text-sm font-medium">{app.name}</p>
                                                    <p className="text-xs text-[var(--text-muted)]">{app.hint}</p>
                                                </div>
                                                <Button asChild variant="outline" size="sm">
                                                    <a href={app.href} target="_blank" rel="noreferrer">
                                                        {t('calendarSync.openApp')}
                                                        <ExternalLink className="size-3.5" />
                                                    </a>
                                                </Button>
                                            </li>
                                        ))}
                                    </ul>
                                    <p className="text-xs text-[var(--text-muted)]">{t('calendarSync.reachable')}</p>
                                </div>
                            </>
                        ) : (
                            <>
                                <div className="space-y-2">
                                    <p className="text-sm font-medium">{t('calendarSync.scopeLabel')}</p>
                                    <SettingsOptions<FeedScope>
                                        label={t('calendarSync.scopeLabel')}
                                        className="overflow-hidden rounded-lg border border-[var(--border-default)]"
                                        value={scope}
                                        onChange={setScope}
                                        options={[
                                            {
                                                value: 'project',
                                                icon: FolderKanban,
                                                title: t(SCOPE_TITLE.project),
                                                description: t('calendarSync.scopeProjectHint', {
                                                    project: project.name,
                                                }),
                                                testId: 'calendar-feed-scope-project',
                                            },
                                            {
                                                value: 'my_tasks',
                                                icon: CircleUser,
                                                title: t(SCOPE_TITLE.my_tasks),
                                                description: t('calendarSync.scopeMyTasksHint'),
                                                testId: 'calendar-feed-scope-my-tasks',
                                            },
                                            {
                                                value: 'assigned_and_watching',
                                                icon: Eye,
                                                title: t(SCOPE_TITLE.assigned_and_watching),
                                                description: t('calendarSync.scopeWatchingHint'),
                                                testId: 'calendar-feed-scope-watching',
                                            },
                                        ]}
                                    />
                                </div>
                                {feeds.length > 0 && (
                                    <div className="space-y-2">
                                        <p className="text-sm font-medium">
                                            {t('calendarSync.activeLinks', { count: feeds.length })}
                                        </p>
                                        <ul className="divide-y divide-[var(--border-subtle)] rounded-lg border border-[var(--border-default)]">
                                            {feeds.map((feed) => (
                                                <li key={feed.id} className="flex items-center gap-3 py-2 pr-2 pl-4">
                                                    <div className="min-w-0 flex-1">
                                                        <p className="truncate text-sm">{feed.name}</p>
                                                        <p className="text-xs text-[var(--text-muted)]">
                                                            {feed.last_accessed_at
                                                                ? t('calendarSync.lastRead', {
                                                                      date: new Date(
                                                                          feed.last_accessed_at,
                                                                      ).toLocaleString(
                                                                          locale === 'vi' ? 'vi-VN' : 'en-US',
                                                                          { dateStyle: 'medium', timeStyle: 'short' },
                                                                      ),
                                                                  })
                                                                : t('calendarSync.neverRead')}
                                                        </p>
                                                    </div>
                                                    <Button
                                                        type="button"
                                                        size="icon"
                                                        variant="ghost"
                                                        className="size-8 text-[var(--text-muted)] hover:text-[var(--danger-fg)]"
                                                        title={t('calendarSync.revoke')}
                                                        aria-label={`${t('calendarSync.revoke')}: ${feed.name}`}
                                                        data-testid={`calendar-feed-revoke-${feed.id}`}
                                                        onClick={() => setRevoking(feed)}
                                                    >
                                                        <Trash2 className="size-4" />
                                                    </Button>
                                                </li>
                                            ))}
                                        </ul>
                                    </div>
                                )}
                            </>
                        )}
                    </div>

                    <div className="flex justify-end pt-5">
                        {createdUrl ? (
                            <Button type="button" onClick={() => onOpenChange(false)}>
                                {t('calendarSync.done')}
                            </Button>
                        ) : (
                            <Button
                                type="button"
                                disabled={busy}
                                data-testid="calendar-feed-create"
                                onClick={() => void createFeed()}
                            >
                                {t('calendarSync.generateFeed')}
                            </Button>
                        )}
                    </div>
                </DialogContent>
            </Dialog>
            <ConfirmDialog
                open={revoking !== null}
                onOpenChange={(next) => !next && setRevoking(null)}
                title={t('calendarSync.revokeTitle', { name: revoking?.name ?? '' })}
                description={t('calendarSync.revokeDescription')}
                confirmLabel={t('calendarSync.revoke')}
                cancelLabel={t('common.cancel')}
                destructive
                onConfirm={() => revoking && void revokeFeed(revoking)}
            />
        </>
    );
}
