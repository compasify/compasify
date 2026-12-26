import { Minus, Plus } from 'lucide-react';
import { useState } from 'react';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Switch } from '@/components/ui/switch';
import { useTranslation } from '@/i18n';
import { cn } from '@/lib/utils';
import type { ElementType, WhiteboardElement } from '@/lib/whiteboard/elements';
import type { WhiteboardRoom, WhiteboardVoting } from '@/types/whiteboard';
import type { AskRoom } from './WhiteboardComments';

const VOTABLE: ElementType[] = ['sticky', 'note', 'shape', 'issue', 'image', 'link'];

export const votesLeft = (voting: WhiteboardVoting) =>
    voting.votes_each - Object.values(voting.mine).reduce((all, count) => all + count, 0);

/** The votes on each item: buttons while people vote, the outcome afterwards. */
export function VoteBadges({
    voting,
    elements,
    canVote,
    ask,
}: {
    voting: WhiteboardVoting;
    elements: WhiteboardElement[];
    canVote: boolean;
    ask: AskRoom;
}) {
    const { t } = useTranslation();
    const [busy, setBusy] = useState(false);
    const left = votesLeft(voting);
    const vote = async (id: string, count: number) => {
        if (busy) return;
        setBusy(true);
        await ask('PUT', `/votings/${voting.id}/votes`, { element_id: id, count });
        setBusy(false);
    };
    const button = 'flex h-6 w-6 cursor-pointer items-center justify-center rounded-full disabled:opacity-40';
    return elements
        .filter((el) => VOTABLE.includes(el.type) && !el.hidden)
        .map((el) => {
            const mine = voting.mine[el.id] ?? 0;
            const result = voting.results[el.id];
            if (voting.ended ? !result : !canVote) return null;
            return (
                <div
                    key={el.id}
                    className={cn(
                        'absolute flex h-7 min-w-7 -translate-x-1/2 -translate-y-1/2 cursor-default items-center justify-center rounded-full border text-xs font-semibold shadow-sm',
                        mine > 0 || voting.ended
                            ? 'border-[var(--accent-primary)] bg-[var(--accent-primary)] text-white'
                            : 'border-[var(--border-strong)] bg-[var(--bg-elevated)] text-[var(--text-secondary)]',
                    )}
                    style={{ left: el.x + el.w - 8, top: el.y + 2 }}
                    title={result?.names.join(', ')}
                    onPointerDown={(event) => event.stopPropagation()}
                    onDoubleClick={(event) => event.stopPropagation()}
                    data-testid="whiteboard-vote"
                >
                    {voting.ended ? (
                        <span className="px-2 tabular-nums">{result.count}</span>
                    ) : (
                        <>
                            {mine > 0 && (
                                <>
                                    <button
                                        type="button"
                                        aria-label={t('whiteboardHub.voting.take')}
                                        className={button}
                                        disabled={busy}
                                        onClick={() => void vote(el.id, mine - 1)}
                                    >
                                        <Minus className="h-3.5 w-3.5" />
                                    </button>
                                    <span className="tabular-nums">{mine}</span>
                                </>
                            )}
                            <button
                                type="button"
                                aria-label={t('whiteboardHub.voting.give')}
                                className={button}
                                disabled={busy || left < 1}
                                onClick={() => void vote(el.id, mine + 1)}
                            >
                                <Plus className="h-3.5 w-3.5" />
                            </button>
                        </>
                    )}
                </div>
            );
        });
}

function VotingForm({ ask }: { ask: AskRoom }) {
    const { t } = useTranslation();
    const [title, setTitle] = useState('');
    const [votes, setVotes] = useState(3);
    const [anonymous, setAnonymous] = useState(true);
    const [busy, setBusy] = useState(false);
    const start = async (event: React.FormEvent) => {
        event.preventDefault();
        setBusy(true);
        await ask('POST', '/votings', {
            title: title.trim() || t('whiteboardHub.voting.title'),
            votes_each: votes,
            is_anonymous: anonymous,
        });
        setBusy(false);
    };
    return (
        <form className="space-y-3" onSubmit={(event) => void start(event)}>
            <p className="text-sm text-[var(--text-muted)]">{t('whiteboardHub.voting.hint')}</p>
            <div className="space-y-1.5">
                <Label htmlFor="whiteboard-voting-title">{t('whiteboardHub.voting.question')}</Label>
                <Input
                    id="whiteboard-voting-title"
                    maxLength={160}
                    value={title}
                    placeholder={t('whiteboardHub.voting.questionHint')}
                    onChange={(event) => setTitle(event.target.value)}
                />
            </div>
            <div className="flex items-center justify-between gap-3">
                <Label htmlFor="whiteboard-voting-each" className="font-normal">
                    {t('whiteboardHub.voting.each')}
                </Label>
                <Input
                    id="whiteboard-voting-each"
                    type="number"
                    min={1}
                    max={20}
                    required
                    className="w-20"
                    value={votes || ''}
                    onChange={(event) => setVotes(Number(event.target.value))}
                />
            </div>
            <div className="flex items-center justify-between gap-3">
                <Label htmlFor="whiteboard-voting-anonymous" className="font-normal">
                    {t('whiteboardHub.voting.anonymous')}
                </Label>
                <Switch id="whiteboard-voting-anonymous" checked={anonymous} onCheckedChange={setAnonymous} />
            </div>
            <Button type="submit" size="sm" className="w-full" disabled={busy} data-testid="whiteboard-voting-start">
                {t('whiteboardHub.voting.start')}
            </Button>
        </form>
    );
}

