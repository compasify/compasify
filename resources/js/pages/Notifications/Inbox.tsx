import { Head, router } from '@inertiajs/react';
import {
    AtSign,
    Bell,
    BellOff,
    Check,
    CheckCheck,
    Inbox as InboxIcon,
    Mail,
    MailOpen,
    SlidersHorizontal,
    UserCheck,
} from 'lucide-react';
import { useEffect, useMemo, useState } from 'react';
import { toast } from 'sonner';
import { EmptyState } from '@/components/empty/EmptyState';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Switch } from '@/components/ui/switch';
import { useTranslation } from '@/i18n';
import { AppShell } from '@/layouts/AppShell';
import { buildJsonHeaders } from '@/lib/http';
import type { InboxNotificationDto, NotificationEmailMode, NotificationPreferencesDto } from '@/types/issue';

type InboxTab = 'all' | 'unread' | 'mentions' | 'assigned';

interface InboxCounts {
    all: number;
    unread: number;
    mentions: number;
    assigned: number;
}

const UTC_HOURS = Array.from({ length: 24 }, (_, hour) => hour);

function formatUtcHour(hour: number): string {
    return `${String(hour).padStart(2, '0')}:00 UTC`;
}

function formatTimestamp(iso: string): string {
    try {
        const d = new Date(iso);
        if (Number.isNaN(d.getTime())) return iso;
        return d.toLocaleString(undefined, {
            month: 'short',
            day: 'numeric',
            hour: '2-digit',
            minute: '2-digit',
        });
    } catch {
        return iso;
    }
}

