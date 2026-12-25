import { Link, useForm } from '@inertiajs/react';
import { ChevronDown, ChartNoAxesColumn, FilePlus2, Plus, Sparkles } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import { SettingsField, SettingsNote } from '@/components/settings/SettingsPrimitives';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import { Input } from '@/components/ui/input';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Skeleton } from '@/components/ui/skeleton';
import { Textarea } from '@/components/ui/textarea';
import { useTranslation } from '@/i18n';
import { openIssueCreate } from '@/layouts/AppShell';
import { buildJsonHeaders } from '@/lib/http';

export interface SprintOption {
    id: number;
    name: string;
    state: 'future' | 'active' | 'closed';
}

interface Summary {
    sprint_id: number;
    total: number;
    done: number;
    remaining: number;
    risks: {
        key: string;
        summary: string;
        reasons: ('blocked' | 'flagged' | 'unassigned' | 'overdue' | 'after_sprint')[];
        id: number;
        blockers: [number, string][];
    }[];
}

/** The toolbar actions of the project memory page. Each one opens its own dialog. */
export function MemoryActions({
    projectId,
    canPropose,
    canCreate,
    aiEnabled,
    sprints,
}: {
    projectId: number;
    canPropose: boolean;
    canCreate: boolean;
    aiEnabled: boolean;
    sprints: SprintOption[];
}) {
    const { t } = useTranslation();
    const [open, setOpen] = useState<'decision' | 'draft' | 'sprint' | null>(null);
    const path = `/projects/${projectId}/memory`;
    const dialog = (name: 'decision' | 'draft' | 'sprint') => ({
        open: open === name,
        onOpenChange: (next: boolean) => setOpen(next ? name : null),
    });
    const tools = [
        ...(canCreate ? [{ id: 'draft' as const, icon: FilePlus2 }] : []),
        ...(sprints.length > 0 ? [{ id: 'sprint' as const, icon: ChartNoAxesColumn }] : []),
    ];

    return (
        <>
            {tools.length === 1 &&
                tools.map(({ id, icon: Icon }) => (
                    <Button key={id} type="button" size="sm" variant="outline" onClick={() => setOpen(id)}>
                        <Icon className="size-4" />
                        {t(`projectMemory.${id}.open`)}
                    </Button>
                ))}
            {tools.length > 1 && (
                <DropdownMenu modal={false}>
                    <DropdownMenuTrigger asChild>
                        <Button type="button" size="sm" variant="outline">
                            <Sparkles className="size-4" />
                            {t('projectMemory.assistant')}
                            <ChevronDown className="size-3.5" />
                        </Button>
                    </DropdownMenuTrigger>
                    <DropdownMenuContent align="end" className="w-72">
                        {tools.map(({ id, icon: Icon }) => (
                            <DropdownMenuItem key={id} className="items-start gap-3" onSelect={() => setOpen(id)}>
                                <Icon className="mt-0.5 size-4 shrink-0 text-[var(--text-muted)]" />
                                <span className="min-w-0">
                                    <span className="block font-medium">{t(`projectMemory.${id}.open`)}</span>
                                    <span className="block text-xs text-[var(--text-muted)]">
                                        {t(`projectMemory.${id}.openHint`)}
                                    </span>
                                </span>
                            </DropdownMenuItem>
                        ))}
                    </DropdownMenuContent>
                </DropdownMenu>
            )}
            {canPropose && (
                <Button type="button" size="sm" onClick={() => setOpen('decision')}>
                    <Plus className="size-4" />
                    {t('projectMemory.decision.open')}
                </Button>
            )}

            {canPropose && <DecisionDialog path={path} {...dialog('decision')} />}
            {canCreate && <DraftDialog path={path} projectId={projectId} aiEnabled={aiEnabled} {...dialog('draft')} />}
            {sprints.length > 0 && <SprintDialog path={path} sprints={sprints} {...dialog('sprint')} />}
        </>
    );
}

interface DialogState {
    open: boolean;
    onOpenChange: (open: boolean) => void;
}

