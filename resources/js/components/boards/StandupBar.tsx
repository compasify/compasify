import { ChevronLeft, ChevronRight, Flag, Pause, Play, RotateCcw, Timer, UserRound, Users, X } from 'lucide-react';
import { useEffect, useMemo, useState } from 'react';
import { Avatar, AvatarFallback, AvatarImage } from '@/components/ui/avatar';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { useTranslation } from '@/i18n';
import type { UserSummary } from '@/types/auth';
import type { BoardIssueDto } from '@/types/board';
import { initials } from './boardView';

export type StandupSpeakerId = 'all' | number | 'none';

interface SpeakerEntry {
    id: number | 'none';
    name: string;
    user: UserSummary | null;
    count: number;
}

const DEFAULT_SECONDS = 120;

function formatTimer(seconds: number): string {
    const abs = Math.abs(seconds);
    const mins = Math.floor(abs / 60);
    const secs = abs % 60;
    const prefix = seconds < 0 ? '-' : '';
    return `${prefix}${mins}:${String(secs).padStart(2, '0')}`;
}

export function StandupBar({
    issues,
    activeSpeaker,
    onSelectSpeaker,
    onExit,
}: {
    issues: BoardIssueDto[];
    activeSpeaker: StandupSpeakerId;
    onSelectSpeaker: (speaker: StandupSpeakerId) => void;
    onExit: () => void;
}) {
    const { t } = useTranslation();
    const [secondsLeft, setSecondsLeft] = useState(DEFAULT_SECONDS);
    const [running, setRunning] = useState(false);

    const speakers = useMemo<SpeakerEntry[]>(() => {
        const byUser = new Map<number, { user: UserSummary; count: number }>();
        let unassignedCount = 0;
        for (const iss of issues) {
            if (iss.assignee) {
                const existing = byUser.get(iss.assignee.id);
                if (existing) {
                    existing.count += 1;
                } else {
                    byUser.set(iss.assignee.id, { user: iss.assignee, count: 1 });
                }
            } else {
                unassignedCount += 1;
            }
        }
        const entries: SpeakerEntry[] = [...byUser.values()]
            .sort((a, b) => a.user.name.localeCompare(b.user.name))
            .map(({ user, count }) => ({
                id: user.id,
                name: user.name,
                user,
                count,
            }));
        if (unassignedCount > 0) {
            entries.push({
                id: 'none',
                name: t('agile.board.unassigned'),
                user: null,
                count: unassignedCount,
            });
        }
        return entries;
    }, [issues, t]);

    useEffect(() => {
        if (!running) return;
        const timer = window.setInterval(() => {
            setSecondsLeft((s) => s - 1);
        }, 1000);
        return () => window.clearInterval(timer);
    }, [running]);

    const focusedIssues = useMemo(() => {
        if (activeSpeaker === 'all') return issues;
        if (activeSpeaker === 'none') return issues.filter((i) => i.assignee_id === null);
        return issues.filter((i) => i.assignee_id === activeSpeaker);
    }, [issues, activeSpeaker]);

    const statusCounts = useMemo(() => {
        let toDo = 0;
        let inProgress = 0;
        let done = 0;
        let flagged = 0;
        for (const iss of focusedIssues) {
            if (iss.status.category === 'to_do') toDo += 1;
            else if (iss.status.category === 'in_progress') inProgress += 1;
            else if (iss.status.category === 'done') done += 1;
            if (iss.is_flagged) flagged += 1;
        }
        return { toDo, inProgress, done, flagged };
    }, [focusedIssues]);

    const selectAndResetTimer = (next: StandupSpeakerId) => {
        onSelectSpeaker(next);
        setSecondsLeft(DEFAULT_SECONDS);
    };

    const stepSpeaker = (dir: -1 | 1) => {
        if (speakers.length === 0) return;
        if (activeSpeaker === 'all') {
            selectAndResetTimer(dir === 1 ? speakers[0].id : speakers[speakers.length - 1].id);
            return;
        }
        const idx = speakers.findIndex((s) => s.id === activeSpeaker);
        if (idx === -1) {
            selectAndResetTimer(speakers[0].id);
            return;
        }
        const nextIdx = (idx + dir + speakers.length) % speakers.length;
        selectAndResetTimer(speakers[nextIdx].id);
    };

    return (
        <div
            data-testid="standup-bar"
            className="flex flex-col gap-2.5 rounded-lg border border-[var(--accent-primary)]/40 bg-[var(--bg-surface)] px-3.5 py-2.5 shadow-xs"
        >
            <div className="flex flex-wrap items-center justify-between gap-2">
                <div className="flex flex-wrap items-center gap-2">
                    <span className="inline-flex items-center gap-1.5 text-xs font-semibold text-[var(--accent-fg)]">
                        <Users className="h-4 w-4" />
                        {t('agile.board.standupTitle')}
                    </span>
                    <div className="flex flex-wrap items-center gap-1.5 text-[11px] text-[var(--text-secondary)]">
                        <Badge variant="outline" className="text-[11px]">
                            {t('agile.board.categoryToDo')}: {statusCounts.toDo}
                        </Badge>
                        <Badge variant="outline" className="text-[11px]">
                            {t('agile.board.categoryInProgress')}: {statusCounts.inProgress}
                        </Badge>
                        <Badge variant="outline" className="text-[11px]">
                            {t('agile.board.categoryDone')}: {statusCounts.done}
                        </Badge>
                        {statusCounts.flagged > 0 && (
                            <Badge variant="warning" className="gap-1 text-[11px]">
                                <Flag className="h-3 w-3 fill-current" />
                                {statusCounts.flagged}
                            </Badge>
                        )}
                    </div>
                </div>

                <div className="flex flex-wrap items-center gap-1.5">
                    <div
                        className={`inline-flex items-center gap-1.5 rounded-md border px-2 py-1 font-mono text-xs font-semibold ${
                            secondsLeft < 0
                                ? 'border-[var(--danger-fg)]/40 bg-[var(--danger-bg)] text-[var(--danger-fg)]'
                                : secondsLeft <= 30
                                  ? 'border-amber-500/40 bg-amber-500/10 text-amber-700 dark:text-amber-400'
                                  : 'border-[var(--border-default)] bg-[var(--bg-canvas)] text-[var(--text-primary)]'
                        }`}
                        data-testid="standup-timer"
                    >
                        <Timer className="h-3.5 w-3.5" />
                        <span>{formatTimer(secondsLeft)}</span>
                    </div>
                    <Button
                        type="button"
                        size="sm"
                        variant="outline"
                        className="h-7 gap-1 px-2 text-xs"
                        onClick={() => setRunning((r) => !r)}
                        data-testid="standup-timer-toggle"
                    >
                        {running ? <Pause className="h-3 w-3" /> : <Play className="h-3 w-3" />}
                        {running ? t('agile.board.standupPauseTimer') : t('agile.board.standupStartTimer')}
                    </Button>
                    <Button
                        type="button"
                        size="sm"
                        variant="ghost"
                        className="h-7 px-2 text-xs"
                        onClick={() => {
                            setRunning(false);
                            setSecondsLeft(DEFAULT_SECONDS);
                        }}
                        title={t('agile.board.standupResetTimer')}
                    >
                        <RotateCcw className="h-3 w-3" />
                    </Button>

                    <div className="mx-1 h-4 w-px bg-[var(--border-default)]" />

                    <Button
                        type="button"
                        size="sm"
                        variant="outline"
                        className="h-7 gap-1 px-2 text-xs"
                        disabled={speakers.length === 0}
                        onClick={() => stepSpeaker(-1)}
                        data-testid="standup-prev-btn"
                    >
                        <ChevronLeft className="h-3.5 w-3.5" />
                        {t('agile.board.standupPrev')}
                    </Button>
                    <Button
                        type="button"
                        size="sm"
                        variant="outline"
                        className="h-7 gap-1 px-2 text-xs"
                        disabled={speakers.length === 0}
                        onClick={() => stepSpeaker(1)}
                        data-testid="standup-next-btn"
                    >
                        {t('agile.board.standupNext')}
                        <ChevronRight className="h-3.5 w-3.5" />
                    </Button>
                    <Button
                        type="button"
                        size="sm"
                        variant="ghost"
                        className="h-7 gap-1 px-2 text-xs"
                        onClick={onExit}
                        data-testid="standup-exit-btn"
                    >
                        <X className="h-3.5 w-3.5" />
                        {t('agile.board.standupExit')}
                    </Button>
                </div>
            </div>

            <div className="flex flex-wrap items-center gap-1.5" data-testid="standup-speakers">
                <button
                    type="button"
                    onClick={() => selectAndResetTimer('all')}
                    className={`inline-flex h-7 items-center gap-1.5 rounded-full border px-2.5 text-xs font-medium transition-colors cursor-pointer ${
                        activeSpeaker === 'all'
                            ? 'border-[var(--accent-primary)] bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                            : 'border-[var(--border-default)] bg-[var(--bg-canvas)] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]'
                    }`}
                >
                    <span>{t('agile.board.standupAllSpeakers')}</span>
                    <span className="text-[11px] opacity-75">{issues.length}</span>
                </button>
                {speakers.map((sp) => {
                    const selected = activeSpeaker === sp.id;
                    return (
                        <button
                            key={String(sp.id)}
                            type="button"
                            onClick={() => selectAndResetTimer(sp.id)}
                            data-testid={`standup-speaker-${sp.id}`}
                            className={`inline-flex h-7 items-center gap-1.5 rounded-full border px-2 text-xs font-medium transition-colors cursor-pointer ${
                                selected
                                    ? 'border-[var(--accent-primary)] bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                    : 'border-[var(--border-default)] bg-[var(--bg-canvas)] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]'
                            }`}
                        >
                            {sp.user ? (
                                <Avatar className="h-4 w-4">
                                    {sp.user.avatar_url && <AvatarImage src={sp.user.avatar_url} alt={sp.name} />}
                                    <AvatarFallback className="bg-[var(--accent-primary)] text-[8px] text-white">
                                        {initials(sp.name)}
                                    </AvatarFallback>
                                </Avatar>
                            ) : (
                                <UserRound className="h-3.5 w-3.5 text-[var(--text-muted)]" />
                            )}
                            <span className="max-w-32 truncate">{sp.name}</span>
                            <span className="rounded-full bg-[var(--bg-subtle)] px-1.5 text-[10px] font-semibold text-[var(--text-secondary)]">
                                {sp.count}
                            </span>
                        </button>
                    );
                })}
            </div>
        </div>
    );
}
