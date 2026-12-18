import { Head, Link, router } from '@inertiajs/react';
import {
    ArrowUpRight,
    Building2,
    CheckCircle2,
    DollarSign,
    Grid2x2,
    Lightbulb,
    List,
    MessageSquarePlus,
    Pencil,
    Plus,
    ThumbsUp,
} from 'lucide-react';
import { useCallback, useEffect, useState } from 'react';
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
import { apiRequest } from '@/lib/http';
import type { Project } from '@/types/org';

type IdeaStatus = 'parking_lot' | 'discovery' | 'prioritized' | 'in_delivery' | 'shipped' | 'archived';
type ScoringModel = 'rice' | 'wsjf' | 'ice' | 'custom';
type CustomerTier = 'enterprise' | 'growth' | 'starter' | 'prospect';

interface IdeaDto {
    id: number;
    title: string;
    description: string | null;
    status: IdeaStatus;
    scoring_model: ScoringModel;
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

interface CustomerAccountDto {
    id: number;
    name: string;
    domain: string | null;
    tier: string;
    arr_cents: number;
    currency_code: string;
}

interface CustomerRequestDto {
    id: number;
    customer_account_id: number | null;
    discovery_idea_id: number | null;
    issue_id: number | null;
    requester_name: string | null;
    requester_email: string | null;
    source: string;
    summary: string;
    impact_weight: number;
    notified_at: string | null;
    created_at: string;
}

interface CloseLoopSummary {
    notified_count: number;
    pending_count: number;
}

const NONE_VALUE = '__none__';

export default function ProjectDiscovery({
    project,
    ideas: initialIdeas,
    requests: initialRequests = [],
    accounts: initialAccounts = [],
    canEdit,
}: {
    project: Project;
    ideas: IdeaDto[];
    requests?: CustomerRequestDto[];
    accounts?: CustomerAccountDto[];
    canEdit: boolean;
}) {
    const { t } = useTranslation();
    const [ideas, setIdeas] = useState<IdeaDto[]>(initialIdeas);
    const [requests, setRequests] = useState<CustomerRequestDto[]>(initialRequests);
    const [accounts, setAccounts] = useState<CustomerAccountDto[]>(initialAccounts);
    const [closeLoop, setCloseLoop] = useState<CloseLoopSummary>({ notified_count: 0, pending_count: 0 });
    const [viewMode, setViewMode] = useState<'list' | 'matrix'>('list');
    const [busy, setBusy] = useState(false);
    const [busyIdeaId, setBusyIdeaId] = useState<number | null>(null);

    const [createOpen, setCreateOpen] = useState(false);
    const [title, setTitle] = useState('');
    const [description, setDescription] = useState('');
    const [model, setModel] = useState<'rice' | 'wsjf' | 'ice'>('rice');
    const [reach, setReach] = useState('10');
    const [impact, setImpact] = useState('3');
    const [confidence, setConfidence] = useState('0.8');
    const [effort, setEffort] = useState('2');

    const [editIdea, setEditIdea] = useState<IdeaDto | null>(null);
    const [editTitle, setEditTitle] = useState('');
    const [editDescription, setEditDescription] = useState('');
    const [editStatus, setEditStatus] = useState<IdeaStatus>('discovery');
    const [editModel, setEditModel] = useState<ScoringModel>('rice');
    const [editReach, setEditReach] = useState('1');
    const [editImpact, setEditImpact] = useState('1');
    const [editConfidence, setEditConfidence] = useState('1');
    const [editEffort, setEditEffort] = useState('1');

    const [accountOpen, setAccountOpen] = useState(false);
    const [accountName, setAccountName] = useState('');
    const [accountDomain, setAccountDomain] = useState('');
    const [accountTier, setAccountTier] = useState<CustomerTier>('growth');
    const [accountArrCents, setAccountArrCents] = useState('0');

    const [requestOpen, setRequestOpen] = useState(false);
    const [reqIdeaId, setReqIdeaId] = useState(NONE_VALUE);
    const [reqAccountId, setReqAccountId] = useState(NONE_VALUE);
    const [reqName, setReqName] = useState('');
    const [reqEmail, setReqEmail] = useState('');
    const [reqSummary, setReqSummary] = useState('');
    const [reqWeight, setReqWeight] = useState('1');

    useEffect(() => {
        setIdeas(initialIdeas);
    }, [initialIdeas]);

    useEffect(() => {
        setRequests(initialRequests);
    }, [initialRequests]);

    useEffect(() => {
        setAccounts(initialAccounts);
    }, [initialAccounts]);

    const loadCloseLoop = useCallback(async () => {
        const res = await apiRequest<CloseLoopSummary>(`/projects/${project.id}/discovery/close-loop`, {
            method: 'GET',
            fallbackError: t('errors.serverErrorTitle'),
        });
        if (res.ok && res.data) {
            setCloseLoop({
                notified_count: Number(res.data.notified_count) || 0,
                pending_count: Number(res.data.pending_count) || 0,
            });
        }
    }, [project.id, t]);

    useEffect(() => {
        void loadCloseLoop();
    }, [loadCloseLoop, initialRequests]);

    const statusLabel = (st: string) => {
        switch (st) {
            case 'parking_lot':
                return t('discoveryHub.statusParkingLot');
            case 'prioritized':
                return t('discoveryHub.statusPrioritized');
            case 'in_delivery':
                return t('discoveryHub.statusInDelivery');
            case 'shipped':
                return t('discoveryHub.statusShipped');
            case 'archived':
                return t('discoveryHub.statusArchived');
            default:
                return t('discoveryHub.statusDiscovery');
        }
    };

    const handleCreate = async (e: React.FormEvent) => {
        e.preventDefault();
        if (!title.trim() || busy) return;
        setBusy(true);
        const res = await apiRequest<{ idea: IdeaDto }>(`/projects/${project.id}/discovery`, {
            method: 'POST',
            body: {
                title: title.trim(),
                description: description.trim() || null,
                scoring_model: model,
                reach: Number(reach) || 1,
                impact: Number(impact) || 1,
                confidence: Number(confidence) || 1,
                effort: Number(effort) || 1,
            },
            fallbackError: t('errors.serverErrorTitle'),
        });
        setBusy(false);
        if (!res.ok) {
            toast.error(res.error ?? t('errors.serverErrorTitle'));
            return;
        }
        setCreateOpen(false);
        setTitle('');
        setDescription('');
        router.reload({ only: ['ideas'] });
    };

    const openEditDialog = (idea: IdeaDto) => {
        setEditIdea(idea);
        setEditTitle(idea.title);
        setEditDescription(idea.description ?? '');
        setEditStatus(idea.status);
        setEditModel(idea.scoring_model);
        setEditReach(String(idea.reach));
        setEditImpact(String(idea.impact));
        setEditConfidence(String(idea.confidence));
        setEditEffort(String(idea.effort));
    };

    const handleUpdateIdea = async (e: React.FormEvent) => {
        e.preventDefault();
        if (!editIdea || !editTitle.trim() || busy) return;
        setBusy(true);
        const res = await apiRequest<{ idea: IdeaDto }>(`/projects/${project.id}/discovery/${editIdea.id}`, {
            method: 'PATCH',
            body: {
                title: editTitle.trim(),
                description: editDescription.trim() || null,
                status: editStatus,
                scoring_model: editModel,
                reach: Number(editReach) || 1,
                impact: Number(editImpact) || 1,
                confidence: Number(editConfidence) || 1,
                effort: Number(editEffort) || 1,
            },
            fallbackError: t('errors.serverErrorTitle'),
        });
        setBusy(false);
        if (!res.ok) {
            toast.error(res.error ?? t('errors.serverErrorTitle'));
            return;
        }
        setEditIdea(null);
        toast.success(t('discoveryHub.updatedToast'));
        router.reload({ only: ['ideas'] });
    };

    const handleVote = async (idea: IdeaDto) => {
        if (busyIdeaId !== null) return;
        setBusyIdeaId(idea.id);
        const res = await apiRequest(`/projects/${project.id}/discovery/${idea.id}/vote`, {
            method: 'POST',
            body: {},
            fallbackError: t('errors.serverErrorTitle'),
        });
        setBusyIdeaId(null);
        if (!res.ok) {
            toast.error(res.error ?? t('errors.serverErrorTitle'));
            return;
        }
        setIdeas((prev) =>
            prev.map((row) => (row.id === idea.id ? { ...row, votes_count: row.votes_count + 1 } : row)),
        );
        router.reload({ only: ['ideas'] });
    };

    const handlePromote = async (idea: IdeaDto) => {
        if (busyIdeaId !== null) return;
        setBusyIdeaId(idea.id);
        const res = await apiRequest<{ issue: { id: number; key: string } }>(
            `/projects/${project.id}/discovery/${idea.id}/promote`,
            {
                method: 'POST',
                body: {},
                fallbackError: t('errors.serverErrorTitle'),
            },
        );
        setBusyIdeaId(null);
        if (!res.ok || !res.data?.issue) {
            toast.error(res.error ?? t('errors.serverErrorTitle'));
            return;
        }
        const issue = res.data.issue;
        setIdeas((prev) =>
            prev.map((row) =>
                row.id === idea.id
                    ? {
                          ...row,
                          status: 'in_delivery',
                          promoted_issue_id: issue.id,
                          promoted_issue_key: issue.key,
                          delivery_total: Math.max(row.delivery_total, 1),
                      }
                    : row,
            ),
        );
        toast.success(t('discoveryHub.promotedToast', { key: issue.key }));
        router.reload({ only: ['ideas'] });
    };

    const handleCreateAccount = async (e: React.FormEvent) => {
        e.preventDefault();
        if (!accountName.trim() || busy) return;
        setBusy(true);
        const res = await apiRequest<{ account: CustomerAccountDto }>('/customer-accounts', {
            method: 'POST',
            body: {
                name: accountName.trim(),
                domain: accountDomain.trim() || null,
                tier: accountTier,
                arr_cents: Math.max(0, Number.parseInt(accountArrCents, 10) || 0),
            },
            fallbackError: t('errors.serverErrorTitle'),
        });
        setBusy(false);
        if (!res.ok) {
            toast.error(res.error ?? t('errors.serverErrorTitle'));
            return;
        }
        setAccountOpen(false);
        setAccountName('');
        setAccountDomain('');
        setAccountTier('growth');
        setAccountArrCents('0');
        toast.success(t('discoveryHub.accountAddedToast'));
        router.reload({ only: ['accounts', 'ideas'] });
    };

    const handleCreateRequest = async (e: React.FormEvent) => {
        e.preventDefault();
        if (!reqSummary.trim() || busy) return;
        setBusy(true);
        const res = await apiRequest<{ request: CustomerRequestDto }>(`/projects/${project.id}/discovery/requests`, {
            method: 'POST',
            body: {
                discovery_idea_id: reqIdeaId !== NONE_VALUE ? Number(reqIdeaId) : null,
                customer_account_id: reqAccountId !== NONE_VALUE ? Number(reqAccountId) : null,
                requester_name: reqName.trim() || null,
                requester_email: reqEmail.trim() || null,
                summary: reqSummary.trim(),
                impact_weight: Math.max(1, Number.parseInt(reqWeight, 10) || 1),
            },
            fallbackError: t('errors.serverErrorTitle'),
        });
        setBusy(false);
        if (!res.ok) {
            toast.error(res.error ?? t('errors.serverErrorTitle'));
            return;
        }
        setRequestOpen(false);
        setReqIdeaId(NONE_VALUE);
        setReqAccountId(NONE_VALUE);
        setReqName('');
        setReqEmail('');
        setReqSummary('');
        setReqWeight('1');
        toast.success(t('discoveryHub.requestAddedToast'));
        router.reload({ only: ['requests', 'ideas'] });
        void loadCloseLoop();
    };

    const formatArr = (cents: number, currency = 'USD') =>
        new Intl.NumberFormat('en-US', {
            style: 'currency',
            currency: currency || 'USD',
            maximumFractionDigits: 0,
        }).format(cents / 100);

    const ideaMap = new Map(ideas.map((i) => [i.id, i]));
    const accountMap = new Map(accounts.map((a) => [a.id, a]));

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
            <div className="space-y-6">
                <div className="flex flex-wrap items-center justify-between gap-3">
                    <div>
                        <h1 className="flex items-center gap-2 text-xl font-bold text-[var(--text-primary)]">
                            <Lightbulb className="h-5 w-5 text-amber-500" />
                            <span>{t('discoveryHub.title')}</span>
                        </h1>
                        <p className="text-xs text-[var(--text-muted)]">{t('discoveryHub.subtitle')}</p>
                    </div>
                    <div className="flex flex-wrap items-center gap-2">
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
                        <Button
                            type="button"
                            size="sm"
                            onClick={() => setCreateOpen(true)}
                            data-testid="discovery-new-idea"
                        >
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
                                            className="flex items-center justify-between rounded-md border border-[var(--border-subtle)] bg-[var(--bg-subtle)] px-3 py-2 text-xs"
                                        >
                                            <span className="font-medium text-[var(--text-primary)]">{idea.title}</span>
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
                        {ideas.map((idea) => {
                            const isIdeaBusy = busyIdeaId === idea.id;
                            return (
                                <Card key={idea.id} data-testid={`discovery-idea-${idea.id}`}>
                                    <CardContent className="flex flex-col gap-3 p-4 sm:flex-row sm:items-center sm:justify-between">
                                        <div className="min-w-0 space-y-1.5">
                                            <div className="flex flex-wrap items-center gap-2">
                                                <span className="font-semibold text-sm text-[var(--text-primary)]">
                                                    {idea.title}
                                                </span>
                                                <Badge variant="primary">
                                                    {idea.scoring_model.toUpperCase()} {idea.computed_score}
                                                </Badge>
                                                <Badge variant="outline">{statusLabel(idea.status)}</Badge>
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
                                                <p className="text-xs text-[var(--text-secondary)]">
                                                    {idea.description}
                                                </p>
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
                                                        {t('discoveryHub.deliveryLabel', {
                                                            pct: idea.delivery_percent,
                                                        })}
                                                    </span>
                                                </div>
                                            )}
                                        </div>
                                        <div className="flex shrink-0 flex-wrap items-center gap-2">
                                            <Button
                                                type="button"
                                                size="sm"
                                                variant="outline"
                                                disabled={isIdeaBusy || busy}
                                                onClick={() => void handleVote(idea)}
                                                data-testid={`discovery-vote-${idea.id}`}
                                            >
                                                <ThumbsUp className="h-3.5 w-3.5" />
                                                <span>{idea.votes_count}</span>
                                            </Button>
                                            {canEdit && (
                                                <Button
                                                    type="button"
                                                    size="sm"
                                                    variant="outline"
                                                    disabled={isIdeaBusy || busy}
                                                    onClick={() => openEditDialog(idea)}
                                                    data-testid={`discovery-edit-${idea.id}`}
                                                >
                                                    <Pencil className="h-3.5 w-3.5" />
                                                    <span>{t('discoveryHub.editIdea')}</span>
                                                </Button>
                                            )}
                                            {canEdit && !idea.promoted_issue_id && (
                                                <Button
                                                    type="button"
                                                    size="sm"
                                                    disabled={isIdeaBusy || busy}
                                                    onClick={() => void handlePromote(idea)}
                                                    data-testid={`discovery-promote-${idea.id}`}
                                                >
                                                    <ArrowUpRight className="h-3.5 w-3.5" />
                                                    <span>{t('discoveryHub.promoteButton')}</span>
                                                </Button>
                                            )}
                                        </div>
                                    </CardContent>
                                </Card>
                            );
                        })}
                    </div>
                )}

                <Card>
                    <CardHeader className="flex flex-row flex-wrap items-center justify-between gap-3 pb-3">
                        <div className="space-y-1">
                            <CardTitle className="flex items-center gap-2 text-base">
                                <Building2 className="h-4 w-4 text-[var(--accent-fg)]" />
                                <span>{t('discoveryHub.customerRequestsTitle')}</span>
                            </CardTitle>
                            <div className="flex flex-wrap items-center gap-2 text-xs text-[var(--text-muted)]">
                                <span>{t('discoveryHub.closeLoopTitle')}:</span>
                                <Badge variant="success" className="gap-1">
                                    <CheckCircle2 className="h-3 w-3" />
                                    <span>{t('discoveryHub.notifiedCount', { count: closeLoop.notified_count })}</span>
                                </Badge>
                                <Badge variant="outline">
                                    {t('discoveryHub.pendingCount', { count: closeLoop.pending_count })}
                                </Badge>
                            </div>
                        </div>
                        <div className="flex flex-wrap items-center gap-2">
                            <Button
                                type="button"
                                size="sm"
                                variant="outline"
                                disabled={busy}
                                onClick={() => setAccountOpen(true)}
                                data-testid="discovery-new-account"
                            >
                                <Building2 className="h-3.5 w-3.5" />
                                <span>{t('discoveryHub.newCustomerAccount')}</span>
                            </Button>
                            <Button
                                type="button"
                                size="sm"
                                disabled={busy}
                                onClick={() => setRequestOpen(true)}
                                data-testid="discovery-new-request"
                            >
                                <MessageSquarePlus className="h-3.5 w-3.5" />
                                <span>{t('discoveryHub.addCustomerRequest')}</span>
                            </Button>
                        </div>
                    </CardHeader>
                    <CardContent className="space-y-2.5">
                        {requests.length === 0 ? (
                            <p className="py-6 text-center text-sm text-[var(--text-muted)]">
                                {t('discoveryHub.emptyRequests')}
                            </p>
                        ) : (
                            requests.map((req) => {
                                const linkedIdea = req.discovery_idea_id
                                    ? ideaMap.get(req.discovery_idea_id)
                                    : undefined;
                                const account = req.customer_account_id
                                    ? accountMap.get(req.customer_account_id)
                                    : undefined;
                                return (
                                    <div
                                        key={req.id}
                                        className="flex flex-col gap-2 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-subtle)] p-3 sm:flex-row sm:items-center sm:justify-between"
                                    >
                                        <div className="min-w-0 space-y-1">
                                            <div className="flex flex-wrap items-center gap-2">
                                                <span className="text-sm font-medium text-[var(--text-primary)]">
                                                    {req.summary}
                                                </span>
                                                <Badge variant="outline" className="text-[10px]">
                                                    {t('discoveryHub.impactWeightLabel')}: {req.impact_weight}
                                                </Badge>
                                                {account && (
                                                    <Badge variant="success" className="text-[10px]">
                                                        {account.name} ·{' '}
                                                        {formatArr(account.arr_cents, account.currency_code)}
                                                    </Badge>
                                                )}
                                            </div>
                                            <div className="flex flex-wrap items-center gap-3 text-xs text-[var(--text-muted)]">
                                                {linkedIdea && (
                                                    <span>
                                                        {t('discoveryHub.linkedIdeaLabel')}: {linkedIdea.title}
                                                    </span>
                                                )}
                                                {(req.requester_name || req.requester_email) && (
                                                    <span>
                                                        {[req.requester_name, req.requester_email]
                                                            .filter(Boolean)
                                                            .join(' · ')}
                                                    </span>
                                                )}
                                            </div>
                                        </div>
                                        <Badge variant={req.notified_at ? 'success' : 'outline'}>
                                            {req.notified_at
                                                ? t('discoveryHub.notifiedCount', { count: 1 })
                                                : t('discoveryHub.pendingCount', { count: 1 })}
                                        </Badge>
                                    </div>
                                );
                            })
                        )}
                    </CardContent>
                </Card>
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
                            <Button type="submit" disabled={busy || !title.trim()}>
                                {busy ? t('common.creating') : t('common.create')}
                            </Button>
                        </div>
                    </form>
                </DialogContent>
            </Dialog>

            <Dialog open={editIdea !== null} onOpenChange={(o) => !o && setEditIdea(null)}>
                <DialogContent className="max-w-md">
                    <DialogHeader>
                        <DialogTitle>{t('discoveryHub.editTitle')}</DialogTitle>
                    </DialogHeader>
                    <form onSubmit={(e) => void handleUpdateIdea(e)} className="space-y-3">
                        <div className="space-y-1">
                            <Label>{t('discoveryHub.titleLabel')}</Label>
                            <Input value={editTitle} onChange={(e) => setEditTitle(e.target.value)} required />
                        </div>
                        <div className="space-y-1">
                            <Label>{t('common.description')}</Label>
                            <Textarea
                                rows={2}
                                value={editDescription}
                                onChange={(e) => setEditDescription(e.target.value)}
                            />
                        </div>
                        <div className="grid grid-cols-2 gap-2">
                            <div className="space-y-1">
                                <Label>{t('discoveryHub.statusLabel')}</Label>
                                <Select value={editStatus} onValueChange={(v) => setEditStatus(v as IdeaStatus)}>
                                    <SelectTrigger>
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        <SelectItem value="parking_lot">
                                            {t('discoveryHub.statusParkingLot')}
                                        </SelectItem>
                                        <SelectItem value="discovery">{t('discoveryHub.statusDiscovery')}</SelectItem>
                                        <SelectItem value="prioritized">
                                            {t('discoveryHub.statusPrioritized')}
                                        </SelectItem>
                                        <SelectItem value="in_delivery">
                                            {t('discoveryHub.statusInDelivery')}
                                        </SelectItem>
                                        <SelectItem value="shipped">{t('discoveryHub.statusShipped')}</SelectItem>
                                        <SelectItem value="archived">{t('discoveryHub.statusArchived')}</SelectItem>
                                    </SelectContent>
                                </Select>
                            </div>
                            <div className="space-y-1">
                                <Label>{t('discoveryHub.modelLabel')}</Label>
                                <Select value={editModel} onValueChange={(v) => setEditModel(v as ScoringModel)}>
                                    <SelectTrigger>
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        <SelectItem value="rice">RICE</SelectItem>
                                        <SelectItem value="wsjf">WSJF</SelectItem>
                                        <SelectItem value="ice">ICE</SelectItem>
                                        <SelectItem value="custom">{t('common.custom')}</SelectItem>
                                    </SelectContent>
                                </Select>
                            </div>
                        </div>
                        <div className="grid grid-cols-2 gap-2">
                            <div className="space-y-1">
                                <Label className="text-xs">{t('discoveryHub.reachLabel')}</Label>
                                <Input
                                    type="number"
                                    step="0.1"
                                    value={editReach}
                                    onChange={(e) => setEditReach(e.target.value)}
                                />
                            </div>
                            <div className="space-y-1">
                                <Label className="text-xs">{t('discoveryHub.impactLabel')}</Label>
                                <Input
                                    type="number"
                                    step="0.1"
                                    value={editImpact}
                                    onChange={(e) => setEditImpact(e.target.value)}
                                />
                            </div>
                            <div className="space-y-1">
                                <Label className="text-xs">{t('discoveryHub.confidenceLabel')}</Label>
                                <Input
                                    type="number"
                                    step="0.1"
                                    value={editConfidence}
                                    onChange={(e) => setEditConfidence(e.target.value)}
                                />
                            </div>
                            <div className="space-y-1">
                                <Label className="text-xs">{t('discoveryHub.effortLabel')}</Label>
                                <Input
                                    type="number"
                                    step="0.1"
                                    value={editEffort}
                                    onChange={(e) => setEditEffort(e.target.value)}
                                />
                            </div>
                        </div>
                        <div className="flex justify-end gap-2">
                            <Button type="button" variant="ghost" onClick={() => setEditIdea(null)}>
                                {t('common.cancel')}
                            </Button>
                            <Button type="submit" disabled={busy || !editTitle.trim()}>
                                {busy ? t('common.saving') : t('common.save')}
                            </Button>
                        </div>
                    </form>
                </DialogContent>
            </Dialog>

            <Dialog open={accountOpen} onOpenChange={setAccountOpen}>
                <DialogContent className="max-w-md">
                    <DialogHeader>
                        <DialogTitle>{t('discoveryHub.newCustomerAccount')}</DialogTitle>
                    </DialogHeader>
                    <form onSubmit={(e) => void handleCreateAccount(e)} className="space-y-3">
                        <div className="space-y-1">
                            <Label>{t('crmHub.accountNameLabel')}</Label>
                            <Input value={accountName} onChange={(e) => setAccountName(e.target.value)} required />
                        </div>
                        <div className="space-y-1">
                            <Label>{t('crmHub.accountDomainLabel')}</Label>
                            <Input value={accountDomain} onChange={(e) => setAccountDomain(e.target.value)} />
                        </div>
                        <div className="grid grid-cols-2 gap-2">
                            <div className="space-y-1">
                                <Label>{t('crmHub.accountTierLabel')}</Label>
                                <Select value={accountTier} onValueChange={(v) => setAccountTier(v as CustomerTier)}>
                                    <SelectTrigger>
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        <SelectItem value="enterprise">enterprise</SelectItem>
                                        <SelectItem value="growth">growth</SelectItem>
                                        <SelectItem value="starter">starter</SelectItem>
                                        <SelectItem value="prospect">prospect</SelectItem>
                                    </SelectContent>
                                </Select>
                            </div>
                            <div className="space-y-1">
                                <Label>{t('crmHub.accountArrCentsLabel')}</Label>
                                <Input
                                    type="number"
                                    min={0}
                                    value={accountArrCents}
                                    onChange={(e) => setAccountArrCents(e.target.value)}
                                />
                            </div>
                        </div>
                        <div className="flex justify-end gap-2">
                            <Button type="button" variant="ghost" onClick={() => setAccountOpen(false)}>
                                {t('common.cancel')}
                            </Button>
                            <Button type="submit" disabled={busy || !accountName.trim()}>
                                {busy ? t('common.creating') : t('common.create')}
                            </Button>
                        </div>
                    </form>
                </DialogContent>
            </Dialog>

            <Dialog open={requestOpen} onOpenChange={setRequestOpen}>
                <DialogContent className="max-w-md">
                    <DialogHeader>
                        <DialogTitle>{t('discoveryHub.addCustomerRequest')}</DialogTitle>
                    </DialogHeader>
                    <form onSubmit={(e) => void handleCreateRequest(e)} className="space-y-3">
                        <div className="space-y-1">
                            <Label>{t('discoveryHub.linkedIdeaLabel')}</Label>
                            <Select value={reqIdeaId} onValueChange={setReqIdeaId}>
                                <SelectTrigger>
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    <SelectItem value={NONE_VALUE}>{t('common.none')}</SelectItem>
                                    {ideas.map((idea) => (
                                        <SelectItem key={idea.id} value={String(idea.id)}>
                                            {idea.title}
                                        </SelectItem>
                                    ))}
                                </SelectContent>
                            </Select>
                        </div>
                        <div className="space-y-1">
                            <Label>{t('discoveryHub.customerAccountLabel')}</Label>
                            <Select value={reqAccountId} onValueChange={setReqAccountId}>
                                <SelectTrigger>
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    <SelectItem value={NONE_VALUE}>{t('common.none')}</SelectItem>
                                    {accounts.map((acc) => (
                                        <SelectItem key={acc.id} value={String(acc.id)}>
                                            {acc.name} ({formatArr(acc.arr_cents, acc.currency_code)})
                                        </SelectItem>
                                    ))}
                                </SelectContent>
                            </Select>
                        </div>
                        <div className="space-y-1">
                            <Label>{t('discoveryHub.requestSummaryLabel')}</Label>
                            <Textarea
                                rows={2}
                                value={reqSummary}
                                onChange={(e) => setReqSummary(e.target.value)}
                                required
                            />
                        </div>
                        <div className="grid grid-cols-2 gap-2">
                            <div className="space-y-1">
                                <Label>{t('discoveryHub.requesterNameLabel')}</Label>
                                <Input value={reqName} onChange={(e) => setReqName(e.target.value)} />
                            </div>
                            <div className="space-y-1">
                                <Label>{t('discoveryHub.requesterEmailLabel')}</Label>
                                <Input type="email" value={reqEmail} onChange={(e) => setReqEmail(e.target.value)} />
                            </div>
                        </div>
                        <div className="space-y-1">
                            <Label>{t('discoveryHub.impactWeightLabel')}</Label>
                            <Input
                                type="number"
                                min={1}
                                max={10}
                                value={reqWeight}
                                onChange={(e) => setReqWeight(e.target.value)}
                            />
                        </div>
                        <div className="flex justify-end gap-2">
                            <Button type="button" variant="ghost" onClick={() => setRequestOpen(false)}>
                                {t('common.cancel')}
                            </Button>
                            <Button type="submit" disabled={busy || !reqSummary.trim()}>
                                {busy ? t('common.creating') : t('common.create')}
                            </Button>
                        </div>
                    </form>
                </DialogContent>
            </Dialog>
        </ProjectLayout>
    );
}