function DecisionDialog({ path, open, onOpenChange }: DialogState & { path: string }) {
    const { t } = useTranslation();
    const form = useForm({ content: '', source_type: 'issue', source: '' });
    const errors = form.errors as Record<string, string | undefined>;
    const isIssue = form.data.source_type === 'issue';

    function submit(event: React.FormEvent) {
        event.preventDefault();
        form.transform((data) => ({
            content: data.content,
            source_ref: `${data.source_type}:${data.source.trim()}`,
        }));
        form.post(path, {
            preserveScroll: true,
            onSuccess: () => {
                form.reset();
                onOpenChange(false);
            },
        });
    }

    return (
        <Dialog open={open} onOpenChange={onOpenChange}>
            <DialogContent className="sm:max-w-lg">
                <DialogHeader>
                    <DialogTitle>{t('projectMemory.decision.open')}</DialogTitle>
                    <DialogDescription>{t('projectMemory.decision.description')}</DialogDescription>
                </DialogHeader>
                <form onSubmit={submit} className="space-y-4">
                    <SettingsField
                        id="memory-decision"
                        label={t('projectMemory.decision.content')}
                        error={errors.content ?? errors.project}
                    >
                        <Textarea
                            id="memory-decision"
                            rows={6}
                            required
                            maxLength={8000}
                            value={form.data.content}
                            onChange={(event) => form.setData('content', event.target.value)}
                        />
                    </SettingsField>
                    <div className="grid gap-4 sm:grid-cols-2">
                        <SettingsField id="memory-source-type" label={t('projectMemory.decision.sourceType')}>
                            <Select
                                value={form.data.source_type}
                                onValueChange={(value) =>
                                    form.setData({ ...form.data, source_type: value, source: '' })
                                }
                            >
                                <SelectTrigger id="memory-source-type">
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    <SelectItem value="issue">{t('projectMemory.decision.issue')}</SelectItem>
                                    <SelectItem value="doc">{t('projectMemory.decision.document')}</SelectItem>
                                </SelectContent>
                            </Select>
                        </SettingsField>
                        <SettingsField
                            id="memory-source"
                            label={t(
                                isIssue ? 'projectMemory.decision.issueKey' : 'projectMemory.decision.documentNumber',
                            )}
                            hint={isIssue ? undefined : t('projectMemory.decision.documentHint')}
                            error={errors.source_ref}
                        >
                            <Input
                                id="memory-source"
                                required
                                maxLength={70}
                                inputMode={isIssue ? 'text' : 'numeric'}
                                placeholder={isIssue ? 'PROJ-42' : '123'}
                                className="font-mono"
                                value={form.data.source}
                                onChange={(event) => form.setData('source', event.target.value)}
                            />
                        </SettingsField>
                    </div>
                    <DialogButtons>
                        <Button type="button" variant="outline" onClick={() => onOpenChange(false)}>
                            {t('common.cancel')}
                        </Button>
                        <Button
                            type="submit"
                            disabled={form.processing || !form.data.content.trim() || !form.data.source.trim()}
                        >
                            {form.processing ? t('common.saving') : t('projectMemory.decision.submit')}
                        </Button>
                    </DialogButtons>
                </form>
            </DialogContent>
        </Dialog>
    );
}

export function DialogButtons({ children }: { children: React.ReactNode }) {
    return <div className="flex flex-col-reverse gap-2 pt-1 sm:flex-row sm:justify-end">{children}</div>;
}

