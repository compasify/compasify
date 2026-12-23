import { router, useForm } from '@inertiajs/react';
import { LogOut, Monitor } from 'lucide-react';
import { useState } from 'react';
import {
    AlertDialog,
    AlertDialogAction,
    AlertDialogCancel,
    AlertDialogContent,
    AlertDialogDescription,
    AlertDialogFooter,
    AlertDialogHeader,
    AlertDialogTitle,
    AlertDialogTrigger,
} from '@/components/ui/alert-dialog';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { useTranslation } from '@/i18n';
import { describeUserAgent } from '@/lib/userAgent';
import type { ActiveSessionRow } from '@/types/org';

const COLLAPSED_SESSIONS = 5;

export function SessionManager({ sessions, hasPassword }: { sessions: ActiveSessionRow[]; hasPassword: boolean }) {
    const { t, locale } = useTranslation();
    const [showAll, setShowAll] = useState(false);
    const [revokingOthers, setRevokingOthers] = useState(false);

    const logoutDevicesForm = useForm({
        password: '',
    });

    const otherSessionsCount = sessions.filter((s) => !s.is_current).length;

    const ordered = [...sessions].sort((a, b) => Number(b.is_current) - Number(a.is_current));
    const visibleSessions = showAll ? ordered : ordered.slice(0, COLLAPSED_SESSIONS);
    const formatTime = (iso: string) =>
        new Date(iso).toLocaleString(locale, { dateStyle: 'medium', timeStyle: 'short' });

    const handleRevokeOthers = () => {
        setRevokingOthers(true);
        router.post(
            '/profile/sessions/revoke-others',
            {},
            {
                preserveScroll: true,
                onFinish: () => setRevokingOthers(false),
            },
        );
    };

    return (
        <Card data-testid="session-manager-card">
            <CardHeader>
                <div className="flex flex-wrap items-start justify-between gap-3">
                    <div className="space-y-1">
                        <CardTitle className="flex items-center gap-2">
                            <Monitor className="h-4 w-4 text-[var(--accent-fg)]" />
                            <span>{t('profile.sessionsTitle')}</span>
                        </CardTitle>
                        <CardDescription>{t('profile.sessionsSubtitle')}</CardDescription>
                    </div>
                    {otherSessionsCount > 0 && (
                        <AlertDialog>
                            <AlertDialogTrigger asChild>
                                <Button
                                    type="button"
                                    size="sm"
                                    variant="outline"
                                    disabled={revokingOthers}
                                    data-testid="revoke-all-other-sessions-btn"
                                >
                                    <LogOut className="h-3.5 w-3.5" />
                                    <span>{t('profile.revokeAllOtherSessions')}</span>
                                </Button>
                            </AlertDialogTrigger>
                            <AlertDialogContent>
                                <AlertDialogHeader>
                                    <AlertDialogTitle>{t('profile.revokeAllOtherConfirmTitle')}</AlertDialogTitle>
                                    <AlertDialogDescription>
                                        {t('profile.revokeAllOtherConfirmDesc')}
                                    </AlertDialogDescription>
                                </AlertDialogHeader>
                                <AlertDialogFooter>
                                    <AlertDialogCancel>{t('common.cancel')}</AlertDialogCancel>
                                    <AlertDialogAction variant="destructive" onClick={handleRevokeOthers}>
                                        {t('profile.revokeAllOtherSessions')}
                                    </AlertDialogAction>
                                </AlertDialogFooter>
                            </AlertDialogContent>
                        </AlertDialog>
                    )}
                </div>
            </CardHeader>
            <CardContent className="space-y-4">
                {sessions.length === 0 ? (
                    <p className="text-xs text-[var(--text-muted)]">{t('common.noResults')}</p>
                ) : (
                    <div className="divide-y divide-[var(--border-subtle)]">
                        {visibleSessions.map((s) => (
                            <div
                                key={s.id}
                                className="flex items-center justify-between gap-3 py-2.5 text-xs"
                                data-testid={`session-row-${s.id}`}
                            >
                                <div className="min-w-0 flex-1 space-y-0.5">
                                    <div className="flex items-center gap-2">
                                        <p className="truncate text-sm font-medium" title={s.user_agent ?? undefined}>
                                            {describeUserAgent(s.user_agent) ?? t('ui.browserSession')}
                                        </p>
                                        {s.is_current && (
                                            <Badge variant="success" className="text-[10px]">
                                                {t('profile.currentSessionBadge')}
                                            </Badge>
                                        )}
                                    </div>
                                    <p className="text-[var(--text-muted)]">
                                        {s.ip_address && <span className="font-mono">{s.ip_address} · </span>}
                                        {t('profile.lastActive')}: {formatTime(s.last_activity)}
                                    </p>
                                </div>
                                {!s.is_current && (
                                    <Button
                                        type="button"
                                        size="sm"
                                        variant="outline"
                                        onClick={() =>
                                            router.delete(`/profile/sessions/${s.id}`, { preserveScroll: true })
                                        }
                                        data-testid={`revoke-session-${s.id}`}
                                    >
                                        {t('profile.revokeSession')}
                                    </Button>
                                )}
                            </div>
                        ))}
                    </div>
                )}

                {sessions.length > COLLAPSED_SESSIONS && (
                    <Button
                        type="button"
                        size="sm"
                        variant="ghost"
                        aria-expanded={showAll}
                        onClick={() => setShowAll(!showAll)}
                    >
                        {showAll
                            ? t('profile.showFewerSessions')
                            : t('profile.showAllSessions', { count: sessions.length })}
                    </Button>
                )}

                {hasPassword && (
                    <form
                        onSubmit={(e) => {
                            e.preventDefault();
                            logoutDevicesForm.post('/profile/logout-other-devices', {
                                preserveScroll: true,
                                onSuccess: () => logoutDevicesForm.reset(),
                            });
                        }}
                        className="flex flex-col gap-2 border-t border-[var(--border-subtle)] pt-4 sm:flex-row sm:items-center"
                    >
                        <Input
                            type="password"
                            placeholder={t('profile.currentPasswordLabel')}
                            aria-label={t('profile.currentPasswordLabel')}
                            autoComplete="current-password"
                            className="sm:max-w-xs"
                            value={logoutDevicesForm.data.password}
                            onChange={(e) => logoutDevicesForm.setData('password', e.target.value)}
                            required
                        />
                        <Button type="submit" size="sm" variant="outline" disabled={logoutDevicesForm.processing}>
                            {t('profile.logoutOtherDevices')}
                        </Button>
                        {logoutDevicesForm.errors.password && (
                            <p className="text-xs text-[var(--danger-fg)]">{logoutDevicesForm.errors.password}</p>
                        )}
                    </form>
                )}
            </CardContent>
        </Card>
    );
}
