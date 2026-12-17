import { Head, Link } from '@inertiajs/react';
import { ArrowUpRight, DollarSign, Grid2x2, Lightbulb, List, Plus, ThumbsUp } from 'lucide-react';
import { useState } from 'react';
import { toast } from 'sonner';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { Dialog, DialogContent, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Textarea } from '@/components/ui/textarea';
import { useTranslation } from '@/i18n';
import { ProjectLayout } from '@/layouts/ProjectLayout';
import { buildJsonHeaders } from '@/lib/http';
import type { Project } from '@/types/org';

interface IdeaDto {
    id: number;
    title: string;
    description: string | null;
    status: string;
    scoring_model: 'rice' | 'wsjf' | 'ice' | 'custom';
    reach: number;
    impact: number;
    confidence: number;
    effort: number;
    computed_score: number;
    votes_count: number;
    promoted_issue_id: number | null;
    promoted_issue_key: string | null;
    impact_count: number;
    total_linked_arr_cents: number;
    delivery_total: number;
    delivery_done: number;
    delivery_percent: number;
}

export default function ProjectDiscovery({
    project,
    ideas: initialIdeas,
    canEdit,
}: {
    project: Project;
    ideas: IdeaDto[];
    canEdit: boolean;
}) {
    const { t } = useTranslation();
    const [ideas, setIdeas] = useState<IdeaDto[]>(initialIdeas);
    const [viewMode, setViewMode] = useState<'list' | 'matrix'>('list');
    const [createOpen, setCreateOpen] = useState(false);

    const [title, setTitle] = useState('');
    const [description, setDescription] = useState('');
    const [model, setModel] = useState<'rice' | 'wsjf' | 'ice'>('rice');
    const [reach, setReach] = useState('10');
    const [impact, setImpact] = useState('3');
    const [confidence, setConfidence] = useState('0.8');
    const [effort, setEffort] = useState('2');

    const handleCreate = async (e: React.FormEvent) => {
        e.preventDefault();
        if (!title.trim()) return;
        const res = await fetch(`/projects/${project.id}/discovery`, {
            method: 'POST',
            headers: buildJsonHeaders(),
            body: JSON.stringify({
                title: title.trim(),
                description: description.trim() || null,
                scoring_model: model,
                reach: Number(reach) || 1,
                impact: Number(impact) || 1,
                confidence: Number(confidence) || 1,
                effort: Number(effort) || 1,
            }),
        });
        if (res.ok) {
            const data = (await res.json()) as { idea: IdeaDto };
            setIdeas((prev) => [
                {
                    ...data.idea,
                    promoted_issue_key: null,
                    impact_count: 0,
                    total_linked_arr_cents: 0,
                    delivery_total: 0,
                    delivery_done: 0,
                    delivery_percent: 0,
                },
                ...prev,
            ]);
            setCreateOpen(false);
            setTitle('');
            setDescription('');
        }
    };

    const handleVote = async (idea: IdeaDto) => {
        const res = await fetch(`/projects/${project.id}/discovery/${idea.id}/vote`, {
            method: 'POST',
            headers: buildJsonHeaders(),
            body: JSON.stringify({}),
        });
        if (res.ok) {
            setIdeas((prev) =>
                prev.map((row) => (row.id === idea.id ? { ...row, votes_count: row.votes_count + 1 } : row)),
            );
        }
    };

    const handlePromote = async (idea: IdeaDto) => {
        const res = await fetch(`/projects/${project.id}/discovery/${idea.id}/promote`, {
            method: 'POST',
            headers: buildJsonHeaders(),
            body: JSON.stringify({}),
        });
        if (res.ok) {
            const data = (await res.json()) as { issue: { id: number; key: string } };
            setIdeas((prev) =>
                prev.map((row) =>
                    row.id === idea.id
                        ? {
                              ...row,
                              status: 'in_delivery',
                              promoted_issue_id: data.issue.id,
                              promoted_issue_key: data.issue.key,
                              delivery_total: Math.max(row.delivery_total, 1),
                          }
                        : row,
                ),
            );
            toast.success(t('discoveryHub.promotedToast', { key: data.issue.key }));
        }
    };

    const formatArr = (cents: number) =>
        new Intl.NumberFormat('en-US', { style: 'currency', currency: 'USD', maximumFractionDigits: 0 }).format(
            cents / 100,
        );

    const quadrants = [
        {
            key: 'qw',
            label: t('discoveryHub.matrixHighImpactLowEffort'),
            items: ideas.filter((i) => i.impact >= 2.5 && i.effort <= 3),
        },
        {
            key: 'bb',
            label: t('discoveryHub.matrixHighImpactHighEffort'),
            items: ideas.filter((i) => i.impact >= 2.5 && i.effort > 3),
        },
        {
            key: 'fi',
            label: t('discoveryHub.matrixLowImpactLowEffort'),
            items: ideas.filter((i) => i.impact < 2.5 && i.effort <= 3),
        },
        {
            key: 'rc',
            label: t('discoveryHub.matrixLowImpactHighEffort'),
            items: ideas.filter((i) => i.impact < 2.5 && i.effort > 3),
        },
    ];

    return (
        <ProjectLayout project={project} tabs activeTab="discovery">
            <Head title={`${project.key} · ${t('discoveryHub.title')}`} />
            <div className="space-y-5">
                <div className="flex flex-wrap items-center justify-between gap-3">
                    <div>
                        <h1 className="flex items-center gap-2 text-xl font-bold">
                            <Lightbulb className="h-5 w-5 text-amber-500" />
                            <span>{t('discoveryHub.title')}</span>
                        </h1>
                        <p className="text-xs text-[var(--text-muted)]">{t('discoveryHub.subtitle')}</p>
                    </div>
                    <div className="flex items-center gap-2">
                        <Button
                            type="button"
                            size="sm"
                            variant={viewMode === 'list' ? 'default' : 'outline'}
                            onClick={() => setViewMode('list')}
                        >
                            <List className="h-3.5 w-3.5" />
                            <span>{t('discoveryHub.viewList')}</span>
                        </Button>
                        <Button
                            type="button"
                            size="sm"
                            variant={viewMode === 'matrix' ? 'default' : 'outline'}
                            onClick={() => setViewMode('matrix')}
                        >
                            <Grid2x2 className="h-3.5 w-3.5" />
                            <span>{t('discoveryHub.viewMatrix')}</span>
                        </Button>
                        <Button type="button" size="sm" onClick={() => setCreateOpen(true)}>
                            <Plus className="h-4 w-4" />
                            <span>{t('discoveryHub.newIdea')}</span>
                        </Button>
                    </div>
                </div>

                {ideas.length === 0 ? (
                    <Card>
                        <CardContent className="py-10 text-center text-sm text-[var(--text-muted)]">
                            {t('discoveryHub.empty')}
                        </CardContent>
                    </Card>
                ) : viewMode === 'matrix' ? (
                    <div className="grid gap-4 md:grid-cols-2">
                        {quadrants.map((q) => (
                            <Card key={q.key}>
                                <CardHeader className="pb-2">
                                    <CardTitle className="text-xs font-semibold uppercase tracking-wide text-[var(--text-muted)]">
                                        {q.label}
                                    </CardTitle>
                                </CardHeader>
                                <CardContent className="space-y-2">
                                    {q.items.map((idea) => (
                                        <div
                                            key={idea.id}
                                            className="flex items-center justify-between rounded-md border border-[var(--border-subtle)] px-3 py-2 text-xs"
                                        >
                                            <span className="font-medium">{idea.title}</span>
                                            <Badge variant="primary">
                                                {t('discoveryHub.scoreLabel')}: {idea.computed_score}
                                            </Badge>
                                        </div>
                                    ))}
                                </CardContent>
                            </Card>
                        ))}
                    </div>
                ) : (
                    <div className="space-y-3">
                        {ideas.map((idea) => (
                            <Card key={idea.id}>
                                <CardContent className="flex flex-col gap-3 p-4 sm:flex-row sm:items-center sm:justify-between">
                                    <div className="min-w-0 space-y-1.5">
                                        <div className="flex flex-wrap items-center gap-2">
                                            <span className="font-semibold text-sm">{idea.title}</span>
                                            <Badge variant="primary">
                                                {idea.scoring_model.toUpperCase()} {idea.computed_score}
                                            </Badge>
                                            <Badge variant="outline">{idea.status}</Badge>
                                            {idea.total_linked_arr_cents > 0 && (
                                                <Badge variant="success" className="gap-0.5">
                                                    <DollarSign className="h-3 w-3" />
                                                    <span>{formatArr(idea.total_linked_arr_cents)}</span>
                                                </Badge>
                                            )}
                                            {idea.impact_count > 0 && (
                                                <span className="text-xs text-[var(--text-muted)]">
                                                    {t('discoveryHub.requestsCount', { count: idea.impact_count })}
                                                </span>
                                            )}
                                        </div>
                                        {idea.description && (
                                            <p className="text-xs text-[var(--text-secondary)]">{idea.description}</p>
                                        )}
                                        {idea.promoted_issue_key && (
                                            <div className="flex items-center gap-3 text-xs">
                                                <Link
                                                    href={`/browse/${idea.promoted_issue_key}`}
                                                    className="font-mono text-[var(--accent-fg)] hover:underline"
                                                >
                                                    {idea.promoted_issue_key}
                                                </Link>
                                                <span className="text-[var(--text-muted)]">
                                                    {t('discoveryHub.deliveryLabel', { pct: idea.delivery_percent })}
                                                </span>
                                            </div>
                                        )}
                                    </div>
                                    <div className="flex shrink-0 items-center gap-2">
                                        <Button
                                            type="button"
                                            size="sm"
                                            variant="outline"
                                            onClick={() => void handleVote(idea)}
                                        >
                                            <ThumbsUp className="h-3.5 w-3.5" />
                                            <span>{idea.votes_count}</span>
                                        </Button>
                                        {canEdit && !idea.promoted_issue_id && (
                                            <Button type="button" size="sm" onClick={() => void handlePromote(idea)}>
                                                <ArrowUpRight className="h-3.5 w-3.5" />
                                                <span>{t('discoveryHub.promoteButton')}</span>
                                            </Button>
                                        )}
                                    </div>
                                </CardContent>
                            </Card>
                        ))}
                    </div>
                )}
            </div>

            <Dialog open={createOpen} onOpenChange={setCreateOpen}>
                <DialogContent className="max-w-md">
                    <DialogHeader>
                        <DialogTitle>{t('discoveryHub.createTitle')}</DialogTitle>
                    </DialogHeader>
                    <form onSubmit={(e) => void handleCreate(e)} className="space-y-3">
                        <div className="space-y-1">
                            <Label>{t('discoveryHub.titleLabel')}</Label>
                            <Input value={title} onChange={(e) => setTitle(e.target.value)} required />
                        </div>
                        <div className="space-y-1">
                            <Label>{t('common.description')}</Label>
                            <Textarea rows={2} value={description} onChange={(e) => setDescription(e.target.value)} />
                        </div>
                        <div className="space-y-1">
                            <Label>{t('discoveryHub.modelLabel')}</Label>
                            <Select value={model} onValueChange={(v) => setModel(v as 'rice' | 'wsjf' | 'ice')}>
                                <SelectTrigger>
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    <SelectItem value="rice">RICE</SelectItem>
                                    <SelectItem value="wsjf">WSJF</SelectItem>
                                    <SelectItem value="ice">ICE</SelectItem>
                                </SelectContent>
                            </Select>
                        </div>
                        <div className="grid grid-cols-2 gap-2">
                            <div className="space-y-1">
                                <Label className="text-xs">{t('discoveryHub.reachLabel')}</Label>
                                <Input
                                    type="number"
                                    step="0.1"
                                    value={reach}
                                    onChange={(e) => setReach(e.target.value)}
                                />
                            </div>
                            <div className="space-y-1">
                                <Label className="text-xs">{t('discoveryHub.impactLabel')}</Label>
                                <Input
                                    type="number"
                                    step="0.1"
                                    value={impact}
                                    onChange={(e) => setImpact(e.target.value)}
                                />
                            </div>
                            <div className="space-y-1">
                                <Label className="text-xs">{t('discoveryHub.confidenceLabel')}</Label>
                                <Input
                                    type="number"
                                    step="0.1"
                                    value={confidence}
                                    onChange={(e) => setConfidence(e.target.value)}
                                />
                            </div>
                            <div className="space-y-1">
                                <Label className="text-xs">{t('discoveryHub.effortLabel')}</Label>
                                <Input
                                    type="number"
                                    step="0.1"
                                    value={effort}
                                    onChange={(e) => setEffort(e.target.value)}
                                />
                            </div>
                        </div>
                        <div className="flex justify-end gap-2">
                            <Button type="button" variant="ghost" onClick={() => setCreateOpen(false)}>
                                {t('common.cancel')}
                            </Button>
                            <Button type="submit">{t('common.create')}</Button>
                        </div>
                    </form>
                </DialogContent>
            </Dialog>
        </ProjectLayout>
    );
}