function DraftDialog({
    path,
    projectId,
    aiEnabled,
    open,
    onOpenChange,
}: DialogState & {
    path: string;
    projectId: number;
    aiEnabled: boolean;
}) {
    const { t } = useTranslation();
    const [description, setDescription] = useState('');
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState(false);
    const pending = useRef<AbortController | null>(null);
    const descriptionRevision = useRef(0);
    useEffect(() => () => pending.current?.abort(), []);

    function changeOpen(next: boolean) {
        if (!next) {
            pending.current?.abort();
            pending.current = null;
            setBusy(false);
            setError(false);
        }
        onOpenChange(next);
    }

    async function prepare(useAi: boolean) {
        if (pending.current) return;
        const controller = new AbortController();
        const revision = descriptionRevision.current;
        pending.current = controller;
        setBusy(true);
        setError(false);
        try {
            const response = await fetch(`${path}/issue-draft`, {
                method: 'POST',
                signal: controller.signal,
                headers: buildJsonHeaders(),
                body: JSON.stringify({ description, use_ai: useAi }),
            });
            if (!response.ok) throw new Error('Issue draft request failed');
            const data: { summary: string; description: string } = await response.json();
            if (controller.signal.aborted) return;
            onOpenChange(false);
            openIssueCreate({
                projectId,
                lockProject: true,
                summary: data.summary,
                description_json: {
                    type: 'doc',
                    content: data.description.split(/\r?\n/).map((line) => ({
                        type: 'paragraph',
                        ...(line ? { content: [{ type: 'text', text: line }] } : {}),
                    })),
                },
                redirect_back: true,
                onCreated: () => {
                    if (descriptionRevision.current === revision) setDescription('');
                },
            });
        } catch {
            if (!controller.signal.aborted) setError(true);
        } finally {
            if (!controller.signal.aborted) {
                pending.current = null;
                setBusy(false);
            }
        }
    }

    return (
        <Dialog open={open} onOpenChange={changeOpen}>
            <DialogContent className="sm:max-w-lg">
                <DialogHeader>
                    <DialogTitle>{t('projectMemory.draft.title')}</DialogTitle>
                    <DialogDescription>
                        {t(aiEnabled ? 'projectMemory.draft.aiHint' : 'projectMemory.draft.manualHint')}
                    </DialogDescription>
                </DialogHeader>
                <div className="space-y-4" aria-busy={busy}>
                    <SettingsField
                        id="memory-draft"
                        label={t('projectMemory.draft.description')}
                        error={error ? t('projectMemory.draft.error') : undefined}
                    >
                        <Textarea
                            id="memory-draft"
                            rows={7}
                            maxLength={4000}
                            value={description}
                            disabled={busy}
                            onChange={(event) => {
                                descriptionRevision.current += 1;
                                setDescription(event.target.value);
                            }}
                        />
                    </SettingsField>
                    <DialogButtons>
                        {aiEnabled && (
                            <Button
                                type="button"
                                variant="outline"
                                disabled={busy || !description.trim()}
                                onClick={() => void prepare(false)}
                            >
                                {t('projectMemory.draft.useAsWritten')}
                            </Button>
                        )}
                        <Button
                            type="button"
                            disabled={busy || !description.trim()}
                            onClick={() => void prepare(aiEnabled)}
                        >
                            {aiEnabled && <Sparkles className="size-4" />}
                            {busy
                                ? t('common.loading')
                                : t(aiEnabled ? 'projectMemory.draft.prepareWithAi' : 'projectMemory.draft.prepare')}
                        </Button>
                    </DialogButtons>
                </div>
            </DialogContent>
        </Dialog>
    );
}

