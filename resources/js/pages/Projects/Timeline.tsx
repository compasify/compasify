import { Head, Link, router } from '@inertiajs/react';
import { useEffect, useMemo, useRef, useState } from 'react';
import { toast } from 'sonner';
import { Gantt, type Scale } from '@/components/planning/Gantt';
import { ScheduleExchange } from '@/components/planning/ScheduleExchange';
import { Button } from '@/components/ui/button';
import { useTranslation } from '@/i18n';
import { ProjectLayout } from '@/layouts/ProjectLayout';
import { buildJsonHeaders } from '@/lib/http';
import { calculate } from '@/lib/views/planningEngine';
import {
    dateChanges,
    outline,
    previewLinks,
    projectDocument,
    type DateAction,
    type PlanningData,
    type Preview,
    type ScheduleResult,
    type TaskDates,
} from '@/lib/views/scheduling';
import type { Project } from '@/types/org';

interface Filters {
    teams: number[];
    releases: number[];
    epics: number[];
}
interface TimelineData extends PlanningData {
    baselines: (TaskDates & { slot: number; id: number })[];
    capture: boolean;
    releases: { id: number; name: string; date: string | null }[];
    plan: null | {
        id: number;
        owner: boolean;
        name: string;
        projects: string[];
        shared: boolean;
        filters: Partial<Filters>;
    };
}
interface Props {
    project: Project;
    schedule: TimelineData;
}

export default function Timeline(props: Props) {
    return <TimelineView key={`${props.project.id}:${props.schedule.plan?.id}`} {...props} />;
}

