import { Head, Link, router } from '@inertiajs/react';
import { ArrowLeft, ChevronRight, Plus } from 'lucide-react';
import { useState } from 'react';
import { toast } from 'sonner';
import { GoalDetailPanel } from '@/components/goals/GoalDetailDrawer';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Textarea } from '@/components/ui/textarea';
import { useTranslation } from '@/i18n';
import { AppShell } from '@/layouts/AppShell';
import { buildJsonHeaders } from '@/lib/http';
import type { GoalLevel, GoalShowPageProps } from '@/types/views';

export default function GoalShow({
    goal,
    ancestors,
    childGoals,
    availableParents,
    members,
    linkableTargets,
}: GoalShowPageProps) {
    const { t } = useTranslation();
    const [childDialogOpen, setChildDialogOpen] = useState(false);
    const [childTitle, setChildTitle] = useState('');
    const [childDesc, setChildDesc] = useState('');
    const [childLevel, setChildLevel] = useState<GoalLevel>(goal.level === 'organization' ? 'quarterly' : 'project');
    const [creatingChild, setCreatingChild] = useState(false);

    const handleCreateChild = async (e: React.FormEvent) => {
        e.preventDefault();
        if (!childTitle.trim() || creatingChild) return;
        setCreatingChild(true);
        try {
            const res = await fetch('/goals', {
                method: 'POST',
                credentials: 'same-origin',
                headers: buildJsonHeaders(),
                body: JSON.stringify({
                    title: childTitle.trim(),
                    description: childDesc.trim() || null,
                    timeframe: goal.timeframe,
                    level: childLevel,
                    parent_goal_id: goal.id,
                    project_id: goal.project_id,
                    auto_calculate: true,
                }),
            });
            if (!res.ok) {
                toast.error(t('errors.serverErrorTitle'));
                return;
            }
            toast.success(t('views.goals.goalCreated'));
            setChildDialogOpen(false);
            setChildTitle('');
            setChildDesc('');
            router.reload();
        } finally {
            setCreatingChild(false);
        }
    };

    return (
        <AppShell>
            <Head title={`${goal.title} · ${t('views.goals.title')}`} />

            <div className="space-y-5" data-testid="goal-show-page">
                <div className="flex flex-wrap items-center justify-between gap-2">
                    <nav className="flex flex-wrap items-center gap-1.5 text-xs text-[var(--text-muted)]">
                        <Link
                            href="/goals"
                            className="inline-flex items-center gap-1 font-medium hover:text-[var(--text-primary)] hover:underline"
                        >
                            <ArrowLeft className="h-3.5 w-3.5" />
                            <span>{t('views.goals.title')}</span>
                        </Link>
                        {ancestors.map((a) => (
                            <span key={a.id} className="inline-flex items-center gap-1.5">
                                <ChevronRight className="h-3.5 w-3.5" />
                                <Link
                                    href={`/goals/${a.id}`}
                                    className="hover:text-[var(--text-primary)] hover:underline"
                                >
                                    {a.title}
                                </Link>
                            </span>
                        ))}
                        <ChevronRight className="h-3.5 w-3.5" />
                        <span className="font-medium text-[var(--text-primary)]">{goal.title}</span>
                    </nav>

                    <Button
                        type="button"
                        size="sm"
                        variant="outline"
                        onClick={() => setChildDialogOpen(true)}
                        data-testid="add-child-goal-btn"
                        className="h-8 gap-1.5 text-xs"
                    >
                        <Plus className="h-3.5 w-3.5" />
                        <span>{t('views.goals.newGoal')}</span>
                    </Button>
                </div>

                <GoalDetailPanel
                    goal={goal}
                    members={members}
                    linkableTargets={linkableTargets}
                    availableParents={availableParents}
                    childGoals={childGoals}
                    onMutated={() => router.reload()}
                    onDeleted={() => router.visit(goal.project_id ? `/projects/${goal.project_id}/goals` : '/goals')}
                />
            </div>

            <Dialog open={childDialogOpen} onOpenChange={setChildDialogOpen}>
                <DialogContent className="max-w-md" data-testid="create-child-goal-dialog">
                    <DialogHeader>
                        <DialogTitle>{t('views.goals.newGoal')}</DialogTitle>
                        <DialogDescription>
                            {t('views.goals.parentGoal')}: {goal.title}
                        </DialogDescription>
                    </DialogHeader>
                    <form onSubmit={(e) => void handleCreateChild(e)} className="space-y-3.5">
                        <div className="space-y-1">
                            <Label htmlFor="child-goal-title">{t('views.goals.goalTitle')}</Label>
                            <Input
                                id="child-goal-title"
                                value={childTitle}
                                onChange={(e) => setChildTitle(e.target.value)}
                                required
                                maxLength={255}
                            />
                        </div>
                        <div className="space-y-1">
                            <Label htmlFor="child-goal-desc">{t('views.goals.description')}</Label>
                            <Textarea
                                id="child-goal-desc"
                                value={childDesc}
                                onChange={(e) => setChildDesc(e.target.value)}
                                rows={2}
                            />
                        </div>
                        <div className="space-y-1">
                            <Label>{t('views.goals.level')}</Label>
                            <Select value={childLevel} onValueChange={(v) => setChildLevel(v as GoalLevel)}>
                                <SelectTrigger className="h-9 text-xs">
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    <SelectItem value="project">{t('views.goals.levelProject')}</SelectItem>
                                    <SelectItem value="quarterly">{t('views.goals.levelQuarterly')}</SelectItem>
                                    <SelectItem value="portfolio">{t('views.goals.levelPortfolio')}</SelectItem>
                                    <SelectItem value="organization">{t('views.goals.levelOrganization')}</SelectItem>
                                </SelectContent>
                            </Select>
                        </div>
                        <div className="flex justify-end gap-2 pt-2">
                            <Button type="button" variant="ghost" onClick={() => setChildDialogOpen(false)}>
                                {t('common.cancel')}
                            </Button>
                            <Button type="submit" disabled={creatingChild}>
                                {creatingChild ? t('common.creating') : t('common.create')}
                            </Button>
                        </div>
                    </form>
                </DialogContent>
            </Dialog>
        </AppShell>
    );
}