export default function NotificationInbox({
    notifications = [],
    unreadCount = 0,
    counts = { all: 0, unread: 0, mentions: 0, assigned: 0 },
    activeTab = 'all',
    mutedIssueIds = [],
    preferences = { channel_in_app: true, email_mode: 'instant', digest_hour_utc: 8 },
}: {
    notifications?: InboxNotificationDto[];
    unreadCount?: number;
    counts?: InboxCounts;
    activeTab?: InboxTab;
    mutedIssueIds?: number[];
    preferences?: NotificationPreferencesDto;
}) {
    const { t } = useTranslation();
    const [items, setItems] = useState<InboxNotificationDto[]>(notifications);
    const [unread, setUnread] = useState<number>(unreadCount);
    const [tabCounts, setTabCounts] = useState<InboxCounts>(counts);
    const [mutedIds, setMutedIds] = useState<number[]>(mutedIssueIds);

    const [channelInApp, setChannelInApp] = useState<boolean>(preferences.channel_in_app);
    const [emailMode, setEmailMode] = useState<NotificationEmailMode>(preferences.email_mode);
    const [digestHourUtc, setDigestHourUtc] = useState<number>(preferences.digest_hour_utc ?? 8);
    const [savingPrefs, setSavingPrefs] = useState(false);
    const [busyId, setBusyId] = useState<number | null>(null);
    const [markingAll, setMarkingAll] = useState(false);

    useEffect(() => {
        setItems(notifications);
        setUnread(unreadCount);
        setTabCounts(counts);
        setMutedIds(mutedIssueIds);
    }, [notifications, unreadCount, counts, mutedIssueIds]);

    useEffect(() => {
        setChannelInApp(preferences.channel_in_app);
        setEmailMode(preferences.email_mode);
        setDigestHourUtc(preferences.digest_hour_utc ?? 8);
    }, [preferences]);

    const mutedSet = useMemo(() => new Set(mutedIds), [mutedIds]);

    const switchTab = (tab: InboxTab) => {
        router.get('/notifications/inbox', tab === 'all' ? {} : { tab }, {
            preserveState: true,
            preserveScroll: true,
            replace: true,
        });
    };

    const handleMarkAllRead = async () => {
        if (markingAll || unread === 0) return;
        setMarkingAll(true);
        try {
            const res = await fetch('/notifications/read-all', {
                method: 'POST',
                headers: buildJsonHeaders(),
            });
            if (!res.ok) return;
            const now = new Date().toISOString();
            setUnread(0);
            setTabCounts((prev) => ({ ...prev, unread: 0 }));
            setItems((prev) => (activeTab === 'unread' ? [] : prev.map((n) => ({ ...n, read_at: n.read_at ?? now }))));
            toast.success(t('inbox.markedAllToast'));
        } finally {
            setMarkingAll(false);
        }
    };

    const handleToggleRead = async (notif: InboxNotificationDto) => {
        setBusyId(notif.id);
        const markAsRead = !notif.read_at;
        try {
            const endpoint = markAsRead ? `/notifications/${notif.id}/read` : `/notifications/${notif.id}/unread`;
            const res = await fetch(endpoint, {
                method: 'POST',
                headers: buildJsonHeaders(),
            });
            if (!res.ok) return;
            const data = (await res.json().catch(() => ({}))) as { unread_count?: number };
            const nextUnread =
                typeof data.unread_count === 'number' ? data.unread_count : Math.max(0, unread + (markAsRead ? -1 : 1));
            setUnread(nextUnread);
            setTabCounts((prev) => ({ ...prev, unread: nextUnread }));

            if (markAsRead && activeTab === 'unread') {
                setItems((prev) => prev.filter((n) => n.id !== notif.id));
            } else {
                const nextReadAt = markAsRead ? new Date().toISOString() : null;
                setItems((prev) => prev.map((n) => (n.id === notif.id ? { ...n, read_at: nextReadAt } : n)));
            }
        } finally {
            setBusyId(null);
        }
    };

    const handleOpenNotification = async (notif: InboxNotificationDto) => {
        if (!notif.read_at) {
            await fetch(`/notifications/${notif.id}/read`, {
                method: 'POST',
                headers: buildJsonHeaders(),
            }).catch(() => {});
        }
        router.visit(notif.url);
    };

    const handleToggleMute = async (issueId: number) => {
        const currentlyMuted = mutedSet.has(issueId);
        const res = await fetch(`/issues/${issueId}/mute`, {
            method: currentlyMuted ? 'DELETE' : 'POST',
            headers: buildJsonHeaders(),
        });
        if (!res.ok) return;
        setMutedIds((prev) => (currentlyMuted ? prev.filter((id) => id !== issueId) : [...prev, issueId]));
        setItems((prev) => prev.map((n) => (n.issue_id === issueId ? { ...n, is_muted: !currentlyMuted } : n)));
        toast.success(currentlyMuted ? t('inbox.unmutedToast') : t('inbox.mutedToast'));
    };

    const handleSavePreferences = async (e: React.FormEvent) => {
        e.preventDefault();
        if (savingPrefs) return;
        setSavingPrefs(true);
        try {
            const res = await fetch('/notifications/preferences', {
                method: 'PATCH',
                headers: buildJsonHeaders(),
                body: JSON.stringify({
                    channel_in_app: channelInApp,
                    email_mode: emailMode,
                    digest_hour_utc: digestHourUtc,
                }),
            });
            if (!res.ok) {
                toast.error(t('inbox.preferencesFailed'));
                return;
            }
            toast.success(t('inbox.preferencesSaved'));
        } finally {
            setSavingPrefs(false);
        }
    };

    const tabs: { key: InboxTab; label: string; count: number; icon: typeof InboxIcon }[] = [
        { key: 'all', label: t('inbox.tabs.all'), count: tabCounts.all, icon: InboxIcon },
        { key: 'unread', label: t('inbox.tabs.unread'), count: tabCounts.unread, icon: Bell },
        { key: 'mentions', label: t('inbox.tabs.mentions'), count: tabCounts.mentions, icon: AtSign },
        { key: 'assigned', label: t('inbox.tabs.assigned'), count: tabCounts.assigned, icon: UserCheck },
    ];

    const emailOptions: { value: NotificationEmailMode; label: string; desc: string }[] = [
        { value: 'instant', label: t('inbox.emailInstant'), desc: t('inbox.emailInstantDesc') },
        { value: 'digest', label: t('inbox.emailDigest'), desc: t('inbox.emailDigestDesc') },
        { value: 'off', label: t('inbox.emailOff'), desc: t('inbox.emailOffDesc') },
    ];

    return (
        <AppShell>
            <Head title={t('inbox.title')} />
            <div className="space-y-6" data-testid="notifications-inbox-page">
                <div className="flex flex-wrap items-start justify-between gap-4">
                    <div>
                        <h1 className="text-2xl font-bold tracking-tight" data-testid="inbox-title">
                            {t('inbox.title')}
                        </h1>
                        <p className="mt-1 text-sm text-[var(--text-muted)]">{t('inbox.subtitle')}</p>
                    </div>
                    <Button
                        type="button"
                        variant="outline"
                        size="sm"
                        disabled={unread === 0 || markingAll}
                        onClick={() => void handleMarkAllRead()}
                        data-testid="inbox-mark-all-read"
                        className="gap-1.5"
                    >
                        <CheckCheck className="h-4 w-4" />
                        <span>{t('inbox.markAllRead')}</span>
                    </Button>
                </div>

                <div className="grid gap-6 lg:grid-cols-3">
                    {/* Feed column */}
                    <div className="space-y-4 lg:col-span-2">
                        <div
                            role="tablist"
                            aria-label={t('inbox.title')}
                            className="flex flex-wrap items-center gap-1.5 border-b border-[var(--border-default)] pb-2"
                        >
                            {tabs.map((tab) => {
                                const Icon = tab.icon;
                                const active = activeTab === tab.key;
                                return (
                                    <button
                                        key={tab.key}
                                        type="button"
                                        role="tab"
                                        aria-selected={active}
                                        data-testid={`inbox-tab-${tab.key}`}
                                        onClick={() => switchTab(tab.key)}
                                        className={`inline-flex items-center gap-1.5 rounded-md px-3 py-1.5 text-xs font-medium transition-colors cursor-pointer ${
                                            active
                                                ? 'bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                                : 'text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]'
                                        }`}
                                    >
                                        <Icon className="h-3.5 w-3.5" />
                                        <span>{tab.label}</span>
                                        <span
                                            className={`rounded-full px-1.5 py-0.5 font-mono text-[10px] ${
                                                active
                                                    ? 'bg-[var(--accent-primary)]/15 text-[var(--accent-fg)]'
                                                    : 'bg-[var(--bg-surface)] text-[var(--text-muted)]'
                                            }`}
                                        >
                                            {tab.count}
                                        </span>
                                    </button>
                                );
                            })}
                        </div>

                        {items.length === 0 ? (
                            <EmptyState
                                variant="generic"
                                title={t('inbox.emptyTitle')}
                                description={t('inbox.emptyDesc')}
                            />
                        ) : (
                            <Card className="overflow-hidden">
                                <div className="divide-y divide-[var(--border-subtle)]">
                                    {items.map((notif) => {
                                        const isMuted =
                                            Boolean(notif.is_muted) ||
                                            (notif.issue_id !== null && mutedSet.has(notif.issue_id));
                                        const isUnread = !notif.read_at;
                                        return (
                                            <div
                                                key={notif.id}
                                                data-testid={`inbox-item-${notif.id}`}
                                                className={`flex items-start gap-3 px-4 py-3.5 transition-colors hover:bg-[var(--bg-hover)]/60 ${
                                                    isUnread ? 'bg-[var(--accent-subtle)]/25' : ''
                                                }`}
                                            >
                                                <span
                                                    className={`mt-1.5 h-2 w-2 shrink-0 rounded-full ${
                                                        isUnread ? 'bg-[var(--accent-primary)]' : 'bg-transparent'
                                                    }`}
                                                />

                                                <button
                                                    type="button"
                                                    onClick={() => void handleOpenNotification(notif)}
                                                    className="min-w-0 flex-1 text-left cursor-pointer"
                                                >
                                                    <div className="flex flex-wrap items-center gap-2">
                                                        <p
                                                            className={`text-sm ${
                                                                isUnread
                                                                    ? 'font-semibold text-[var(--text-primary)]'
                                                                    : 'font-medium text-[var(--text-secondary)]'
                                                            }`}
                                                        >
                                                            {notif.title}
                                                        </p>
                                                        {isMuted && (
                                                            <Badge
                                                                variant="outline"
                                                                className="h-5 gap-1 px-1.5 text-[10px] text-[var(--text-muted)]"
                                                            >
                                                                <BellOff className="h-2.5 w-2.5" />
                                                                {t('inbox.mutedBadge')}
                                                            </Badge>
                                                        )}
                                                    </div>
                                                    {notif.body && (
                                                        <p className="mt-0.5 line-clamp-2 text-xs text-[var(--text-secondary)]">
                                                            {notif.body}
                                                        </p>
                                                    )}
                                                    <p className="mt-1 text-[11px] text-[var(--text-muted)]">
                                                        {formatTimestamp(notif.created_at)}
                                                    </p>
                                                </button>

                                                <div className="flex shrink-0 items-center gap-1">
                                                    <Button
                                                        type="button"
                                                        variant="ghost"
                                                        size="icon"
                                                        className="h-8 w-8"
                                                        disabled={busyId === notif.id}
                                                        onClick={() => void handleToggleRead(notif)}
                                                        title={isUnread ? t('inbox.markRead') : t('inbox.markUnread')}
                                                        aria-label={
                                                            isUnread ? t('inbox.markRead') : t('inbox.markUnread')
                                                        }
                                                        data-testid={`inbox-toggle-read-${notif.id}`}
                                                    >
                                                        {isUnread ? (
                                                            <Check className="h-4 w-4 text-[var(--accent-fg)]" />
                                                        ) : (
                                                            <MailOpen className="h-4 w-4 text-[var(--text-muted)]" />
                                                        )}
                                                    </Button>

                                                    {notif.issue_id !== null && (
                                                        <Button
                                                            type="button"
                                                            variant="ghost"
                                                            size="icon"
                                                            className={`h-8 w-8 ${
                                                                isMuted
                                                                    ? 'text-[var(--accent-fg)]'
                                                                    : 'text-[var(--text-muted)] hover:text-[var(--text-primary)]'
                                                            }`}
                                                            onClick={() => void handleToggleMute(notif.issue_id!)}
                                                            title={
                                                                isMuted
                                                                    ? t('inbox.unmuteThread')
                                                                    : t('inbox.muteThread')
                                                            }
                                                            aria-label={
                                                                isMuted
                                                                    ? t('inbox.unmuteThread')
                                                                    : t('inbox.muteThread')
                                                            }
                                                            data-testid={`inbox-mute-thread-${notif.issue_id}`}
                                                        >
                                                            {isMuted ? (
                                                                <Bell className="h-4 w-4" />
                                                            ) : (
                                                                <BellOff className="h-4 w-4" />
                                                            )}
                                                        </Button>
                                                    )}
                                                </div>
                                            </div>
                                        );
                                    })}
                                </div>
                            </Card>
                        )}
                    </div>

                    {/* Preferences column */}
                    <div className="space-y-4">
                        <Card data-testid="notification-preferences-panel">
                            <CardHeader>
                                <CardTitle className="flex items-center gap-2 text-base">
                                    <SlidersHorizontal className="h-4 w-4 text-[var(--accent-fg)]" />
                                    <span>{t('inbox.preferencesTitle')}</span>
                                </CardTitle>
                                <CardDescription>{t('inbox.preferencesDesc')}</CardDescription>
                            </CardHeader>
                            <CardContent>
                                <form onSubmit={(e) => void handleSavePreferences(e)} className="space-y-5">
                                    <div className="flex items-start justify-between gap-3 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-3">
                                        <div className="space-y-0.5">
                                            <Label htmlFor="pref-in-app" className="text-xs font-semibold">
                                                {t('inbox.inAppLabel')}
                                            </Label>
                                            <p className="text-[11px] text-[var(--text-muted)]">
                                                {t('inbox.inAppHint')}
                                            </p>
                                        </div>
                                        <Switch
                                            id="pref-in-app"
                                            checked={channelInApp}
                                            onCheckedChange={setChannelInApp}
                                            data-testid="pref-in-app-switch"
                                        />
                                    </div>

                                    <div className="space-y-2">
                                        <Label className="flex items-center gap-1.5 text-xs font-semibold">
                                            <Mail className="h-3.5 w-3.5 text-[var(--text-muted)]" />
                                            <span>{t('inbox.emailModeLabel')}</span>
                                        </Label>
                                        <div className="space-y-2">
                                            {emailOptions.map((opt) => {
                                                const selected = emailMode === opt.value;
                                                return (
                                                    <button
                                                        key={opt.value}
                                                        type="button"
                                                        onClick={() => setEmailMode(opt.value)}
                                                        data-testid={`pref-email-mode-${opt.value}`}
                                                        className={`flex w-full items-start gap-2.5 rounded-md border p-2.5 text-left transition-colors cursor-pointer ${
                                                            selected
                                                                ? 'border-[var(--accent-primary)] bg-[var(--accent-subtle)]/40'
                                                                : 'border-[var(--border-default)] hover:bg-[var(--bg-hover)]'
                                                        }`}
                                                    >
                                                        <span
                                                            className={`mt-0.5 flex h-4 w-4 shrink-0 items-center justify-center rounded-full border ${
                                                                selected
                                                                    ? 'border-[var(--accent-primary)] bg-[var(--accent-primary)]'
                                                                    : 'border-[var(--border-default)]'
                                                            }`}
                                                        >
                                                            {selected && (
                                                                <span className="h-1.5 w-1.5 rounded-full bg-white" />
                                                            )}
                                                        </span>
                                                        <div className="min-w-0 flex-1">
                                                            <p className="text-xs font-medium text-[var(--text-primary)]">
                                                                {opt.label}
                                                            </p>
                                                            <p className="text-[11px] text-[var(--text-muted)]">
                                                                {opt.desc}
                                                            </p>
                                                        </div>
                                                    </button>
                                                );
                                            })}
                                        </div>
                                    </div>

                                    {emailMode === 'digest' && (
                                        <div className="space-y-1.5">
                                            <Label htmlFor="pref-digest-hour" className="text-xs">
                                                {t('inbox.digestHourLabel')}
                                            </Label>
                                            <Select
                                                value={String(digestHourUtc)}
                                                onValueChange={(v) => setDigestHourUtc(Number(v))}
                                            >
                                                <SelectTrigger id="pref-digest-hour" data-testid="pref-digest-hour">
                                                    <SelectValue />
                                                </SelectTrigger>
                                                <SelectContent>
                                                    {UTC_HOURS.map((hour) => (
                                                        <SelectItem key={hour} value={String(hour)}>
                                                            {formatUtcHour(hour)}
                                                        </SelectItem>
                                                    ))}
                                                </SelectContent>
                                            </Select>
                                        </div>
                                    )}

                                    <div className="flex items-center justify-between pt-1">
                                        <span className="text-[11px] text-[var(--text-muted)]">
                                            {t('inbox.mutedThreadsCount', { count: mutedIds.length })}
                                        </span>
                                        <Button
                                            type="submit"
                                            size="sm"
                                            disabled={savingPrefs}
                                            data-testid="pref-save-btn"
                                        >
                                            {savingPrefs ? t('common.saving') : t('inbox.savePreferences')}
                                        </Button>
                                    </div>
                                </form>
                            </CardContent>
                        </Card>
                    </div>
                </div>
            </div>
        </AppShell>
    );
}