function TimelineView({ project, schedule }: Props) {
    const { t } = useTranslation();
    const { plan, tasks, links, today } = schedule;
    const base = `/projects/${project.id}`;
    const [scale, setScale] = useState<Scale>('week');
    const [critical, setCritical] = useState(true);
    const [computed, setComputed] = useState(false);
    const [slot, setSlot] = useState(0);
    const [filters, setFilters] = useState<Filters>({ teams: [], releases: [], epics: [], ...plan?.filters });
    const [shared, setShared] = useState(plan?.shared ?? false);
    const [scenario, setScenario] = useState<Record<number, TaskDates> | null>(null);
    const [result, setResult] = useState<ScheduleResult>();
    const [changes, setChanges] = useState<Preview['changes']>([]);
    const [error, setError] = useState('');
    const request = useRef<AbortController | null>(null);
    const [tip, setTip] = useState<{ id: number; text?: string }>();
    const [pending, setPending] = useState(false);
    const original = useMemo(() => outline(tasks), [tasks]);
    const rows = useMemo(() => original.map((r) => ({ ...r, ...scenario?.[r.id] })), [original, scenario]);
    const { active, ignored } = useMemo(() => previewLinks(links), [links]);
    const name = plan?.name ?? project.name;
    const previewData = useMemo(() => ({ ...schedule, links: active, name }), [schedule, active, name]);
    const doc = useMemo(() => projectDocument(previewData, original), [previewData, original]);
    const candidate = useMemo(
        () => (scenario ? projectDocument(previewData, rows) : doc),
        [doc, previewData, rows, scenario],
    );
    const exchangeDocument = useMemo(
        () => (ignored.size ? projectDocument({ ...schedule, name }, rows) : candidate),
        [ignored, schedule, name, rows, candidate],
    );
    const index = new Map(rows.map((r, i) => [r.id, i + 1]));
    useEffect(() => {
        let current = true;
        setTip(undefined);
        setError('');
        setResult(undefined);
        setChanges([]);
        if (!original.length) return;
        async function run() {
            try {
                const preview = candidate !== doc ? await calculate(project.id, 'what_if', doc, candidate) : null;
                const next = preview?.schedule ?? (await calculate(project.id, 'schedule', doc));
                if (current) {
                    setResult(next);
                    setChanges(preview?.changes ?? []);
                }
            } catch (e) {
                if (current) setError(String(e));
            }
        }
        void run();
        return () => {
            current = false;
            request.current?.abort();
        };
    }, [doc, candidate, project.id, original]);

    async function explain(id: number) {
        if (!result) return;
        request.current?.abort();
        const controller = new AbortController();
        request.current = controller;
        setTip({ id });
        try {
            const info = await calculate(project.id, 'explain_date', candidate, index.get(id), controller.signal);
            if (controller.signal.aborted) return;
            const drivers = info.chain
                .map((c) => `${rows[c.uid - 1]?.key}: ${c.start} · ${t(`planning.driver.${c.driver.kind}`)}`)
                .join(' ← ');
            setTip({ id, text: `${info.date} · ${t('planning.slack')}: ${info.late.total_slack} min · ${drivers}` });
        } catch (e) {
            if (!controller.signal.aborted) setTip({ id, text: String(e) });
        }
    }
    async function mutate(path: string, method: string, body: object) {
        if (pending || scenario || (plan && !plan.owner)) return;
        setPending(true);
        try {
            const response = await fetch(path, { method, headers: buildJsonHeaders(), body: JSON.stringify(body) });
            if (!response.ok) {
                const message = (await response.json()).message ?? response.statusText;
                if (response.status !== 409) throw new Error(message);
                toast.error(message);
            }
            router.reload({ only: ['schedule'], onFinish: () => setPending(false) });
        } catch (e) {
            setPending(false);
            toast.error(String(e));
        }
    }
    function change(id: number, dates: TaskDates, action: DateAction) {
        if (scenario) setScenario({ ...scenario, [id]: dates });
        else {
            const task = original[index.get(id)! - 1];
            const patch = dateChanges(task, dates, action);
            if (Object.keys(patch).length) void mutate(`/issues/${id}`, 'PATCH', patch);
        }
    }
    async function connect(from: number, to: number) {
        try {
            const edge = { from, to, id: 0 };
            if (ignored.size && previewLinks([...links, edge]).ignored.has(edge)) {
                toast.error(t('planning.cycleRejected'));
                return;
            }
            const trial = projectDocument({ ...previewData, links: [...active, edge] }, original);
            await calculate(project.id, 'schedule', trial);
            await mutate(`/issues/${from}/links`, 'POST', { target_issue_id: to, link_type: 'blocks' });
        } catch (e) {
            toast.error(String(e));
        }
    }
    const baseline = new Map(schedule.baselines.filter((b) => b.slot === slot).map((b) => [b.id, b]));
    const path = new Set<number>();
    const options = {
        teams: new Map<number, string>(),
        epics: new Map<number, string>(),
        releases: new Map(schedule.releases.map((r) => [r.id, `${r.name} ${r.date ?? ''}`])),
    };
    const included = new Set<number>();
    let epic = 0;
    for (const [i, row] of rows.entries()) {
        if (!row.depth) epic = 0;
        if (row.epic) {
            epic = row.id;
            options.epics.set(row.id, `${row.key} ${row.summary}`);
        }
        if (row.team) options.teams.set(row.team, row.teamName ?? String(row.team));
        if (critical && result?.tasks[i + 1]?.critical) path.add(row.id);
        if (filters.teams.length && !filters.teams.includes(row.team ?? 0)) continue;
        if (filters.releases.length && !row.releases.some((id) => filters.releases.includes(id))) continue;
        if (filters.epics.length && !filters.epics.includes(epic)) continue;
        included.add(row.id);
    }
    const visible = rows
        .filter((row) => included.has(row.id))
        .map((row) => {
            const outcome = result?.tasks[index.get(row.id)!];
            const useOutcome = (computed || (scenario && !scenario[row.id])) && outcome?.start;
            return {
                ...row,
                edit: scenario !== null || (row.edit && !computed),
                link: row.link && !scenario && !pending,
                start: useOutcome ? outcome.start.slice(0, 10) : row.start,
                end: useOutcome ? outcome.finish.slice(0, 10) : row.end,
            };
        });
    const edges = links.filter((e) => included.has(e.from) && included.has(e.to));
    function download() {
        const blob = new Blob(
            [JSON.stringify({ name: plan?.name ?? project.name, tasks: visible, links: edges, filters }, null, 2)],
            { type: 'application/json' },
        );
        const a = document.createElement('a');
        a.href = URL.createObjectURL(blob);
        a.download = `${project.key}-timeline.json`;
        a.click();
        URL.revokeObjectURL(a.href);
    }
    return (
        <ProjectLayout project={project} wide tabs activeTab={plan ? 'plan' : 'timeline'}>
            <Head title={plan?.name ?? t('projects.views.timeline')} />
            <section className="min-w-0 space-y-3 p-4 text-sm">
                <div className="flex flex-wrap items-center gap-3">
                    <h1 className="text-lg font-semibold">{plan?.name ?? t('projects.views.timeline')}</h1>
                    {plan && (
                        <span>
                            {plan.projects.join(' · ')} {!plan.owner && `· ${t('planning.readOnly')}`}
                        </span>
                    )}
                    <Button variant="outline" size="sm" asChild>
                        <Link href={`${base}/plans`}>{t('planning.portfolio')}</Link>
                    </Button>
                    <Button variant="outline" size="sm" onClick={download}>
                        {t('planning.export')}
                    </Button>
                </div>
                {!plan && (
                    <ScheduleExchange
                        projectId={project.id}
                        scheduleDocument={exchangeDocument}
                        today={today}
                        canImport={schedule.capture}
                    />
                )}
                {plan && (
                    <div className="flex flex-wrap items-center gap-3">
                        {(['teams', 'releases', 'epics'] as const).map((key) => (
                            <details key={key} className="relative">
                                <summary className="cursor-pointer">
                                    {t(`planning.${key}`)} ({filters[key].length})
                                </summary>
                                <div className="absolute z-30 max-h-64 w-72 overflow-auto rounded border bg-[var(--bg-canvas)] p-3 shadow">
                                    <Button
                                        size="sm"
                                        variant="ghost"
                                        onClick={() => setFilters({ ...filters, [key]: [] })}
                                    >
                                        {t('planning.all')}
                                    </Button>
                                    {[...options[key]].map(([id, name]) => (
                                        <label key={id} className="block py-1">
                                            <input
                                                type="checkbox"
                                                checked={filters[key].includes(id)}
                                                onChange={(e) =>
                                                    setFilters({
                                                        ...filters,
                                                        [key]: e.target.checked
                                                            ? [...filters[key], id]
                                                            : filters[key].filter((x) => x !== id),
                                                    })
                                                }
                                            />{' '}
                                            {name}
                                        </label>
                                    ))}
                                </div>
                            </details>
                        ))}
                        {plan.owner && (
                            <>
                                <label>
                                    <input
                                        type="checkbox"
                                        checked={shared}
                                        onChange={(e) => setShared(e.target.checked)}
                                    />{' '}
                                    {t('planning.share')}
                                </label>
                                <Button
                                    size="sm"
                                    onClick={() =>
                                        router.patch(
                                            `${base}/plans/${plan.id}`,
                                            { ...filters, shared },
                                            { onError: (e) => toast.error(Object.values(e).join(' ')) },
                                        )
                                    }
                                >
                                    {t('common.save')}
                                </Button>
                            </>
                        )}
                        {plan.shared && (
                            <Button
                                variant="outline"
                                size="sm"
                                onClick={() =>
                                    void navigator.clipboard
                                        .writeText(location.href)
                                        .then(() => toast.success(t('planning.copied')))
                                }
                            >
                                {t('planning.copy')}
                            </Button>
                        )}
                    </div>
                )}
                <div className="flex flex-wrap items-center gap-3">
                    <div role="group" aria-label={t('planning.scale')} className="flex gap-1">
                        {(['day', 'week', 'month', 'quarter'] as const).map((s) => (
                            <Button
                                key={s}
                                aria-pressed={s === scale}
                                variant={s === scale ? 'default' : 'outline'}
                                size="sm"
                                onClick={() => setScale(s)}
                            >
                                {t(`planning.${s}`)}
                            </Button>
                        ))}
                    </div>
                    <label>
                        <input type="checkbox" checked={critical} onChange={(e) => setCritical(e.target.checked)} />{' '}
                        {t('planning.critical')}
                    </label>
                    <label>
                        <input
                            type="checkbox"
                            checked={computed}
                            disabled={!!scenario}
                            onChange={(e) => setComputed(e.target.checked)}
                        />{' '}
                        {t('planning.computed')}
                    </label>
                    <select
                        aria-label={t('planning.baseline')}
                        className="rounded border bg-[var(--bg-canvas)] p-1"
                        value={slot}
                        onChange={(e) => setSlot(Number(e.target.value))}
                    >
                        {Array.from({ length: 11 }, (_, i) => (
                            <option key={i} value={i}>
                                {t('planning.baseline')} {i} {schedule.baselines.some((b) => b.slot === i) ? '✓' : ''}
                            </option>
                        ))}
                    </select>
                    {schedule.capture && !scenario && (
                        <Button
                            variant="outline"
                            size="sm"
                            onClick={() => {
                                if (!baseline.size || confirm(t('planning.overwrite')))
                                    router.post(`${base}/baselines`, { slot }, { preserveScroll: true });
                            }}
                        >
                            {t('planning.capture')}
                        </Button>
                    )}
                    <Button
                        size="sm"
                        onClick={() => {
                            setComputed(false);
                            setScenario(scenario ? null : {});
                        }}
                    >
                        {scenario ? t('planning.discard') : t('planning.scenario')}
                    </Button>
                </div>
                <p className="text-xs text-[var(--text-muted)]">
                    {scenario ? t('planning.sandbox') : t('planning.guide')} {t('planning.keyboard')}
                </p>
                {ignored.size > 0 && <p role="alert">{t('planning.cycles', { n: ignored.size })}</p>}
                {error && (
                    <p role="alert" className="text-red-600">
                        {t('planning.failed')} {error}
                    </p>
                )}
                <p role="status" className="break-words text-xs">
                    {tip && `${rows[index.get(tip.id)! - 1]?.key}: ${tip.text ?? t('common.loading')}`}
                </p>
                <Gantt
                    rows={visible}
                    today={today}
                    scale={scale}
                    critical={path}
                    baseline={baseline}
                    links={edges}
                    canExplain={!!result}
                    saving={pending}
                    explaining={tip && !tip.text ? tip.id : undefined}
                    onChange={change}
                    onLink={connect}
                    onExplain={explain}
                />
                {!visible.length && <p>{t('planning.empty')}</p>}
                {changes.map((c) => (
                    <p key={c.task}>
                        {rows[c.task - 1]?.key}: {c.before?.start} – {c.before?.finish} → {c.after?.start} –{' '}
                        {c.after?.finish}
                    </p>
                ))}
                {edges.map((e) => {
                    const from = rows[index.get(e.from)! - 1],
                        to = rows[index.get(e.to)! - 1];
                    return (
                        <div key={e.id}>
                            {from.key} → {to.key} {ignored.has(e) && <span>{t('planning.cycle')}</span>}
                            {from.link && !scenario && (
                                <Button
                                    size="sm"
                                    variant="ghost"
                                    onClick={() => void mutate(`/issues/${from.id}/links`, 'DELETE', { link_id: e.id })}
                                >
                                    {t('common.remove')}
                                </Button>
                            )}
                        </div>
                    );
                })}
            </section>
        </ProjectLayout>
    );
}
