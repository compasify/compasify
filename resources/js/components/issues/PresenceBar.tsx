import { useConnectionStatus, useEchoPresence } from '@laravel/echo-react';
import { Radio } from 'lucide-react';
import { useEffect, useState } from 'react';
import { Avatar, AvatarFallback, AvatarImage } from '@/components/ui/avatar';
import { Badge } from '@/components/ui/badge';
import { useTranslation } from '@/i18n';
import type { PresenceMember } from '@/types/issue';

export function PresenceBar({ issueId }: { issueId: number }) {
    const { t } = useTranslation();
    const status = useConnectionStatus();
    const { channel } = useEchoPresence(`issues.${issueId}`);
    const [members, setMembers] = useState<PresenceMember[]>([]);

    useEffect(() => {
        const ch = channel();
        if (!ch) return;

        ch.here((initial: PresenceMember[]) => {
            setMembers(initial);
        })
            .joining((member: PresenceMember) => {
                setMembers((prev) => (prev.some((m) => String(m.id) === String(member.id)) ? prev : [...prev, member]));
            })
            .leaving((member: PresenceMember) => {
                setMembers((prev) => prev.filter((m) => String(m.id) !== String(member.id)));
            });
    }, [channel]);

    return (
        <div className="flex items-center gap-2" data-testid="presence-bar">
            {members.length > 0 && (
                <div className="flex items-center -space-x-1.5" title={t('issues.viewingNow')}>
                    {members.slice(0, 6).map((member) => (
                        <Avatar
                            key={String(member.id)}
                            className="h-6 w-6 ring-2 ring-[var(--bg-canvas)]"
                            title={member.name}
                        >
                            {member.avatar_url && <AvatarImage src={member.avatar_url} alt={member.name} />}
                            <AvatarFallback className="text-[10px] font-semibold bg-[var(--accent-primary)] text-white">
                                {member.name.slice(0, 2).toUpperCase()}
                            </AvatarFallback>
                        </Avatar>
                    ))}
                    {members.length > 6 && (
                        <span className="flex h-6 w-6 items-center justify-center rounded-full bg-[var(--bg-subtle)] text-[10px] font-semibold ring-2 ring-[var(--bg-canvas)]">
                            +{members.length - 6}
                        </span>
                    )}
                </div>
            )}

            <Badge
                variant={status === 'connected' ? 'success' : 'outline'}
                className="gap-1 text-[10px]"
                data-testid="realtime-status-badge"
            >
                <Radio className="h-3 w-3" />
                <span>{status === 'connected' ? t('issues.liveConnected') : t('issues.liveReconnecting')}</span>
            </Badge>
        </div>
    );
}
