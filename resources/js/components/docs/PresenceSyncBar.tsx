import { useEchoPresence } from '@laravel/echo-react';
import {
    AlertTriangle,
    CheckCircle2,
    CloudOff,
    Loader2,
    Lock,
    MessageSquareDiff,
    Radio,
    RefreshCw,
} from 'lucide-react';
import { useEffect, useState } from 'react';
import type { CollabConnectionStatus } from '@/components/editor/collab/yjsBridge';
import type { EditorCollabMode } from '@/components/editor/extensions/SuggestionMarks';
import { Avatar, AvatarFallback, AvatarImage } from '@/components/ui/avatar';
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip';
import { type TranslationKey, useTranslation } from '@/i18n';
import type { PresenceMember } from '@/types/issue';
import { getInitials } from '@/lib/utils';

export type SyncStatus = 'idle' | 'saving' | 'saved' | 'offline' | 'conflict' | 'blocked';

export function PresenceSyncBar({
    pageId,
    status,
    currentUserId,
    collabStatus,
    editorMode,
    pendingSuggestionsCount = 0,
    quiet = false,
}: {
    pageId: number;
    status: SyncStatus;
    currentUserId: number | null;
    collabStatus?: CollabConnectionStatus;
    editorMode?: EditorCollabMode;
    pendingSuggestionsCount?: number;
    /** Shows only what needs attention, where the page already shows its people and that it is saved. */
    quiet?: boolean;
}) {
    const { t } = useTranslation();
    const tr = (key: string, params?: Record<string, string | number>) => t(key as TranslationKey, params);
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

    const collabBadge = (() => {
        switch (collabStatus) {
            case 'connected':
                return {
                    icon: <Radio className="h-3 w-3 text-[var(--success-fg)]" />,
                    label: tr('docs.collab.connected'),
                    cls: 'border-[var(--border-subtle)] bg-[var(--bg-subtle)] text-[var(--text-muted)]',
                };
            case 'connecting':
            case 'reconnecting':
                return {
                    icon: <RefreshCw className="h-3 w-3 animate-spin text-[var(--warning-fg)]" />,
                    label: tr(collabStatus === 'connecting' ? 'docs.collab.connecting' : 'docs.collab.reconnecting'),
                    cls: 'border-[var(--border-subtle)] bg-[var(--bg-subtle)] text-[var(--warning-fg)]',
                };
            case 'offline':
                return {
                    icon: <CloudOff className="h-3 w-3 text-[var(--warning-fg)]" />,
                    label: tr('docs.collab.offline'),
                    cls: 'border-[var(--border-subtle)] bg-[var(--bg-subtle)] text-[var(--warning-fg)]',
                };
            default:
                return null;
        }
    })();

    return (
        <div className="flex items-center gap-2" data-testid="presence-sync-bar">
            {collabBadge && (
                <span
                    className={`hidden items-center gap-1 rounded-full border px-2 py-0.5 text-[11px] font-medium whitespace-nowrap xl:inline-flex ${collabBadge.cls}`}
                    data-testid="doc-collab-status"
                    data-collab-status={collabStatus}
                    aria-live="polite"
                >
                    {collabBadge.icon}
                    {collabBadge.label}
                </span>
            )}
            {editorMode === 'suggesting' && (
                <span
                    className="inline-flex items-center gap-1 rounded-full bg-[var(--accent-primary)]/15 px-2 py-0.5 text-[11px] font-medium text-[var(--accent-primary)]"
                    data-testid="doc-suggesting-pill"
                >
                    <MessageSquareDiff className="h-3 w-3" />
                    <span className="hidden sm:inline">{tr('docs.suggestions.mode.suggesting')}</span>
                    {pendingSuggestionsCount > 0 && <span className="tabular-nums">({pendingSuggestionsCount})</span>}
                </span>
            )}
            {badge && !(quiet && status === 'saved') && (
                <span
                    className={`inline-flex shrink-0 items-center gap-1 text-[11px] font-medium ${badge.cls}`}
                    data-testid="doc-sync-status"
                    data-status={status}
                    aria-live="polite"
                >
                    {badge.icon}
                    <span className="max-sm:sr-only">{badge.label}</span>
                </span>
            )}
            {!quiet && others.length > 0 && (
                <div className="flex items-center -space-x-1.5" data-testid="doc-presence-avatars">
                    {others.slice(0, 5).map((member) => (
                        <Tooltip key={String(member.id)}>
                            <TooltipTrigger asChild>
                                <Avatar className="h-6 w-6 ring-2 ring-[var(--bg-canvas)]">
                                    {member.avatar_url && <AvatarImage src={member.avatar_url} alt={member.name} />}
                                    <AvatarFallback className="bg-[var(--accent-primary)] text-[10px] font-semibold text-white">
                                        {getInitials(member.name)}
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
