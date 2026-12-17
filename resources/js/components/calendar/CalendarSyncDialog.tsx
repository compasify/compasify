import { Calendar, Check, Copy, Link2, RefreshCw, Trash2 } from 'lucide-react';
import { useCallback, useEffect, useState } from 'react';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { useTranslation } from '@/i18n';
import { buildJsonHeaders } from '@/lib/http';

interface CalendarFeedItem {
    id: number;
    name: string;
    scope: 'my_tasks' | 'project' | 'assigned_and_watching';
    project_id: number | null;
    token_prefix: string;
    last_accessed_at: string | null;
    created_at: string;
}

interface CalendarConnectionItem {
    id: number;
    provider: 'google' | 'outlook' | 'caldav';
    account_email: string;
    calendar_id: string;
    sync_direction: 'outbound' | 'inbound' | 'two_way';
    last_synced_at: string | null;
}

export function CalendarSyncDialog({
    open,
    onOpenChange,
    projectId,
}: {
    open: boolean;
    onOpenChange: (open: boolean) => void;
    projectId?: number;
}) {
    const { t } = useTranslation();
    const [feeds, setFeeds] = useState<CalendarFeedItem[]>([]);
    const [connections, setConnections] = useState<CalendarConnectionItem[]>([]);
    const [feedName, setFeedName] = useState('');
    const [feedScope, setFeedScope] = useState<'my_tasks' | 'project' | 'assigned_and_watching'>(
        projectId ? 'project' : 'my_tasks',
    );
    const [createdFeedUrl, setCreatedFeedUrl] = useState<string | null>(null);
    const [copied, setCopied] = useState(false);

    const [provider, setProvider] = useState<'google' | 'outlook' | 'caldav'>('google');
    const [accountEmail, setAccountEmail] = useState('');
    const [syncDirection, setSyncDirection] = useState<'outbound' | 'inbound' | 'two_way'>('two_way');
    const [busy, setBusy] = useState(false);

    const loadAll = useCallback(async () => {
        try {
            const [fRes, cRes] = await Promise.all([
                fetch('/calendar/feeds', { headers: { Accept: 'application/json' } }),
                fetch('/calendar/connections', { headers: { Accept: 'application/json' } }),
            ]);
            if (fRes.ok) {
                const fData = (await fRes.json()) as { feeds?: CalendarFeedItem[] };
                setFeeds(fData.feeds ?? []);
            }
            if (cRes.ok) {
                const cData = (await cRes.json()) as { connections?: CalendarConnectionItem[] };
                setConnections(cData.connections ?? []);
            }
        } catch {
            // Keep dialog usable offline
        }
    }, []);

    useEffect(() => {
        if (open) void loadAll();
    }, [open, loadAll]);

    const handleCreateFeed = async () => {
        if (!feedName.trim() || busy) return;
        setBusy(true);
        try {
            const res = await fetch('/calendar/feeds', {
                method: 'POST',
                headers: buildJsonHeaders(),
                body: JSON.stringify({
                    name: feedName.trim(),
                    scope: feedScope,
                    project_id: feedScope === 'project' ? projectId : null,
                }),
            });
            if (res.ok) {
                const data = (await res.json()) as { feed_url?: string };
                if (data.feed_url) {
                    setCreatedFeedUrl(`${window.location.origin}${data.feed_url}`);
                }
                setFeedName('');
                await loadAll();
            }
        } finally {
            setBusy(false);
        }
    };

    const handleRevokeFeed = async (id: number) => {
        await fetch(`/calendar/feeds/${id}`, {
            method: 'DELETE',
            headers: buildJsonHeaders(),
        });
        await loadAll();
    };

    const handleCreateConnection = async () => {
        if (!accountEmail.trim() || busy) return;
        setBusy(true);
        try {
            const res = await fetch('/calendar/connections', {
                method: 'POST',
                headers: buildJsonHeaders(),
                body: JSON.stringify({
                    provider,
                    account_email: accountEmail.trim(),
                    sync_direction: syncDirection,
                }),
            });
            if (res.ok) {
                setAccountEmail('');
                await loadAll();
            }
        } finally {
            setBusy(false);
        }
    };

    const handleSyncConnection = async (id: number) => {
        await fetch(`/calendar/connections/${id}/sync`, {
            method: 'POST',
            headers: buildJsonHeaders(),
        });
        await loadAll();
    };

    const handleDeleteConnection = async (id: number) => {
        await fetch(`/calendar/connections/${id}`, {
            method: 'DELETE',
            headers: buildJsonHeaders(),
        });
        await loadAll();
    };

    return (
        <Dialog open={open} onOpenChange={onOpenChange}>
            <DialogContent className="max-w-xl" data-testid="calendar-sync-dialog">
                <DialogHeader>
                    <DialogTitle className="flex items-center gap-2 text-base">
                        <Calendar className="h-4 w-4 text-[var(--accent-primary)]" />
                        <span>{t('calendarSync.title')}</span>
                    </DialogTitle>
                    <DialogDescription>{t('calendarSync.description')}</DialogDescription>
                </DialogHeader>

                <div className="space-y-5 max-h-[70vh] overflow-y-auto pr-1">
                    <section className="space-y-2.5">
                        <h3 className="text-xs font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                            {t('calendarSync.icalFeedsTitle')}
                        </h3>
                        <div className="grid gap-2 sm:grid-cols-3">
                            <Input
                                value={feedName}
                                onChange={(e) => setFeedName(e.target.value)}
                                placeholder={t('calendarSync.feedNamePlaceholder')}
                                className="h-8 text-xs"
                            />
                            <Select
                                value={feedScope}
                                onValueChange={(v) =>
                                    setFeedScope(v as 'my_tasks' | 'project' | 'assigned_and_watching')
                                }
                            >
                                <SelectTrigger className="h-8 text-xs">
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    <SelectItem value="my_tasks">{t('calendarSync.scopeMyTasks')}</SelectItem>
                                    <SelectItem value="assigned_and_watching">
                                        {t('calendarSync.scopeWatching')}
                                    </SelectItem>
                                    {projectId && (
                                        <SelectItem value="project">{t('calendarSync.scopeProject')}</SelectItem>
                                    )}
                                </SelectContent>
                            </Select>
                            <Button
                                type="button"
                                size="sm"
                                className="h-8 text-xs"
                                disabled={busy || !feedName.trim()}
                                onClick={() => void handleCreateFeed()}
                            >
                                <Link2 className="mr-1.5 h-3.5 w-3.5" />
                                {t('calendarSync.generateFeed')}
                            </Button>
                        </div>

                        {createdFeedUrl && (
                            <div className="flex items-center gap-2 rounded-md border border-emerald-500/30 bg-emerald-500/10 p-2 text-xs">
                                <code className="flex-1 truncate font-mono text-[11px]">{createdFeedUrl}</code>
                                <Button
                                    type="button"
                                    size="sm"
                                    variant="outline"
                                    className="h-7 px-2 text-[11px]"
                                    onClick={() => {
                                        void navigator.clipboard?.writeText(createdFeedUrl);
                                        setCopied(true);
                                        setTimeout(() => setCopied(false), 1800);
                                    }}
                                >
                                    {copied ? <Check className="h-3 w-3" /> : <Copy className="h-3 w-3" />}
                                </Button>
                            </div>
                        )}

                        <div className="space-y-1.5">
                            {feeds.map((feed) => (
                                <div
                                    key={feed.id}
                                    className="flex items-center justify-between rounded border border-[var(--border-subtle)] px-2.5 py-1.5 text-xs"
                                >
                                    <div className="min-w-0">
                                        <p className="font-medium truncate">{feed.name}</p>
                                        <p className="text-[11px] text-[var(--text-muted)]">
                                            {feed.scope} · {feed.token_prefix}…
                                        </p>
                                    </div>
                                    <Button
                                        type="button"
                                        size="sm"
                                        variant="ghost"
                                        className="h-7 px-2 text-[var(--danger-fg)]"
                                        onClick={() => void handleRevokeFeed(feed.id)}
                                    >
                                        <Trash2 className="h-3.5 w-3.5" />
                                    </Button>
                                </div>
                            ))}
                        </div>
                    </section>

                    <section className="space-y-2.5 border-t border-[var(--border-subtle)] pt-4">
                        <h3 className="text-xs font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                            {t('calendarSync.externalConnectionsTitle')}
                        </h3>
                        <div className="grid gap-2 sm:grid-cols-4">
                            <Select
                                value={provider}
                                onValueChange={(v) => setProvider(v as 'google' | 'outlook' | 'caldav')}
                            >
                                <SelectTrigger className="h-8 text-xs">
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    <SelectItem value="google">Google Calendar</SelectItem>
                                    <SelectItem value="outlook">Outlook / M365</SelectItem>
                                    <SelectItem value="caldav">CalDAV</SelectItem>
                                </SelectContent>
                            </Select>
                            <Input
                                value={accountEmail}
                                onChange={(e) => setAccountEmail(e.target.value)}
                                placeholder="name@company.com"
                                className="h-8 text-xs sm:col-span-2"
                            />
                            <Select
                                value={syncDirection}
                                onValueChange={(v) => setSyncDirection(v as 'outbound' | 'inbound' | 'two_way')}
                            >
                                <SelectTrigger className="h-8 text-xs">
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    <SelectItem value="two_way">{t('calendarSync.twoWay')}</SelectItem>
                                    <SelectItem value="outbound">{t('calendarSync.outbound')}</SelectItem>
                                    <SelectItem value="inbound">{t('calendarSync.inbound')}</SelectItem>
                                </SelectContent>
                            </Select>
                        </div>
                        <div className="flex justify-end">
                            <Button
                                type="button"
                                size="sm"
                                className="h-8 text-xs"
                                disabled={busy || !accountEmail.trim()}
                                onClick={() => void handleCreateConnection()}
                            >
                                {t('calendarSync.connectAccount')}
                            </Button>
                        </div>

                        <div className="space-y-1.5">
                            {connections.map((conn) => (
                                <div
                                    key={conn.id}
                                    className="flex items-center justify-between rounded border border-[var(--border-subtle)] px-2.5 py-1.5 text-xs"
                                >
                                    <div className="min-w-0">
                                        <div className="flex items-center gap-1.5">
                                            <Badge variant="outline" className="text-[10px] uppercase">
                                                {conn.provider}
                                            </Badge>
                                            <Label className="text-xs font-medium truncate">{conn.account_email}</Label>
                                        </div>
                                        <p className="text-[11px] text-[var(--text-muted)]">
                                            {conn.sync_direction}
                                            {conn.last_synced_at ? ` · ${t('calendarSync.synced')}` : ''}
                                        </p>
                                    </div>
                                    <div className="flex items-center gap-1">
                                        <Button
                                            type="button"
                                            size="sm"
                                            variant="outline"
                                            className="h-7 px-2 text-[11px]"
                                            onClick={() => void handleSyncConnection(conn.id)}
                                        >
                                            <RefreshCw className="h-3 w-3 mr-1" />
                                            {t('calendarSync.syncNow')}
                                        </Button>
                                        <Button
                                            type="button"
                                            size="sm"
                                            variant="ghost"
                                            className="h-7 px-2 text-[var(--danger-fg)]"
                                            onClick={() => void handleDeleteConnection(conn.id)}
                                        >
                                            <Trash2 className="h-3.5 w-3.5" />
                                        </Button>
                                    </div>
                                </div>
                            ))}
                        </div>
                    </section>
                </div>
            </DialogContent>
        </Dialog>
    );
}