function SprintDialog({ path, sprints, open, onOpenChange }: DialogState & { path: string; sprints: SprintOption[] }) {
    const { t } = useTranslation();
    const [selected, setSelected] = useState(() =>
        String((sprints.find((sprint) => sprint.state === 'active') ?? sprints[0]).id),
    );
    const [attempt, setAttempt] = useState(0);
    const [summary, setSummary] = useState<Summary>();
    const [error, setError] = useState(false);

    useEffect(() => {
        if (!open) return;
        const controller = new AbortController();
        setSummary(undefined);
        setError(false);
        fetch(`${path}/sprints/${selected}`, {
            headers: { Accept: 'application/json' },
            signal: controller.signal,
        })
            .then((response) => {
                if (!response.ok) throw new Error('Sprint summary request failed');
                return response.json();
            })
            .then((data: Summary) => {
                if (!controller.signal.aborted) setSummary(data);
            })
            .catch(() => {
                if (!controller.signal.aborted) setError(true);
            });
        return () => controller.abort();
    }, [open, path, selected, attempt]);

    const closed = sprints.find((sprint) => String(sprint.id) === selected)?.state === 'closed';

    return (
        <Dialog open={open} onOpenChange={onOpenChange}>
            <DialogContent
                className="sm:max-w-xl"
                header={
                    <DialogHeader>
                        <DialogTitle>{t('projectMemory.sprint.title')}</DialogTitle>
                        <DialogDescription>{t('projectMemory.sprint.description')}</DialogDescription>
                    </DialogHeader>
                }
            >
                <div className="space-y-5" aria-busy={!summary && !error}>
                    <SettingsField id="memory-sprint" label={t('projectMemory.sprint.choose')}>
                        <Select value={selected} onValueChange={setSelected}>
                            <SelectTrigger id="memory-sprint">
                                <SelectValue />
                            </SelectTrigger>
                            <SelectContent>
                                {sprints.map((sprint) => (
                                    <SelectItem key={sprint.id} value={String(sprint.id)}>
                                        {sprint.name} · {t(`projectMemory.sprint.states.${sprint.state}`)}
                                    </SelectItem>
                                ))}
                            </SelectContent>
                        </Select>
                    </SettingsField>
                    {error ? (
                        <SettingsNote tone="danger" role="alert">
                            {t('projectMemory.sprint.error')}{' '}
                            <button
                                type="button"
                                className="cursor-pointer font-medium underline"
                                onClick={() => setAttempt((value) => value + 1)}
                            >
                                {t('projectMemory.sprint.retry')}
                            </button>
                        </SettingsNote>
                    ) : !summary ? (
                        <Skeleton className="h-28 w-full" />
                    ) : (
                        <div className="space-y-5" aria-live="polite">
                            <dl className="grid grid-cols-3 divide-x divide-[var(--border-subtle)] rounded-lg border border-[var(--border-default)]">
                                {(['total', 'done', 'remaining'] as const).map((key) => (
                                    <div key={key} className="px-4 py-3">
                                        <dt className="text-xs text-[var(--text-muted)]">
                                            {t(`projectMemory.sprint.${key}`)}
                                        </dt>
                                        <dd className="mt-1 text-xl font-semibold tabular-nums">{summary[key]}</dd>
                                    </div>
                                ))}
                            </dl>
                            <section>
                                <h3 className="flex items-center gap-2 text-sm font-semibold">
                                    {t('projectMemory.sprint.risks')}
                                    {summary.risks.length > 0 && <Badge>{summary.risks.length}</Badge>}
                                </h3>
                                {summary.risks.length === 0 ? (
                                    <p className="mt-1 text-sm text-[var(--text-muted)]">
                                        {t(closed ? 'projectMemory.sprint.closed' : 'projectMemory.sprint.noRisks')}
                                    </p>
                                ) : (
                                    <ul className="mt-1 divide-y divide-[var(--border-subtle)]">
                                        {summary.risks.map((risk) => (
                                            <li key={risk.key} className="space-y-1.5 py-3 text-sm">
                                                <p className="wrap-anywhere">
                                                    <Link
                                                        href={`${path}/issues/${risk.id}`}
                                                        className="mr-2 font-mono text-[13px] text-[var(--accent-fg)] hover:underline"
                                                    >
                                                        {risk.key}
                                                    </Link>
                                                    {risk.summary}
                                                </p>
                                                <div className="flex flex-wrap items-center gap-1.5">
                                                    {risk.reasons.map((reason) => (
                                                        <Badge key={reason} variant="warning">
                                                            {t(`projectMemory.sprint.reasons.${reason}`)}
                                                        </Badge>
                                                    ))}
                                                </div>
                                                {risk.blockers.length > 0 && (
                                                    <p className="flex flex-wrap gap-x-2 text-xs text-[var(--text-muted)]">
                                                        {t('projectMemory.sprint.blockedBy')}
                                                        {risk.blockers.map(([id, key]) => (
                                                            <Link
                                                                key={id}
                                                                href={`${path}/issues/${id}`}
                                                                className="font-mono text-[var(--accent-fg)] hover:underline"
                                                            >
                                                                {key}
                                                            </Link>
                                                        ))}
                                                    </p>
                                                )}
                                            </li>
                                        ))}
                                    </ul>
                                )}
                            </section>
                        </div>
                    )}
                </div>
            </DialogContent>
        </Dialog>
    );
}
