import { Head, Link, router } from '@inertiajs/react';
import { useMemo, useRef, useState } from 'react';
import { toast } from 'sonner';
import {
    ScheduleCommitDialog,
    UndoCommitBanner,
    type ProposedScheduleChange,
} from '@/components/planning/ScheduleCommitDialog';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogDescription, DialogTitle } from '@/components/ui/dialog';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { useTranslation } from '@/i18n';
import { ProjectSearch, useProjectSearch } from '@/components/shell/ProjectSearch';
import { ProjectLayout } from '@/layouts/ProjectLayout';
import {
    effectiveRate,
    isOverloaded,
    workload,
    workloadItems,
    type CapacityData,
    type Group,
    type Period,
    type Unit,
} from '@/lib/views/capacity';
import { calculate } from '@/lib/views/planningEngine';
import { day, iso, outline, previewLinks, projectDocument, type Preview } from '@/lib/views/scheduling';
import type { Project } from '@/types/org';

const field = 'max-w-56 rounded border border-[var(--border-default)] bg-[var(--bg-canvas)] p-1.5';
const drillDown =
    'cursor-pointer rounded px-1 underline decoration-[var(--border-strong)] underline-offset-2 hover:decoration-current focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)]';

export default function Capacity({ project, capacity }: { project: Project; capacity: CapacityData }) {
    const { t, locale } = useTranslation();
    const [period, setPeriod] = useState<Period>({
        start: capacity.today,
        end: iso(day(capacity.today) + 13),
        sprint: null,
    });
    const [group, setGroup] = useState<Group>('member');
    const [unit, setUnit] = useState<Unit>('minutes');
    const [busy, setBusy] = useState(false);
    const [preview, setPreview] = useState<Preview>();
    const [levelCommitOpen, setLevelCommitOpen] = useState(false);
    const [levelUndo, setLevelUndo] = useState<{ undoToken: string; summary: string } | null>(null);
    const [resource, setResource] = useState('');
    const [date, setDate] = useState(capacity.today);
    const [detail, setDetail] = useState<{ resource: string; date: string }>();
    const detailTrigger = useRef<HTMLButtonElement>(null);
    const load = useMemo(() => workload(capacity, group, period, unit), [capacity, group, period, unit]);
    const search = useProjectSearch();
    const visible = load?.rows.filter((row) => search.matches(row.name)) ?? [];
    const selected = load?.rows.find((row) => row.id === resource) ?? load?.rows[0];
    const detailRow = load?.rows.find((row) => row.id === detail?.resource);
    const detailCell = detailRow?.cells.find((cell) => cell.date === detail?.date);
    const items = detail && load ? workloadItems(load.tasks, group, detail.resource, unit, detail.date) : [];
    const rate = effectiveRate(capacity.rates, selected?.id ?? '', date);
    const rows = outline((load?.tasks ?? []).map((task) => ({ ...task, parent: null })));
    const dependencies = useMemo(() => {
        const ids = new Set(load?.tasks.map((task) => task.id));
        return previewLinks(capacity.links.filter((edge) => ids.has(edge.from) && ids.has(edge.to)));
    }, [load, capacity.links]);
    const display = (value: number | null) =>
        value === null
            ? '—'
            : (value / (unit === 'minutes' ? 60 : 1)).toLocaleString(locale, { maximumFractionDigits: 2 });
    const detailsLabel = t('planning.workloadDetails');
    const overloadLabel = t('planning.overloadedDays');
    const unknownDaysLabel = (count: number) => t('planning.unknownDays', { count });
    const canLevel =
        rows.length > 0 &&
        rows.every((task) => effectiveRate(capacity.rates, `${group}:${task[group]}`, period.start)?.[unit]);
    async function level() {
        setBusy(true);
        setPreview(undefined);
        try {
            const doc = projectDocument(
                { ...capacity, name: project.name, links: dependencies.active },
                rows,
                (task, days) => {
                    const resource = `${group}:${task[group]}`;
                    const available = effectiveRate(capacity.rates, resource, period.start)![unit];
                    return {
                        resource,
                        units: Math.round(((task[unit] ?? 0) * 10000) / (days * available)),
                        maximum: 10000,
                    };
                },
            );
            setPreview(await calculate(project.id, 'level_resources', doc));
        } catch (error) {
            toast.error(String(error));
        } finally {
            setBusy(false);
        }
    }
    return (
        <ProjectLayout project={project} wide tabs activeTab="capacity">
            <Head title={t('projects.views.capacity')} />
            <section className="space-y-4 p-4 text-sm">
                <fieldset
                    disabled={busy}
                    className="flex flex-wrap items-center gap-2"
                    onChange={() => setPreview(undefined)}
                >
                    <Select
                        value={group}
                        onValueChange={(value) => {
                            setGroup(value as Group);
                            setPreview(undefined);
                        }}
                    >
                        <SelectTrigger aria-label={t('planning.group')} className="w-auto">
                            <SelectValue />
                        </SelectTrigger>
                        <SelectContent>
                            <SelectItem value="member">{t('planning.members')}</SelectItem>
                            <SelectItem value="team">{t('planning.teams')}</SelectItem>
                        </SelectContent>
                    </Select>
                    <Select
                        value={unit}
                        onValueChange={(value) => {
                            setUnit(value as Unit);
                            setPreview(undefined);
                        }}
                    >
                        <SelectTrigger aria-label={t('planning.unit')} className="w-auto">
                            <SelectValue />
                        </SelectTrigger>
                        <SelectContent>
                            <SelectItem value="minutes">{t('planning.hours')}</SelectItem>
                            <SelectItem value="points">{t('planning.points')}</SelectItem>
                        </SelectContent>
                    </Select>
                    <Select
                        value={period.sprint?.toString() ?? 'range'}
                        onValueChange={(value) => {
                            const sprint = capacity.sprints.find((s) => s.id === Number(value));
                            setPreview(undefined);
                            setPeriod({
                                start: sprint?.start ?? period.start,
                                end: sprint?.end ?? period.end,
                                sprint: sprint?.id ?? null,
                            });
                        }}
                    >
                        <SelectTrigger aria-label={t('planning.period')} className="w-auto max-w-56">
                            <SelectValue />
                        </SelectTrigger>
                        <SelectContent>
                            <SelectItem value="range">{t('planning.range')}</SelectItem>
                            {capacity.sprints.map((s) => (
                                <SelectItem key={s.id} value={s.id.toString()}>
                                    {s.name}
                                </SelectItem>
                            ))}
                        </SelectContent>
                    </Select>
                    {(['start', 'end'] as const).map((key) => (
                        <label key={key}>
                            {t(`planning.${key}`)}{' '}
                            <input
                                className={field}
                                type="date"
                                value={period[key]}
                                onChange={(e) => setPeriod({ ...period, [key]: e.target.value })}
                            />
                        </label>
                    ))}
                </fieldset>
                {!load?.days.length ? (
                    <p role="alert">{t('planning.invalidRange')}</p>
                ) : (
                    <>
                        <div className="flex flex-wrap items-center gap-2">
                            {load.rows.length > 0 && <ProjectSearch {...search.controls} empty={!visible.length} />}
                            <p>{t('planning.missing', { n: load.missing })}</p>
                        </div>
                        <div className="max-h-[48vh] overflow-auto rounded border border-[var(--border-default)]">
                            <table className="w-full text-right text-xs whitespace-nowrap tabular-nums">
                                <thead className="sticky top-0 z-10 bg-[var(--bg-subtle)]">
                                    <tr>
                                        <th className="p-3 text-left">
                                            {t(group === 'member' ? 'planning.members' : 'planning.teams')}
                                        </th>
                                        <th className="p-3">{t('planning.load')}</th>
                                        <th className="p-3">{overloadLabel}</th>
                                        {capacity.admin && unit === 'minutes' && (
                                            <th className="p-3">{t('planning.cost')}</th>
                                        )}
                                        {load.days.map((d) => (
                                            <th className="p-2" key={d}>
                                                {iso(d).slice(5)}
                                            </th>
                                        ))}
                                    </tr>
                                </thead>
                                <tbody>
                                    {visible.map((row) => (
                                        <tr className="border-t border-[var(--border-default)]" key={row.id}>
                                            <th className="sticky left-0 bg-[var(--bg-canvas)] p-3 text-left">
                                                {row.name}
                                            </th>
                                            <td
                                                className={`px-3 ${isOverloaded(row.load, row.capacity) ? 'font-bold text-red-600' : ''}`}
                                            >
                                                {display(row.load)} / {display(row.capacity)}
                                            </td>
                                            <td className="px-3">
                                                {row.overloadedDays ?? '—'}
                                                {row.unknownDays > 0 && (
                                                    <span className="block text-[var(--text-muted)]">
                                                        {unknownDaysLabel(row.unknownDays)}
                                                    </span>
                                                )}
                                            </td>
                                            {capacity.admin && unit === 'minutes' && (
                                                <td className="px-3">
                                                    {row.cost === null ? '—' : (row.cost / 100).toFixed(2)}
                                                </td>
                                            )}
                                            {row.cells.map((c) => (
                                                <td
                                                    title={`${row.name} · ${c.date}: ${display(c.load)} / ${display(c.capacity)}`}
                                                    key={c.date}
                                                    className={`p-2 ${c.capacity === null ? 'bg-slate-400/15' : isOverloaded(c.load, c.capacity) ? 'bg-red-500/30 font-bold' : c.load ? 'bg-emerald-500/20' : ''}`}
                                                >
                                                    {c.load > 0 ? (
                                                        <button
                                                            type="button"
                                                            className={drillDown}
                                                            aria-label={`${detailsLabel}: ${row.name} · ${c.date} · ${display(c.load)} / ${display(c.capacity)}`}
                                                            onClick={(event) => {
                                                                detailTrigger.current = event.currentTarget;
                                                                setDetail({ resource: row.id, date: c.date });
                                                            }}
                                                        >
                                                            {display(c.load)} / {display(c.capacity)}
                                                        </button>
                                                    ) : (
                                                        `${display(c.load)} / ${display(c.capacity)}`
                                                    )}
                                                </td>
                                            ))}
                                        </tr>
                                    ))}
                                </tbody>
                            </table>
                        </div>
                        <p className="text-xs">{t('planning.legend')}</p>
                        <Dialog open={!!detailCell} onOpenChange={(open) => !open && setDetail(undefined)}>
                            <DialogContent
                                onCloseAutoFocus={(event) => {
                                    event.preventDefault();
                                    detailTrigger.current?.focus();
                                }}
                                header={
                                    <div className="pb-3">
                                        <DialogTitle>{detailsLabel}</DialogTitle>
                                        <DialogDescription>
                                            {detailRow?.name} · {detail?.date} · {t('planning.load')}:{' '}
                                            {display(detailCell?.load ?? 0)} / {display(detailCell?.capacity ?? null)} ·{' '}
                                            {t(unit === 'minutes' ? 'planning.hours' : 'planning.points')}
                                        </DialogDescription>
                                    </div>
                                }
                            >
                                <ul className="divide-y divide-[var(--border-default)] text-sm">
                                    {items.map(({ task, amount }) => (
                                        <li className="flex items-start justify-between gap-3 py-2" key={task.id}>
                                            <Link href={`/browse/${task.key}`} className="hover:underline">
                                                <strong>{task.key}</strong> · {task.summary}
                                            </Link>
                                            <span className="tabular-nums">{display(amount)}</span>
                                        </li>
                                    ))}
                                </ul>
                            </DialogContent>
                        </Dialog>
                        {capacity.admin && selected && (
                            <form
                                className="flex flex-wrap items-end gap-3"
                                onSubmit={(e) => {
                                    e.preventDefault();
                                    const values = new FormData(e.currentTarget);
                                    router.post(
                                        `/projects/${project.id}/capacity/rates`,
                                        {
                                            resource: selected.id,
                                            effective_from: date,
                                            minutes: Number(values.get('minutes')),
                                            points: Number(values.get('points')),
                                            hourly_cents: values.get('cents') ? Number(values.get('cents')) : null,
                                        },
                                        {
                                            preserveScroll: true,
                                            onSuccess: () => setPreview(undefined),
                                            onError: (errors) => toast.error(Object.values(errors).join(' ')),
                                        },
                                    );
                                }}
                            >
                                <div>
                                    <label htmlFor="capacity-rate-resource">{t('planning.resource')}</label>
                                    <Select value={selected.id} onValueChange={setResource}>
                                        <SelectTrigger id="capacity-rate-resource" className="max-w-56">
                                            <SelectValue />
                                        </SelectTrigger>
                                        <SelectContent>
                                            {load.rows.map((r) => (
                                                <SelectItem key={r.id} value={r.id}>
                                                    {r.name}
                                                </SelectItem>
                                            ))}
                                        </SelectContent>
                                    </Select>
                                </div>
                                <label>
                                    {t('planning.from')}
                                    <br />
                                    <input
                                        className={field}
                                        required
                                        type="date"
                                        value={date}
                                        onChange={(e) => setDate(e.target.value)}
                                    />
                                </label>
                                {(['minutes', 'points', 'cents'] as const).map((k) => (
                                    <label key={`${k}-${selected.id}-${date}-${rate?.[k]}`}>
                                        {t(`planning.${k === 'points' ? 'dailyPoints' : k}`)}
                                        <br />
                                        <input
                                            className={`${field} w-32`}
                                            type="number"
                                            name={k}
                                            required={k !== 'cents'}
                                            min={0}
                                            defaultValue={rate?.[k] ?? ''}
                                        />
                                    </label>
                                ))}
                                <Button disabled={busy}>{t('common.save')}</Button>
                            </form>
                        )}
                        <div className="flex flex-wrap items-center gap-3">
                            <Button disabled={busy || !canLevel} onClick={() => void level()}>
                                {busy ? t('common.loading') : t('planning.level')}
                            </Button>
                            <span className="text-xs">{t('planning.levelHint')}</span>
                        </div>
                        {dependencies.ignored.size > 0 && (
                            <p role="alert">{t('planning.cycles', { n: dependencies.ignored.size })}</p>
                        )}
                        {preview && (
                            <div className="space-y-2 rounded border p-3">
                                {preview.changes.length === 0 && <p>{t('planning.noChange')}</p>}
                                {preview.changes.length > 0 && (
                                    <div className="flex flex-wrap items-center justify-between gap-2 pb-1">
                                        <span className="text-xs font-medium text-[var(--text-secondary)]">
                                            {t('planning.applySelected', { n: preview.changes.length })}
                                        </span>
                                        <Button
                                            type="button"
                                            size="sm"
                                            className="h-7 text-xs"
                                            onClick={() => setLevelCommitOpen(true)}
                                        >
                                            {t('planning.applyScenario')}
                                        </Button>
                                    </div>
                                )}
                                {preview.changes.map((c) => (
                                    <p key={c.task}>
                                        {rows[c.task - 1]?.key}: {c.before?.start} – {c.before?.finish} →{' '}
                                        {c.after?.start} – {c.after?.finish}
                                    </p>
                                ))}
                                {preview.reasons.map((r, i) => (
                                    <p key={`${r.task}-${i}`}>
                                        {t('planning.reason', {
                                            key: rows[r.task - 1]?.key,
                                            other: rows[r.blocked_by - 1]?.key,
                                            priority: r.priority,
                                            date: r.not_before,
                                        })}
                                    </p>
                                ))}
                                {preview.unresolved.length > 0 && (
                                    <p className="text-red-600">
                                        {t('planning.unresolved', { n: preview.unresolved.length })}
                                    </p>
                                )}
                            </div>
                        )}
                        {levelUndo && (
                            <UndoCommitBanner
                                projectId={project.id}
                                undoToken={levelUndo.undoToken}
                                summary={levelUndo.summary}
                                onUndone={() => {
                                    setLevelUndo(null);
                                    router.reload();
                                }}
                            />
                        )}
                        {preview && (
                            <ScheduleCommitDialog
                                open={levelCommitOpen}
                                onOpenChange={setLevelCommitOpen}
                                projectId={project.id}
                                sourceKind="level_resources"
                                changes={preview.changes
                                    .map((c): ProposedScheduleChange | null => {
                                        const task = rows[c.task - 1];
                                        if (!task || !task.edit) return null;
                                        return {
                                            issueId: task.id,
                                            key: task.key,
                                            summary: task.summary,
                                            beforeStart: task.start,
                                            beforeEnd: task.end,
                                            afterStart: c.after?.start?.slice(0, 10) ?? task.start,
                                            afterEnd: c.after?.finish?.slice(0, 10) ?? task.end,
                                        };
                                    })
                                    .filter((x): x is ProposedScheduleChange => x !== null)}
                                onApplied={(res) => {
                                    setLevelUndo({ undoToken: res.undoToken, summary: res.summary });
                                    setPreview(undefined);
                                    router.reload();
                                }}
                            />
                        )}
                    </>
                )}
            </section>
        </ProjectLayout>
    );
}
