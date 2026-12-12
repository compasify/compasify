import { Link, router, usePage } from '@inertiajs/react';
import { useEcho } from '@laravel/echo-react';
import { Bell, Check, CheckCheck } from 'lucide-react';
import { useCallback, useEffect, useState } from 'react';
import { Button } from '@/components/ui/button';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { useTranslation } from '@/i18n';
import { buildJsonHeaders } from '@/lib/http';
import type { SharedPageProps } from '@/types/auth';
import type { NotificationDto } from '@/types/issue';

type UserNotificationPayload = {
    notification_id: number;
    issue_id: number | null;
    event_type: string;
    title: string;
    body: string;
    url: string;
    unread_count: number;
};

function NotificationListener({
    userId,
    onIncoming,
}: {
    userId: number;
    onIncoming: (payload: UserNotificationPayload) => void;
}) {
    useEcho<UserNotificationPayload>(`users.${userId}`, 'UserNotificationCreated', (payload) => {
        onIncoming(payload);
    });
    return null;
}

export function NotificationBell() {
    const { t } = useTranslation();
    const { auth } = usePage<SharedPageProps>().props;
    const userId = auth.user?.id ?? null;

    const [open, setOpen] = useState(false);
    const [loading, setLoading] = useState(false);
    const [items, setItems] = useState<NotificationDto[]>([]);
    const [unreadCount, setUnreadCount] = useState<number>(auth.unreadNotificationsCount ?? 0);

    useEffect(() => {
        setUnreadCount(auth.unreadNotificationsCount ?? 0);
    }, [auth.unreadNotificationsCount]);

    const fetchNotifications = useCallback(async () => {
        setLoading(true);
        try {
            const res = await fetch('/notifications', {
                headers: { Accept: 'application/json' },
            });
            if (res.ok) {
                const data = (await res.json()) as {
                    notifications: NotificationDto[];
                    unread_count: number;
                };
                setItems(data.notifications);
                setUnreadCount(data.unread_count);
            }
        } finally {
            setLoading(false);
        }
    }, []);

    useEffect(() => {
        if (open) {
            void fetchNotifications();
        }
    }, [open, fetchNotifications]);

    const handleIncoming = useCallback(
        (payload: UserNotificationPayload) => {
            setUnreadCount(payload.unread_count);
            setItems((prev) => [
                {
                    id: payload.notification_id,
                    organization_id: 0,
                    user_id: userId ?? 0,
                    issue_id: payload.issue_id,
                    actor_id: null,
                    event_type: payload.event_type,
                    title: payload.title,
                    body: payload.body,
                    url: payload.url,
                    read_at: null,
                    created_at: new Date().toISOString(),
                },
                ...prev.filter((n) => n.id !== payload.notification_id),
            ]);
        },
        [userId],
    );

    const markRead = async (notif: NotificationDto) => {
        if (!notif.read_at) {
            const res = await fetch(`/notifications/${notif.id}/read`, {
                method: 'POST',
                headers: buildJsonHeaders(),
            });
            if (res.ok) {
                const data = (await res.json()) as { unread_count: number };
                setUnreadCount(data.unread_count);
                setItems((prev) =>
                    prev.map((n) => (n.id === notif.id ? { ...n, read_at: new Date().toISOString() } : n)),
                );
            }
        }
        setOpen(false);
        router.visit(notif.url);
    };

    const markAllRead = async () => {
        const res = await fetch('/notifications/read-all', {
            method: 'POST',
            headers: buildJsonHeaders(),
        });
        if (res.ok) {
            setUnreadCount(0);
            setItems((prev) => prev.map((n) => ({ ...n, read_at: n.read_at ?? new Date().toISOString() })));
        }
    };

    return (
        <>
            {userId !== null && <NotificationListener userId={userId} onIncoming={handleIncoming} />}
            <Popover open={open} onOpenChange={setOpen}>
                <PopoverTrigger asChild>
                    <Button
                        type="button"
                        variant="ghost"
                        size="icon"
                        aria-label={t('nav.notifications')}
                        data-testid="notification-bell"
                        className="relative h-8 w-8"
                    >
                        <Bell className="h-4 w-4" />
                        {unreadCount > 0 && (
                            <span
                                data-testid="notification-badge"
                                className="absolute -top-0.5 -right-0.5 flex h-4 min-w-4 items-center justify-center rounded-full bg-[#C9372C] px-1 text-[10px] font-bold text-white"
                            >
                                {unreadCount > 99 ? '99+' : unreadCount}
                            </span>
                        )}
                    </Button>
                </PopoverTrigger>
                <PopoverContent align="end" className="w-96 p-0" data-testid="notification-dropdown">
                    <div className="flex items-center justify-between border-b border-[var(--border-default)] px-3.5 py-2.5">
                        <div className="flex items-center gap-2">
                            <h4 className="text-sm font-semibold">{t('nav.notifications')}</h4>
                            {unreadCount > 0 && (
                                <span className="rounded-full bg-[var(--accent-subtle)] px-2 py-0.5 text-[11px] font-medium text-[var(--accent-fg)]">
                                    {unreadCount} {t('nav.unread')}
                                </span>
                            )}
                        </div>
                        {unreadCount > 0 && (
                            <button
                                type="button"
                                onClick={markAllRead}
                                data-testid="mark-all-read-btn"
                                className="inline-flex items-center gap-1 text-xs font-medium text-[var(--accent-fg)] hover:underline cursor-pointer"
                            >
                                <CheckCheck className="h-3.5 w-3.5" />
                                <span>{t('nav.markAllRead')}</span>
                            </button>
                        )}
                    </div>
                    <div className="max-h-96 overflow-y-auto divide-y divide-[var(--border-subtle)]">
                        {loading ? (
                            <div className="py-6 text-center text-xs text-[var(--text-muted)]">
                                {t('common.loading')}
                            </div>
                        ) : items.length === 0 ? (
                            <div className="py-6 px-4 text-center text-xs text-[var(--text-muted)]">
                                {t('nav.notificationsEmpty')}
                            </div>
                        ) : (
                            items.map((notif) => (
                                <button
                                    key={notif.id}
                                    type="button"
                                    onClick={() => markRead(notif)}
                                    className={`flex w-full items-start gap-2.5 px-3.5 py-2.5 text-left transition-colors hover:bg-[var(--bg-hover)] cursor-pointer ${
                                        notif.read_at ? 'opacity-70' : 'bg-[var(--accent-subtle)]/35'
                                    }`}
                                >
                                    <span
                                        className={`mt-1.5 h-2 w-2 shrink-0 rounded-full ${
                                            notif.read_at ? 'bg-transparent' : 'bg-[var(--accent-primary)]'
                                        }`}
                                    />
                                    <div className="min-w-0 flex-1">
                                        <p className="truncate text-xs font-semibold text-[var(--text-primary)]">
                                            {notif.title}
                                        </p>
                                        <p className="mt-0.5 line-clamp-2 text-xs text-[var(--text-secondary)]">
                                            {notif.body}
                                        </p>
                                    </div>
                                    {notif.read_at && (
                                        <Check className="mt-1 h-3 w-3 shrink-0 text-[var(--text-muted)]" />
                                    )}
                                </button>
                            ))
                        )}
                    </div>
                    <div className="flex items-center justify-between border-t border-[var(--border-default)] bg-[var(--bg-surface)] px-3.5 py-2">
                        <Link
                            href="/notifications/inbox"
                            onClick={() => setOpen(false)}
                            data-testid="notification-open-inbox-link"
                            className="text-[11px] font-medium text-[var(--accent-fg)] hover:underline"
                        >
                            {t('inbox.openInbox')}
                        </Link>
                        <Link
                            href="/organizations/notification-schemes"
                            onClick={() => setOpen(false)}
                            className="text-[11px] font-medium text-[var(--text-secondary)] hover:underline"
                        >
                            {t('nav.notificationSchemes')}
                        </Link>
                    </div>
                </PopoverContent>
            </Popover>
        </>
    );
}