export function VotingPanel({
    room,
    editable,
    ask,
    nameOf,
    onShow,
}: {
    room: WhiteboardRoom;
    editable: boolean;
    ask: AskRoom;
    /** What an item says, or nothing once it is gone. */
    nameOf: (id: string) => string | null;
    onShow: (id: string) => void;
}) {
    const { t } = useTranslation();
    const [again, setAgain] = useState(false);
    const { voting } = room;
    // A vote without a question of its own needs no second heading.
    const question = voting && voting.title !== t('whiteboardHub.voting.title') && (
        <p className="font-semibold break-words">{voting.title}</p>
    );
    if (!voting || (again && voting.ended)) {
        if (editable) return <VotingForm ask={ask} />;
        return <p className="text-sm text-[var(--text-muted)]">{t('whiteboardHub.voting.none')}</p>;
    }
    const voters = t('whiteboardHub.voting.voters', { count: voting.voters });
    if (!voting.ended) {
        return (
            <div className="space-y-3 text-sm">
                {question}
                <p>{t('whiteboardHub.voting.running')}</p>
                <p className="flex justify-between text-[var(--text-secondary)]">
                    <span>{t('whiteboardHub.voting.left', { count: votesLeft(voting) })}</span>
                    <span>{voters}</span>
                </p>
                <p className="text-xs text-[var(--text-muted)]">
                    {t(voting.is_anonymous ? 'whiteboardHub.voting.isAnonymous' : 'whiteboardHub.voting.isNamed')}
                </p>
                {editable && (
                    <Button
                        type="button"
                        size="sm"
                        variant="outline"
                        className="w-full"
                        onClick={() => {
                            setAgain(false);
                            void ask('POST', `/votings/${voting.id}/end`);
                        }}
                        data-testid="whiteboard-voting-end"
                    >
                        {t('whiteboardHub.voting.end')}
                    </Button>
                )}
            </div>
        );
    }
    const results = Object.entries(voting.results).sort(([, a], [, b]) => b.count - a.count);
    return (
        <div className="space-y-3 text-sm">
            {question}
            <p className="text-xs text-[var(--text-muted)]">{voters}</p>
            {results.length === 0 && <p>{t('whiteboardHub.voting.noVotes')}</p>}
            <ol className="space-y-1">
                {results.map(([id, { count, names }]) => {
                    const name = nameOf(id);
                    return (
                        <li key={id}>
                            <button
                                type="button"
                                disabled={name === null}
                                onClick={() => onShow(id)}
                                className="flex w-full cursor-pointer items-start gap-2 rounded-md p-2 text-left hover:bg-[var(--bg-hover)] disabled:cursor-default"
                            >
                                <span className="min-w-6 shrink-0 rounded-full bg-[var(--accent-subtle)] px-1.5 text-center text-xs leading-5 font-semibold text-[var(--accent-fg)] tabular-nums">
                                    {count}
                                </span>
                                <span className="min-w-0">
                                    <span className="line-clamp-2 break-words">
                                        {name ?? t('whiteboardHub.comments.gone')}
                                    </span>
                                    {names.length > 0 && (
                                        <span className="block text-xs text-[var(--text-muted)]">
                                            {names.join(', ')}
                                        </span>
                                    )}
                                </span>
                            </button>
                        </li>
                    );
                })}
            </ol>
            {editable && (
                <Button type="button" size="sm" variant="outline" className="w-full" onClick={() => setAgain(true)}>
                    {t('whiteboardHub.voting.again')}
                </Button>
            )}
        </div>
    );
}
