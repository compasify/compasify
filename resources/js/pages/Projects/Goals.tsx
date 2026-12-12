import { Head, Link, router, usePage } from '@inertiajs/react';
import { Plus, Search, Target } from 'lucide-react';
import { useMemo, useState } from 'react';
import { toast } from 'sonner';
import { GoalDetailDrawer } from '@/components/goals/GoalDetailDrawer';
import { GoalTree } from '@/components/goals/GoalTree';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Switch } from '@/components/ui/switch';
import { Textarea } from '@/components/ui/textarea';
import { useTranslation } from '@/i18n';
import { ProjectLayout } from '@/layouts/ProjectLayout';
import { buildJsonHeaders } from '@/lib/http';
import type { SharedPageProps } from '@/types/auth';
import type { GoalDto, GoalLevel, GoalsIndexPageProps, GoalStatus } from '@/types/views';
import type { Project } from '@/types/org';

interface ProjectGoalsPageProps extends GoalsIndexPageProps {
    project: Project;
    availableParents?: { id: number; title: string; level: GoalLevel; timeframe: string }[];
}

export default function ProjectGoals({
    project,
    goals,
    projects,
    members,
    linkableTargets,
    timeframes,
    availableParents = [],
    canCreate,
}: ProjectGoalsPageProps) {
    const { t } = useTranslation();
    const currentUserId = usePage<SharedPageProps>().props.auth?.user?.id ?? members[0]?.id ?? 0;

    const [searchQuery, setSearchQuery] = useState('');
    const [timeframeFilter, setTimeframeFilter] = useState('__all__');
    const [statusFilter, setStatusFilter] = useState('__all__');
    const [selectedGoalId, setSelectedGoalId] = useState<number | null>(null);

    const [createOpen, setCreateOpen] = useState(false);
    const [creating, setCreating] = useState(false);
    const [title, setTitle] = useState('');
    const [description, setDescription] = useState('');
    const [timeframe, setTimeframe] = useState(timeframes[0] ?? 'Q1 2027');
    const [level, setLevel] = useState<GoalLevel>('project');
    const [status, setStatus] = useState<GoalStatus>('on_track');
    const [parentGoalId, setParentGoalId] = useState('__none__');
    const [ownerId, setOwnerId] = useState(String(currentUserId));
    const [dueDate, setDueDate] = useState('');
    const [autoCalculate, setAutoCalculate] = useState(true);

    const filteredGoals = useMemo(() => {
        const q = searchQuery.trim().toLowerCase();
        return goals.filter((g) => {
            if (timeframeFilter !== '__all__' && g.timeframe !== timeframeFilter) return false;
            if (statusFilter !== '__all__' && g.status !== statusFilter) return false;
            if (q) {
                const inTitle = g.title.toLowerCase().includes(q);
                const inDesc = (g.description ?? '').toLowerCase().includes(q);
                if (!inTitle && !inDesc) return false;
            }
            return true;
        });
    }, [goals, searchQuery, timeframeFilter, statusFilter]);

    const selectedGoal = useMemo(() => goals.find((g) => g.id === selectedGoalId) ?? null, [goals, selectedGoalId]);

    const parentOptions = useMemo(() => {
        if (availableParents.length > 0) return availableParents;
        return goals.map((g) => ({ id: g.id, title: g.title, level: g.level, timeframe: g.timeframe }));
    }, [availableParents, goals]);

    const handleCreateGoal = async (e: React.FormEvent) => {
        e.preventDefault();
        if (!title.trim() || creating) return;
        setCreating(true);
        try {
            const res = await fetch(`/projects/${project.id}/goals`, {
                method: 'POST',
                credentials: 'same-origin',
                headers: buildJsonHeaders(),
                body: JSON.stringify({
                    title: title.trim(),
                    description: description.trim() || null,
                    timeframe: timeframe.trim() || 'Q1 2027',
                    level,
                    status,
                    parent_goal_id: parentGoalId === '__none__' ? null : Number(parentGoalId),
                    owner_id: ownerId ? Number(ownerId) : undefined,
                    due_date: dueDate || null,
                    auto_calculate: autoCalculate,
                }),
            });
            if (!res.ok) {
                const body = (await res.json().catch(() => null)) as {
                    message?: string;
                    errors?: Record<string, string | string[]>;
                } | null;
                const firstErr = body?.errors ? Object.values(body.errors)[0] : null;
                const msg = Array.isArray(firstErr)
                    ? firstErr[0]
                    : typeof firstErr === 'string'
                      ? firstErr
                      : (body?.message ?? t('errors.serverErrorTitle'));
                toast.error(msg);
                return;
            }
            toast.success(t('views.goals.goalCreated'));
            setCreateOpen(false);
            setTitle('');
            setDescription('');
            setDueDate('');
            router.reload();
        } finally {
            setCreating(false);
        }
    };

    const handleDeleteGoal = async (goal: GoalDto) => {
        const res = await fetch(`/goals/${goal.id}`, {
            method: 'DELETE',
            credentials: 'same-origin',
            headers: buildJsonHeaders(),
        });
        if (!res.ok) {
            toast.error(t('errors.serverErrorTitle'));
            return;
        }
        toast.success(t('views.goals.goalDeleted'));
        if (selectedGoalId === goal.id) {
            setSelectedGoalId(null);
        }
        router.reload();
    };

    return (
        <ProjectLayout project={project} tabs activeTab="goals">
            <Head title={`${project.key} · ${t('views.goals.projectTitle')}`} />

            <div className="space-y-5" data-testid="project-goals-page">
                <div className="flex flex-wrap items-center justify-between gap-3">
                    <div>
                        <h2 className="flex items-center gap-2 text-xl font-bold tracking-tight text-[var(--text-primary)]">
                            <Target className="h-5 w-5 text-[var(--accent-fg)]" />
                            <span>{t('views.goals.projectTitle')}</span>
                        </h2>
                        <p className="mt-0.5 text-sm text-[var(--text-muted)]">{t('views.goals.subtitle')}</p>
                    </div>
                    <div className="flex items-center gap-2">
                        <Button asChild size="sm" variant="outline">
                            <Link href="/goals">{t('views.goals.title')}</Link>
                        </Button>
                        {canCreate && (
                            <Button
                                type="button"
                                size="sm"
                                onClick={() => setCreateOpen(true)}
                                data-testid="project-new-goal-btn"
                                className="gap-1.5"
                            >
                                <Plus className="h-4 w-4" />
                                <span>{t('views.goals.newGoal')}</span>
                            </Button>
                        )}
                    </div>
                </div>

                {/* Filters */}
                <div className="flex flex-wrap items-center gap-2.5 rounded-xl border border-[var(--border-default)] bg-[var(--bg-surface)] p-3">
                    <div className="relative min-w-[200px] flex-1">
                        <Search className="pointer-events-none absolute top-2.5 left-2.5 h-4 w-4 text-[var(--text-muted)]" />
                        <Input
                            value={searchQuery}
                            onChange={(e) => setSearchQuery(e.target.value)}
                            placeholder={t('common.search')}
                            className="h-9 pl-8 text-sm"
                            data-testid="project-goals-search"
                        />
                    </div>

                    <Select value={timeframeFilter} onValueChange={setTimeframeFilter}>
                        <SelectTrigger className="h-9 w-40 text-xs">
                            <SelectValue />
                        </SelectTrigger>
                        <SelectContent>
                            <SelectItem value="__all__">{t('views.goals.allTimeframes')}</SelectItem>
                            {timeframes.map((tf) => (
                                <SelectItem key={tf} value={tf}>
                                    {tf}
                                </SelectItem>
                            ))}
                        </SelectContent>
                    </Select>

                    <Select value={statusFilter} onValueChange={setStatusFilter}>
                        <SelectTrigger className="h-9 w-40 text-xs">
                            <SelectValue />
                        </SelectTrigger>
                        <SelectContent>
                            <SelectItem value="__all__">{t('views.goals.allStatuses')}</SelectItem>
                            <SelectItem value="on_track">{t('views.goals.statusOnTrack')}</SelectItem>
                            <SelectItem value="at_risk">{t('views.goals.statusAtRisk')}</SelectItem>
                            <SelectItem value="behind">{t('views.goals.statusBehind')}</SelectItem>
                            <SelectItem value="completed">{t('views.goals.statusCompleted')}</SelectItem>
                            <SelectItem value="paused">{t('views.goals.statusPaused')}</SelectItem>
                        </SelectContent>
                    </Select>
                </div>

                <GoalTree
                    goals={filteredGoals}
                    selectedGoalId={selectedGoalId}
                    onSelectGoal={(g) => setSelectedGoalId(g.id)}
                    onDeleteGoal={handleDeleteGoal}
                    onCreateClick={canCreate ? () => setCreateOpen(true) : undefined}
                />
            </div>

            <GoalDetailDrawer
                goal={selectedGoal}
                open={selectedGoal !== null}
                onOpenChange={(open) => !open && setSelectedGoalId(null)}
                members={members}
                linkableTargets={linkableTargets}
                availableParents={parentOptions}
                projects={projects}
                onMutated={() => router.reload()}
            />

            <Dialog open={createOpen} onOpenChange={setCreateOpen}>
                <DialogContent
                    className="max-w-lg max-h-[90vh] overflow-y-auto"
                    data-testid="project-create-goal-dialog"
                >
                    <DialogHeader>
                        <DialogTitle>{t('views.goals.newGoal')}</DialogTitle>
                        <DialogDescription>
                            {project.key} · {project.name}
                        </DialogDescription>
                    </DialogHeader>
                    <form onSubmit={(e) => void handleCreateGoal(e)} className="space-y-3.5">
                        <div className="space-y-1">
                            <Label htmlFor="proj-goal-title">{t('views.goals.goalTitle')}</Label>
                            <Input
                                id="proj-goal-title"
                                value={title}
                                onChange={(e) => setTitle(e.target.value)}
                                required
                                maxLength={255}
                                data-testid="project-create-goal-title"
                            />
                        </div>

                        <div className="space-y-1">
                            <Label htmlFor="proj-goal-desc">{t('views.goals.description')}</Label>
                            <Textarea
                                id="proj-goal-desc"
                                value={description}
                                onChange={(e) => setDescription(e.target.value)}
                                rows={3}
                            />
                        </div>

                        <div className="grid grid-cols-1 gap-3 sm:grid-cols-3">
                            <div className="space-y-1">
                                <Label>{t('views.goals.level')}</Label>
                                <Select value={level} onValueChange={(v) => setLevel(v as GoalLevel)}>
                                    <SelectTrigger className="h-9 text-xs">
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        <SelectItem value="project">{t('views.goals.levelProject')}</SelectItem>
                                        <SelectItem value="quarterly">{t('views.goals.levelQuarterly')}</SelectItem>
                                        <SelectItem value="portfolio">{t('views.goals.levelPortfolio')}</SelectItem>
                                        <SelectItem value="organization">
                                            {t('views.goals.levelOrganization')}
                                        </SelectItem>
                                    </SelectContent>
                                </Select>
                            </div>

                            <div className="space-y-1">
                                <Label>{t('views.goals.status')}</Label>
                                <Select value={status} onValueChange={(v) => setStatus(v as GoalStatus)}>
                                    <SelectTrigger className="h-9 text-xs">
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        <SelectItem value="on_track">{t('views.goals.statusOnTrack')}</SelectItem>
                                        <SelectItem value="at_risk">{t('views.goals.statusAtRisk')}</SelectItem>
                                        <SelectItem value="behind">{t('views.goals.statusBehind')}</SelectItem>
                                        <SelectItem value="completed">{t('views.goals.statusCompleted')}</SelectItem>
                                        <SelectItem value="paused">{t('views.goals.statusPaused')}</SelectItem>
                                    </SelectContent>
                                </Select>
                            </div>

                            <div className="space-y-1">
                                <Label htmlFor="proj-goal-timeframe">{t('views.goals.timeframe')}</Label>
                                <Input
                                    id="proj-goal-timeframe"
                                    value={timeframe}
                                    onChange={(e) => setTimeframe(e.target.value)}
                                    maxLength={64}
                                />
                            </div>
                        </div>

                        <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
                            <div className="space-y-1">
                                <Label>{t('views.goals.parentGoal')}</Label>
                                <Select value={parentGoalId} onValueChange={setParentGoalId}>
                                    <SelectTrigger className="h-9 text-xs">
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        <SelectItem value="__none__">{t('views.goals.noParentGoal')}</SelectItem>
                                        {parentOptions.map((g) => (
                                            <SelectItem key={g.id} value={String(g.id)}>
                                                {g.title} ({g.timeframe})
                                            </SelectItem>
                                        ))}
                                    </SelectContent>
                                </Select>
                            </div>

                            <div className="space-y-1">
                                <Label>{t('views.goals.owner')}</Label>
                                <Select value={ownerId} onValueChange={setOwnerId}>
                                    <SelectTrigger className="h-9 text-xs">
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        {members.map((m) => (
                                            <SelectItem key={m.id} value={String(m.id)}>
                                                {m.name}
                                            </SelectItem>
                                        ))}
                                    </SelectContent>
                                </Select>
                            </div>
                        </div>

                        <div className="space-y-1">
                            <Label htmlFor="proj-goal-due">{t('views.goals.dueDate')}</Label>
                            <Input
                                id="proj-goal-due"
                                type="date"
                                value={dueDate}
                                onChange={(e) => setDueDate(e.target.value)}
                            />
                        </div>

                        <div className="flex items-center justify-between gap-3 rounded-lg border border-[var(--border-subtle)] px-3 py-2">
                            <Label htmlFor="proj-goal-autocalc" className="text-xs font-normal cursor-pointer">
                                {t('views.goals.autoCalculate')}
                            </Label>
                            <Switch
                                id="proj-goal-autocalc"
                                checked={autoCalculate}
                                onCheckedChange={setAutoCalculate}
                            />
                        </div>

                        <div className="flex justify-end gap-2 pt-2">
                            <Button type="button" variant="ghost" onClick={() => setCreateOpen(false)}>
                                {t('common.cancel')}
                            </Button>
                            <Button type="submit" disabled={creating} data-testid="project-create-goal-submit">
                                {creating ? t('common.creating') : t('common.create')}
                            </Button>
                        </div>
                    </form>
                </DialogContent>
            </Dialog>
        </ProjectLayout>
    );
}
