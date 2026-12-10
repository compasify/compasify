import { router } from '@inertiajs/react';
import { Eye, EyeOff, Plus, ThumbsUp, X } from 'lucide-react';
import { Button } from '@/components/ui/button';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { useTranslation } from '@/i18n';
import type { UserSummary } from '@/types/auth';

export function WatchersVotersBar({
    issueId,
    watchers,
    voters,
    isWatching,
    hasVoted,
    canManageWatchers,
    orgUsers,
}: {
    issueId: number;
    watchers: UserSummary[];
    voters: UserSummary[];
    isWatching: boolean;
    hasVoted: boolean;
    canManageWatchers: boolean;
    orgUsers: UserSummary[];
}) {
    const { t } = useTranslation();

    const toggleWatch = () => {
        if (isWatching) {
            router.delete(`/issues/${issueId}/watchers`, { preserveScroll: true });
        } else {
            router.post(`/issues/${issueId}/watchers`, {}, { preserveScroll: true });
        }
    };

    const toggleVote = () => {
        if (hasVoted) {
            router.delete(`/issues/${issueId}/votes`, { preserveScroll: true });
        } else {
            router.post(`/issues/${issueId}/votes`, {}, { preserveScroll: true });
        }
    };

    const addWatcher = (userId: string) => {
        router.post(`/issues/${issueId}/watchers`, { user_id: Number(userId) }, { preserveScroll: true });
    };

    const removeWatcher = (userId: number) => {
        router.delete(`/issues/${issueId}/watchers?user_id=${userId}`, { preserveScroll: true });
    };

    const availableToWatch = orgUsers.filter((u) => !watchers.some((w) => w.id === u.id));

    return (
        <div className="flex flex-wrap items-center gap-2">
            <Popover>
                <PopoverTrigger asChild>
                    <Button
                        type="button"
                        variant="outline"
                        size="sm"
                        className="h-8 gap-1.5 text-xs"
                        data-testid="watchers-btn"
                    >
                        {isWatching ? (
                            <Eye className="h-3.5 w-3.5 text-[var(--accent-fg)]" />
                        ) : (
                            <EyeOff className="h-3.5 w-3.5" />
                        )}
                        <span>{watchers.length}</span>
                    </Button>
                </PopoverTrigger>
                <PopoverContent align="end" className="w-72 space-y-3">
                    <div className="flex items-center justify-between">
                        <span className="text-xs font-semibold">
                            {t('issues.watchers')} ({watchers.length})
                        </span>
                        <Button type="button" size="sm" variant="ghost" onClick={toggleWatch} className="h-7 text-xs">
                            {isWatching ? t('issues.unwatch') : t('issues.watch')}
                        </Button>
                    </div>
                    <div className="space-y-1 max-h-40 overflow-y-auto">
                        {watchers.map((w) => (
                            <div key={w.id} className="flex items-center justify-between text-xs py-1">
                                <span className="truncate">{w.name}</span>
                                {canManageWatchers && (
                                    <button
                                        type="button"
                                        onClick={() => removeWatcher(w.id)}
                                        className="text-[var(--text-muted)] hover:text-[var(--danger-fg)] cursor-pointer"
                                    >
                                        <X className="h-3.5 w-3.5" />
                                    </button>
                                )}
                            </div>
                        ))}
                    </div>
                    {canManageWatchers && availableToWatch.length > 0 && (
                        <Select onValueChange={addWatcher}>
                            <SelectTrigger className="h-8 text-xs">
                                <Plus className="h-3 w-3 mr-1" />
                                <SelectValue placeholder={t('issues.addWatcher')} />
                            </SelectTrigger>
                            <SelectContent>
                                {availableToWatch.map((u) => (
                                    <SelectItem key={u.id} value={String(u.id)}>
                                        {u.name}
                                    </SelectItem>
                                ))}
                            </SelectContent>
                        </Select>
                    )}
                </PopoverContent>
            </Popover>

            <Button
                type="button"
                variant={hasVoted ? 'secondary' : 'outline'}
                size="sm"
                onClick={toggleVote}
                data-testid="vote-btn"
                title={hasVoted ? t('issues.unvote') : t('issues.vote')}
                className="h-8 gap-1.5 text-xs"
            >
                <ThumbsUp className={`h-3.5 w-3.5 ${hasVoted ? 'text-[var(--accent-fg)]' : ''}`} />
                <span>{voters.length}</span>
            </Button>
        </div>
    );
}
