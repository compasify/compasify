import { useEchoPresence } from '@laravel/echo-react';
import { AlertTriangle, CheckCircle2, CloudOff, Loader2, Lock } from 'lucide-react';
import { useEffect, useState } from 'react';
import { Avatar, AvatarFallback, AvatarImage } from '@/components/ui/avatar';
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip';
import { useTranslation } from '@/i18n';
import type { PresenceMember } from '@/types/issue';

export type SyncStatus = 'idle' | 'saving' | 'saved' | 'offline' | 'conflict' | 'blocked';

export function PresenceSyncBar({
    pageId,
    status,
    currentUserId,
}: {
    pageId: number;
    status: SyncStatus;
    currentUserId: number | null;
}) {
    const { t } = useTranslation();
    const { channel } = useEchoPresence(`pages.${pageId}`);
    const [members, setMembers] = useState<PresenceMember[]>([]);

    useEffect(() => {
        const ch = channel();
        if (!ch) return;
        ch.here((initial: PresenceMember[]) => setMembers(initial))
            .joining((member: PresenceMember) =>
                setMembers((prev) => (prev.some((m) => String(m.id) === String(member.id)) ? prev : [...prev, member])),
            )
            .leaving((member: PresenceMember) =>
                setMembers((prev) => prev.filter((m) => String(m.id) !== String(member.id))),
            );
    }, [channel]);

    const others = members.filter((m) => String(m.id) !== String(currentUserId));

    const badge = (() => {
        switch (status) {
            case 'saving':
                return {
                    icon: <Loader2 className="h-3 w-3 animate-spin" />,
                    label: t('docs.sync.saving'),
                    cls: 'text-[var(--text-muted)]',
                };
            case 'offline':
                return {
                    icon: <CloudOff className="h-3 w-3" />,
                    label: t('docs.sync.offline'),
                    cls: 'text-[var(--warning-fg)]',
                };
            case 'conflict':
                return {
                    icon: <AlertTriangle className="h-3 w-3" />,
                    label: t('docs.sync.conflict'),
                    cls: 'text-[var(--danger-fg)]',
                };
            case 'blocked':
                return {
                    icon: <Lock className="h-3 w-3" />,
                    label: t('docs.sync.notSaved'),
                    cls: 'text-[var(--danger-fg)]',
                };
            case 'saved':
                return {
                    icon: <CheckCircle2 className="h-3 w-3" />,
                    label: t('docs.sync.saved'),
                    cls: 'text-[var(--success-fg)]',
                };
            default:
                return null;
        }
    })();

    return (
        <div className="flex items-center gap-2" data-testid="presence-sync-bar">
            {badge && (
                <span
                    className={`hidden items-center gap-1 text-[11px] font-medium sm:inline-flex ${badge.cls}`}
                    data-testid="doc-sync-status"
                    data-status={status}
                    aria-live="polite"
                >
                    {badge.icon}
                    {badge.label}
                </span>
            )}
            {others.length > 0 && (
                <div className="flex items-center -space-x-1.5" data-testid="doc-presence-avatars">
                    {others.slice(0, 5).map((member) => (
                        <Tooltip key={String(member.id)}>
                            <TooltipTrigger asChild>
                                <Avatar className="h-6 w-6 ring-2 ring-[var(--bg-canvas)]">
                                    {member.avatar_url && <AvatarImage src={member.avatar_url} alt={member.name} />}
                                    <AvatarFallback className="bg-[var(--accent-primary)] text-[10px] font-semibold text-white">
                                        {member.name.slice(0, 2).toUpperCase()}
                                    </AvatarFallback>
                                </Avatar>
                            </TooltipTrigger>
                            <TooltipContent>{t('docs.presence.viewing', { name: member.name })}</TooltipContent>
                        </Tooltip>
                    ))}
                    {others.length > 5 && (
                        <span className="flex h-6 w-6 items-center justify-center rounded-full bg-[var(--bg-subtle)] text-[10px] font-semibold ring-2 ring-[var(--bg-canvas)]">
                            +{others.length - 5}
                        </span>
                    )}
                </div>
            )}
        </div>
    );
}
