import { Head, Link, router } from '@inertiajs/react';
import {
    AlarmClock,
    Check,
    ExternalLink,
    GitMerge,
    MoreHorizontal,
    Plus,
    Route,
    Search,
    Trash2,
    X,
    XCircle,
} from 'lucide-react';
import { useEffect, useState } from 'react';
import { toast } from 'sonner';
import { EmptyState } from '@/components/empty/EmptyState';
import {
    AlertDialog,
    AlertDialogAction,
    AlertDialogCancel,
    AlertDialogContent,
    AlertDialogDescription,
    AlertDialogFooter,
    AlertDialogHeader,
    AlertDialogTitle,
} from '@/components/ui/alert-dialog';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';
import { Checkbox } from '@/components/ui/checkbox';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Textarea } from '@/components/ui/textarea';
import { useTranslation } from '@/i18n';
import { ProjectLayout } from '@/layouts/ProjectLayout';
import { apiRequest } from '@/lib/http';
import { cn, stripDiacritics } from '@/lib/utils';
import type { Project } from '@/types/org';

interface DuplicateSuggestion {
    id: number;
    key: string;
    summary: string;
    overlap_score: number;
}

interface InboxItemDto {
    id: number;
    key: string;
    summary: string;
    description_text: string | null;
    intake_status: 'pending' | 'snoozed' | 'accepted' | 'declined' | 'merged';
    intake_source: string | null;
    snoozed_until: string | null;
    declined_reason: string | null;
    merged_into_issue_id: number | null;
    priority_id: number | null;
    created_at: string;
    duplicate_suggestions: DuplicateSuggestion[];
}

interface TriageRuleDto {
    id: number;
    name: string;
    match_keywords: string[];
    match_source: string | null;
    auto_accept: boolean;
}

interface ActiveTargetDto {
    id: number;
    key: string;
    summary: string;
}

interface PriorityOption {
    id: number;
    name: string;
}

interface SprintOption {
    id: number;
    name: string;
}

const INBOX_TABS = ['pending', 'snoozed', 'accepted', 'declined', 'merged'] as const;
type InboxTab = (typeof INBOX_TABS)[number];

const NONE_VALUE = '__none__';

const fold = (value: string) => stripDiacritics(value).toLowerCase();

export default function ProjectInbox({
    project,
    items: initialItems,
    triageRules: initialRules,
    activeTargets,
    priorities = [],
    sprints = [],
    canCreate = false,
    canTriage,
    canAdminister = false,
}: {
    project: Project;
    items: InboxItemDto[];
    triageRules: TriageRuleDto[];
    activeTargets: ActiveTargetDto[];
    priorities?: PriorityOption[];
    sprints?: SprintOption[];
    canCreate?: boolean;
    canTriage: boolean;
    canAdminister?: boolean;
}) {
    const { t } = useTranslation();
    const [items, setItems] = useState<InboxItemDto[]>(initialItems);
    const [rules, setRules] = useState<TriageRuleDto[]>(initialRules);
    const [tab, setTab] = useState<InboxTab>('pending');
    const [query, setQuery] = useState('');
    const [busy, setBusy] = useState(false);

    useEffect(() => {
        setItems(initialItems);
    }, [initialItems]);

    useEffect(() => {
        setRules(initialRules);
    }, [initialRules]);

    const [ingestOpen, setIngestOpen] = useState(false);
    const [ingestSummary, setIngestSummary] = useState('');
    const [ingestDescription, setIngestDescription] = useState('');
    const [ingestSource, setIngestSource] = useState('manual');
    const [ingestPriorityId, setIngestPriorityId] = useState(NONE_VALUE);

    const [acceptItem, setAcceptItem] = useState<InboxItemDto | null>(null);
    const [acceptPriorityId, setAcceptPriorityId] = useState(NONE_VALUE);
    const [acceptSprintId, setAcceptSprintId] = useState(NONE_VALUE);

    const [mergeItem, setMergeItem] = useState<InboxItemDto | null>(null);
    const [mergeTargetId, setMergeTargetId] = useState<string>('');
    const [snoozeItem, setSnoozeItem] = useState<InboxItemDto | null>(null);
    const [snoozeHours, setSnoozeHours] = useState<string>('24');
    const [declineItem, setDeclineItem] = useState<InboxItemDto | null>(null);
    const [declineReason, setDeclineReason] = useState<string>('');

    const [rulesOpen, setRulesOpen] = useState(false);
    const [ruleName, setRuleName] = useState('');
    const [ruleKeywords, setRuleKeywords] = useState('');
    const [ruleSource, setRuleSource] = useState('');
    const [ruleAutoAccept, setRuleAutoAccept] = useState(false);
    const [deleteRuleTarget, setDeleteRuleTarget] = useState<TriageRuleDto | null>(null);

    const needle = fold(query.trim());
    const matchingItems = needle
        ? items.filter((i) => fold(`${i.key} ${i.summary} ${i.description_text ?? ''}`).includes(needle))
        : items;
    const visibleItems = matchingItems.filter((i) => i.intake_status === tab);

    const handleIngest = async (e: React.FormEvent) => {
        e.preventDefault();
        if (!ingestSummary.trim() || busy) return;
        setBusy(true);
        const res = await apiRequest<{ issue: InboxItemDto; auto_accepted: boolean }>(`/projects/${project.id}/inbox`, {
            method: 'POST',
            body: {
                summary: ingestSummary.trim(),
                description: ingestDescription.trim() || null,
                intake_source: ingestSource.trim() || 'manual',
                priority_id: ingestPriorityId !== NONE_VALUE ? Number(ingestPriorityId) : null,
            },
            fallbackError: t('errors.serverErrorTitle'),
        });
        setBusy(false);
        if (!res.ok) {
            toast.error(res.error ?? t('errors.serverErrorTitle'));
            return;
        }
        setIngestOpen(false);
        setIngestSummary('');
        setIngestDescription('');
        setIngestSource('manual');
        setIngestPriorityId(NONE_VALUE);
        toast.success(t('projectInbox.ingestedToast'));
        router.reload({ only: ['items', 'activeTargets'] });
    };

    const openAcceptDialog = (item: InboxItemDto) => {
        setAcceptItem(item);
        setAcceptPriorityId(item.priority_id ? String(item.priority_id) : NONE_VALUE);
        setAcceptSprintId(NONE_VALUE);
    };

    const handleAccept = async () => {
        if (!acceptItem || busy) return;
        setBusy(true);
        const res = await apiRequest(`/projects/${project.id}/inbox/${acceptItem.id}/accept`, {
            method: 'POST',
            body: {
                priority_id: acceptPriorityId !== NONE_VALUE ? Number(acceptPriorityId) : null,
                sprint_id: acceptSprintId !== NONE_VALUE ? Number(acceptSprintId) : null,
            },
            fallbackError: t('errors.serverErrorTitle'),
        });
        setBusy(false);
        if (!res.ok) {
            toast.error(res.error ?? t('errors.serverErrorTitle'));
            return;
        }
        setItems((prev) => prev.map((row) => (row.id === acceptItem.id ? { ...row, intake_status: 'accepted' } : row)));
        setAcceptItem(null);
        toast.success(t('projectInbox.acceptedToast'));
        router.reload({ only: ['items', 'activeTargets'] });
    };

    const handleMerge = async () => {
        if (!mergeItem || !mergeTargetId || busy) return;
        setBusy(true);
        const res = await apiRequest(`/projects/${project.id}/inbox/${mergeItem.id}/merge`, {
            method: 'POST',
            body: { target_issue_id: Number(mergeTargetId) },
            fallbackError: t('errors.serverErrorTitle'),
        });
        setBusy(false);
        if (!res.ok) {
            toast.error(res.error ?? t('errors.serverErrorTitle'));
            return;
        }
        setItems((prev) =>
            prev.map((row) =>
                row.id === mergeItem.id
                    ? { ...row, intake_status: 'merged', merged_into_issue_id: Number(mergeTargetId) }
                    : row,
            ),
        );
        setMergeItem(null);
        setMergeTargetId('');
        toast.success(t('projectInbox.mergedToast'));
        router.reload({ only: ['items'] });
    };

    const handleSnooze = async () => {
        if (!snoozeItem || busy) return;
        setBusy(true);
        const res = await apiRequest(`/projects/${project.id}/inbox/${snoozeItem.id}/snooze`, {
            method: 'POST',
            body: { hours: Number.parseInt(snoozeHours, 10) || 24 },
            fallbackError: t('errors.serverErrorTitle'),
        });
        setBusy(false);
        if (!res.ok) {
            toast.error(res.error ?? t('errors.serverErrorTitle'));
            return;
        }
        setItems((prev) => prev.map((row) => (row.id === snoozeItem.id ? { ...row, intake_status: 'snoozed' } : row)));
        setSnoozeItem(null);
        toast.success(t('projectInbox.snoozedToast'));
        router.reload({ only: ['items'] });
    };

    const handleDecline = async () => {
        if (!declineItem || busy) return;
        setBusy(true);
        const reasonValue = declineReason.trim() || null;
        const res = await apiRequest(`/projects/${project.id}/inbox/${declineItem.id}/decline`, {
            method: 'POST',
            body: { reason: reasonValue },
            fallbackError: t('errors.serverErrorTitle'),
        });
        setBusy(false);
        if (!res.ok) {
            toast.error(res.error ?? t('errors.serverErrorTitle'));
            return;
        }
        setItems((prev) =>
            prev.map((row) =>
                row.id === declineItem.id ? { ...row, intake_status: 'declined', declined_reason: reasonValue } : row,
            ),
        );
        setDeclineItem(null);
        setDeclineReason('');
        toast.success(t('projectInbox.declinedToast'));
        router.reload({ only: ['items'] });
    };

    const handleUnsnoozeDue = async () => {
        if (busy) return;
        setBusy(true);
        const res = await apiRequest(`/projects/${project.id}/inbox/unsnooze-due`, {
            method: 'POST',
            body: {},
            fallbackError: t('errors.serverErrorTitle'),
        });
        setBusy(false);
        if (!res.ok) {
            toast.error(res.error ?? t('errors.serverErrorTitle'));
            return;
        }
        router.reload({ only: ['items'] });
    };

    const handleAddRule = async (e: React.FormEvent) => {
        e.preventDefault();
        if (!ruleName.trim() || busy) return;
        const keywords = ruleKeywords
            .split(',')
            .map((k) => k.trim())
            .filter(Boolean);
        setBusy(true);
        const res = await apiRequest<{ rule: TriageRuleDto }>(`/projects/${project.id}/inbox/rules`, {
            method: 'POST',
            body: {
                name: ruleName.trim(),
                match_keywords: keywords,
                match_source: ruleSource.trim() || null,
                auto_accept: ruleAutoAccept,
            },
            fallbackError: t('errors.serverErrorTitle'),
        });
        setBusy(false);
        if (!res.ok || !res.data?.rule) {
            toast.error(res.error ?? t('errors.serverErrorTitle'));
            return;
        }
        setRules((prev) => [...prev, res.data!.rule]);
        setRuleName('');
        setRuleKeywords('');
        setRuleSource('');
        setRuleAutoAccept(false);
        toast.success(t('projectInbox.ruleAddedToast'));
        router.reload({ only: ['triageRules'] });
    };

    const confirmDeleteRule = async () => {
        if (!deleteRuleTarget || busy) return;
        setBusy(true);
        const res = await apiRequest(`/projects/${project.id}/inbox/rules/${deleteRuleTarget.id}`, {
            method: 'DELETE',
            fallbackError: t('errors.serverErrorTitle'),
        });
        setBusy(false);
        if (!res.ok) {
            toast.error(res.error ?? t('errors.serverErrorTitle'));
            return;
        }
        const removedId = deleteRuleTarget.id;
        setRules((prev) => prev.filter((r) => r.id !== removedId));
        setDeleteRuleTarget(null);
        toast.success(t('projectInbox.ruleDeletedToast'));
        router.reload({ only: ['triageRules'] });
    };

    const tabLabelKey = (statusKey: InboxTab) => {
        switch (statusKey) {
            case 'pending':
                return 'projectInbox.tabPending' as const;
            case 'snoozed':
                return 'projectInbox.tabSnoozed' as const;
            case 'accepted':
                return 'projectInbox.tabAccepted' as const;
            case 'declined':
                return 'projectInbox.tabDeclined' as const;
            case 'merged':
                return 'projectInbox.tabMerged' as const;
        }
    };

    return (
        <ProjectLayout project={project} tabs activeTab="inbox">
            <Head title={`${project.key} · ${t('projectInbox.title')}`} />
            <div className="space-y-4">
                <div className="flex flex-wrap items-center gap-2 empty:hidden" data-testid="inbox-toolbar">
                    {items.length > 0 && (
                        <>
                            <div className="relative w-60 max-w-full max-sm:w-full">
                                <Search className="pointer-events-none absolute top-1/2 left-2.5 h-3.5 w-3.5 -translate-y-1/2 text-[var(--text-muted)]" />
                                <Input
                                    value={query}
                                    onChange={(e) => setQuery(e.target.value)}
                                    placeholder={t('common.searchInput')}
                                    aria-label={t('common.search')}
                                    className="h-8 pr-7 pl-7 text-[13px]"
                                    data-testid="inbox-search"
                                />
                                {query && (
                                    <button
                                        type="button"
                                        aria-label={t('projectMemory.clearSearch')}
                                        onClick={() => setQuery('')}
                                        className="absolute top-1/2 right-1.5 flex h-5 w-5 -translate-y-1/2 cursor-pointer items-center justify-center rounded text-[var(--text-muted)] hover:bg-[var(--bg-hover)] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)]"
                                    >
                                        <X className="h-3 w-3" />
                                    </button>
                                )}
                            </div>
                            <div className="order-last w-full xl:order-none xl:w-auto">
                                <div
                                    role="group"
                                    aria-label={t('projectInbox.title')}
                                    className="inline-flex max-w-full flex-wrap items-center gap-0.5 rounded-md border border-[var(--border-default)] bg-[var(--bg-subtle)] p-0.5"
                                >
                                    {INBOX_TABS.map((statusKey) => {
                                        const active = tab === statusKey;
                                        return (
                                            <button
                                                key={statusKey}
                                                type="button"
                                                aria-pressed={active}
                                                onClick={() => setTab(statusKey)}
                                                data-testid={`inbox-tab-${statusKey}`}
                                                className={cn(
                                                    'inline-flex h-7 cursor-pointer items-center gap-1.5 rounded-[5px] px-2.5 text-xs font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)]',
                                                    active
                                                        ? 'bg-[var(--bg-elevated)] text-[var(--text-primary)] shadow-2xs'
                                                        : 'text-[var(--text-secondary)] hover:text-[var(--text-primary)]',
                                                )}
                                            >
                                                <span>{t(tabLabelKey(statusKey))}</span>
                                                <span
                                                    className={cn(
                                                        'rounded px-1.5 py-0.5 text-[10px] leading-none font-semibold tabular-nums',
                                                        active
                                                            ? 'bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                                            : 'bg-[var(--bg-canvas)]/70 text-[var(--text-muted)]',
                                                    )}
                                                >
                                                    {matchingItems.filter((i) => i.intake_status === statusKey).length}
                                                </span>
                                            </button>
                                        );
                                    })}
                                </div>
                            </div>
                        </>
                    )}
                    {(canCreate || canTriage || canAdminister) && (
                        <div className="ml-auto flex items-center gap-2">
                            {canCreate && (
                                <Button
                                    type="button"
                                    size="sm"
                                    disabled={busy}
                                    onClick={() => setIngestOpen(true)}
                                    data-testid="inbox-ingest-open"
                                >
                                    <Plus className="h-3.5 w-3.5" />
                                    <span>{t('projectInbox.ingestButton')}</span>
                                </Button>
                            )}
                            {(canTriage || canAdminister) && (
                                <DropdownMenu modal={false}>
                                    <DropdownMenuTrigger asChild>
                                        <Button
                                            type="button"
                                            size="icon"
                                            variant="outline"
                                            className="h-8 w-8"
                                            aria-label={t('common.moreOptions')}
                                            data-testid="inbox-more"
                                        >
                                            <MoreHorizontal className="h-4 w-4" />
                                        </Button>
                                    </DropdownMenuTrigger>
                                    <DropdownMenuContent align="end">
                                        {canAdminister && (
                                            <DropdownMenuItem onSelect={() => setRulesOpen(true)}>
                                                <Route className="h-4 w-4" />
                                                {t('projectInbox.rulesTitle')}
                                            </DropdownMenuItem>
                                        )}
                                        {canTriage && (
                                            <DropdownMenuItem disabled={busy} onSelect={() => void handleUnsnoozeDue()}>
                                                <AlarmClock className="h-4 w-4" />
                                                {t('projectInbox.unsnoozeDue')}
                                            </DropdownMenuItem>
                                        )}
                                    </DropdownMenuContent>
                                </DropdownMenu>
                            )}
                        </div>
                    )}
                </div>

                {items.length === 0 ? (
                    <EmptyState title={t('projectInbox.emptyTitle')} description={t('projectInbox.subtitle')} />
                ) : visibleItems.length === 0 && needle ? (
                    <EmptyState
                        variant="filters"
                        title={t('common.noResults')}
                        description={t('projectInbox.noMatchesDesc')}
                        actionLabel={t('projectMemory.clearSearch')}
                        onAction={() => setQuery('')}
                    />
                ) : visibleItems.length === 0 ? (
                    <EmptyState title={t('projectInbox.empty')} description={t('projectInbox.emptyTabDesc')} />
                ) : (
                    <div className="space-y-3">
                        {visibleItems.map((item) => (
                            <Card key={item.id} data-testid={`inbox-item-${item.id}`}>
                                <CardContent className="flex flex-col gap-3 p-4 sm:flex-row sm:items-start sm:justify-between">
                                    <div className="min-w-0 space-y-1.5">
                                        <div className="flex flex-wrap items-center gap-2">
                                            <span className="font-mono text-xs text-[var(--text-muted)]">
                                                {item.key}
                                            </span>
                                            <span className="font-semibold text-sm text-[var(--text-primary)]">
                                                {item.summary}
                                            </span>
                                            {item.intake_source && (
                                                <Badge variant="outline" className="text-[10px]">
                                                    {item.intake_source}
                                                </Badge>
                                            )}
                                        </div>
                                        {item.description_text && (
                                            <p className="text-xs text-[var(--text-secondary)] line-clamp-2">
                                                {item.description_text}
                                            </p>
                                        )}
                                        {item.declined_reason && (
                                            <p className="text-xs text-[var(--danger-fg)]">{item.declined_reason}</p>
                                        )}
                                        {item.duplicate_suggestions.length > 0 && item.intake_status === 'pending' && (
                                            <div className="flex flex-wrap items-center gap-1.5 text-xs">
                                                <span className="text-[var(--text-muted)]">
                                                    {t('projectInbox.possibleDuplicates')}
                                                </span>
                                                {item.duplicate_suggestions.map((dup) => (
                                                    <Badge key={dup.id} variant="warning" className="text-[10px]">
                                                        {dup.key}: {dup.summary}
                                                    </Badge>
                                                ))}
                                            </div>
                                        )}
                                    </div>
                                    <div className="flex shrink-0 flex-wrap items-center gap-1.5">
                                        {item.intake_status === 'accepted' && (
                                            <Button asChild size="sm" variant="outline">
                                                <Link href={`/browse/${item.key}`}>
                                                    <ExternalLink className="h-3.5 w-3.5" />
                                                    <span>{t('projectInbox.viewIssue')}</span>
                                                </Link>
                                            </Button>
                                        )}
                                        {canTriage &&
                                            (item.intake_status === 'pending' || item.intake_status === 'snoozed') && (
                                                <>
                                                    <Button
                                                        type="button"
                                                        size="sm"
                                                        disabled={busy}
                                                        onClick={() => openAcceptDialog(item)}
                                                        data-testid={`inbox-accept-${item.id}`}
                                                    >
                                                        <Check className="h-3.5 w-3.5" />
                                                        <span>{t('projectInbox.accept')}</span>
                                                    </Button>
                                                    <DropdownMenu modal={false}>
                                                        <DropdownMenuTrigger asChild>
                                                            <Button
                                                                type="button"
                                                                size="icon"
                                                                variant="ghost"
                                                                className="h-8 w-8"
                                                                disabled={busy}
                                                                aria-label={`${t('common.moreOptions')}: ${item.key}`}
                                                                data-testid={`inbox-item-more-${item.id}`}
                                                            >
                                                                <MoreHorizontal className="h-4 w-4" />
                                                            </Button>
                                                        </DropdownMenuTrigger>
                                                        <DropdownMenuContent align="end">
                                                            <DropdownMenuItem
                                                                onSelect={() => {
                                                                    const suggested = item.duplicate_suggestions[0];
                                                                    setMergeItem(item);
                                                                    setMergeTargetId(
                                                                        suggested ? String(suggested.id) : '',
                                                                    );
                                                                }}
                                                            >
                                                                <GitMerge className="h-4 w-4" />
                                                                {t('projectInbox.merge')}
                                                            </DropdownMenuItem>
                                                            <DropdownMenuItem onSelect={() => setSnoozeItem(item)}>
                                                                <AlarmClock className="h-4 w-4" />
                                                                {t('projectInbox.snooze')}
                                                            </DropdownMenuItem>
                                                            <DropdownMenuItem
                                                                onSelect={() => setDeclineItem(item)}
                                                                className="text-[var(--danger-fg)]"
                                                            >
                                                                <XCircle className="h-4 w-4" />
                                                                {t('projectInbox.decline')}
                                                            </DropdownMenuItem>
                                                        </DropdownMenuContent>
                                                    </DropdownMenu>
                                                </>
                                            )}
                                    </div>
                                </CardContent>
                            </Card>
                        ))}
                    </div>
                )}
            </div>

            <Dialog open={canCreate && ingestOpen} onOpenChange={setIngestOpen}>
                <DialogContent className="max-w-md">
                    <DialogHeader>
                        <DialogTitle>{t('projectInbox.ingestTitle')}</DialogTitle>
                    </DialogHeader>
                    <form onSubmit={(e) => void handleIngest(e)} className="space-y-3">
                        <div className="space-y-1">
                            <Label>{t('projectInbox.summaryLabel')}</Label>
                            <Input
                                value={ingestSummary}
                                onChange={(e) => setIngestSummary(e.target.value)}
                                required
                                data-testid="inbox-ingest-summary"
                            />
                        </div>
                        <div className="space-y-1">
                            <Label>{t('common.description')}</Label>
                            <Textarea
                                rows={3}
                                value={ingestDescription}
                                onChange={(e) => setIngestDescription(e.target.value)}
                            />
                        </div>
                        <div className="grid gap-2 sm:grid-cols-2">
                            <div className="space-y-1">
                                <Label>{t('projectInbox.sourceLabel')}</Label>
                                <Input value={ingestSource} onChange={(e) => setIngestSource(e.target.value)} />
                            </div>
                            {priorities.length > 0 && (
                                <div className="space-y-1">
                                    <Label>{t('projectInbox.priorityLabel')}</Label>
                                    <Select value={ingestPriorityId} onValueChange={setIngestPriorityId}>
                                        <SelectTrigger>
                                            <SelectValue />
                                        </SelectTrigger>
                                        <SelectContent>
                                            <SelectItem value={NONE_VALUE}>{t('projectInbox.noOverride')}</SelectItem>
                                            {priorities.map((p) => (
                                                <SelectItem key={p.id} value={String(p.id)}>
                                                    {p.name}
                                                </SelectItem>
                                            ))}
                                        </SelectContent>
                                    </Select>
                                </div>
                            )}
                        </div>
                        <div className="flex justify-end gap-2">
                            <Button type="button" variant="ghost" onClick={() => setIngestOpen(false)}>
                                {t('common.cancel')}
                            </Button>
                            <Button
                                type="submit"
                                disabled={busy || !ingestSummary.trim()}
                                data-testid="inbox-ingest-submit"
                            >
                                {busy ? t('common.creating') : t('common.create')}
                            </Button>
                        </div>
                    </form>
                </DialogContent>
            </Dialog>

            <Dialog open={acceptItem !== null} onOpenChange={(o) => !o && setAcceptItem(null)}>
                <DialogContent className="max-w-md">
                    <DialogHeader>
                        <DialogTitle>{t('projectInbox.acceptTitle')}</DialogTitle>
                        {acceptItem && (
                            <DialogDescription>
                                {acceptItem.key} · {acceptItem.summary}
                            </DialogDescription>
                        )}
                    </DialogHeader>
                    <div className="space-y-3">
                        <div className="space-y-1">
                            <Label>{t('projectInbox.priorityLabel')}</Label>
                            <Select value={acceptPriorityId} onValueChange={setAcceptPriorityId}>
                                <SelectTrigger>
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    <SelectItem value={NONE_VALUE}>{t('projectInbox.noOverride')}</SelectItem>
                                    {priorities.map((p) => (
                                        <SelectItem key={p.id} value={String(p.id)}>
                                            {p.name}
                                        </SelectItem>
                                    ))}
                                </SelectContent>
                            </Select>
                        </div>
                        <div className="space-y-1">
                            <Label>{t('projectInbox.sprintLabel')}</Label>
                            <Select value={acceptSprintId} onValueChange={setAcceptSprintId}>
                                <SelectTrigger>
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    <SelectItem value={NONE_VALUE}>{t('projectInbox.noOverride')}</SelectItem>
                                    {sprints.map((s) => (
                                        <SelectItem key={s.id} value={String(s.id)}>
                                            {s.name}
                                        </SelectItem>
                                    ))}
                                </SelectContent>
                            </Select>
                        </div>
                        <div className="flex justify-end gap-2">
                            <Button type="button" variant="ghost" onClick={() => setAcceptItem(null)}>
                                {t('common.cancel')}
                            </Button>
                            <Button
                                type="button"
                                disabled={busy}
                                onClick={() => void handleAccept()}
                                data-testid="inbox-accept-confirm"
                            >
                                {busy ? t('common.saving') : t('projectInbox.accept')}
                            </Button>
                        </div>
                    </div>
                </DialogContent>
            </Dialog>

            <Dialog open={mergeItem !== null} onOpenChange={(o) => !o && setMergeItem(null)}>
                <DialogContent className="max-w-md">
                    <DialogHeader>
                        <DialogTitle>{t('projectInbox.mergeTitle')}</DialogTitle>
                        <DialogDescription>{t('projectInbox.mergeDesc')}</DialogDescription>
                    </DialogHeader>
                    <div className="space-y-4">
                        <Select value={mergeTargetId} onValueChange={setMergeTargetId}>
                            <SelectTrigger>
                                <SelectValue placeholder={t('projectInbox.selectTargetPlaceholder')} />
                            </SelectTrigger>
                            <SelectContent>
                                {activeTargets.map((target) => (
                                    <SelectItem key={target.id} value={String(target.id)}>
                                        {target.key} · {target.summary}
                                    </SelectItem>
                                ))}
                            </SelectContent>
                        </Select>
                        <div className="flex justify-end gap-2">
                            <Button type="button" variant="ghost" onClick={() => setMergeItem(null)}>
                                {t('common.cancel')}
                            </Button>
                            <Button type="button" disabled={busy || !mergeTargetId} onClick={() => void handleMerge()}>
                                {t('projectInbox.merge')}
                            </Button>
                        </div>
                    </div>
                </DialogContent>
            </Dialog>

            <Dialog open={snoozeItem !== null} onOpenChange={(o) => !o && setSnoozeItem(null)}>
                <DialogContent className="max-w-sm">
                    <DialogHeader>
                        <DialogTitle>{t('projectInbox.snoozeTitle')}</DialogTitle>
                    </DialogHeader>
                    <div className="space-y-4">
                        <div className="space-y-1">
                            <Label>{t('projectInbox.snoozeHoursLabel')}</Label>
                            <Input
                                type="number"
                                min={1}
                                value={snoozeHours}
                                onChange={(e) => setSnoozeHours(e.target.value)}
                            />
                        </div>
                        <div className="flex justify-end gap-2">
                            <Button type="button" variant="ghost" onClick={() => setSnoozeItem(null)}>
                                {t('common.cancel')}
                            </Button>
                            <Button type="button" disabled={busy} onClick={() => void handleSnooze()}>
                                {t('projectInbox.snooze')}
                            </Button>
                        </div>
                    </div>
                </DialogContent>
            </Dialog>

            <Dialog open={declineItem !== null} onOpenChange={(o) => !o && setDeclineItem(null)}>
                <DialogContent className="max-w-md">
                    <DialogHeader>
                        <DialogTitle>{t('projectInbox.declineTitle')}</DialogTitle>
                    </DialogHeader>
                    <div className="space-y-4">
                        <Textarea
                            rows={3}
                            value={declineReason}
                            onChange={(e) => setDeclineReason(e.target.value)}
                            placeholder={t('projectInbox.declineReasonPlaceholder')}
                        />
                        <div className="flex justify-end gap-2">
                            <Button type="button" variant="ghost" onClick={() => setDeclineItem(null)}>
                                {t('common.cancel')}
                            </Button>
                            <Button
                                type="button"
                                variant="destructive"
                                disabled={busy}
                                onClick={() => void handleDecline()}
                            >
                                {t('projectInbox.decline')}
                            </Button>
                        </div>
                    </div>
                </DialogContent>
            </Dialog>

            <Dialog open={canAdminister && rulesOpen} onOpenChange={setRulesOpen}>
                <DialogContent className="max-w-lg">
                    <DialogHeader>
                        <DialogTitle>{t('projectInbox.rulesTitle')}</DialogTitle>
                        <DialogDescription>{t('projectInbox.rulesDesc')}</DialogDescription>
                    </DialogHeader>
                    <div className="space-y-4">
                        {rules.length > 0 && (
                            <div className="max-h-60 space-y-2 overflow-y-auto scrollbar-thin">
                                {rules.map((r) => (
                                    <div
                                        key={r.id}
                                        className="flex flex-wrap items-center justify-between gap-2 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-subtle)] px-3 py-2 text-xs"
                                    >
                                        <div className="flex flex-wrap items-center gap-2">
                                            <span className="font-medium text-[var(--text-primary)]">{r.name}</span>
                                            {Array.isArray(r.match_keywords) && r.match_keywords.length > 0 && (
                                                <span className="text-[var(--text-muted)]">
                                                    [{r.match_keywords.join(', ')}]
                                                </span>
                                            )}
                                            {r.match_source && (
                                                <Badge variant="outline" className="text-[10px]">
                                                    {r.match_source}
                                                </Badge>
                                            )}
                                            {r.auto_accept && (
                                                <Badge variant="primary" className="text-[10px]">
                                                    {t('projectInbox.autoAcceptLabel')}
                                                </Badge>
                                            )}
                                        </div>
                                        <Button
                                            type="button"
                                            size="icon"
                                            variant="ghost"
                                            disabled={busy}
                                            className="h-7 w-7 text-[var(--danger-fg)]"
                                            onClick={() => setDeleteRuleTarget(r)}
                                            aria-label={t('common.delete')}
                                        >
                                            <Trash2 className="h-3.5 w-3.5" />
                                        </Button>
                                    </div>
                                ))}
                            </div>
                        )}
                        <form onSubmit={(e) => void handleAddRule(e)} className="space-y-3">
                            <div className="space-y-1">
                                <Label htmlFor="rule-name">{t('common.name')}</Label>
                                <Input
                                    id="rule-name"
                                    value={ruleName}
                                    onChange={(e) => setRuleName(e.target.value)}
                                    placeholder={t('projectInbox.ruleNamePlaceholder')}
                                    required
                                />
                            </div>
                            <div className="space-y-1">
                                <Label htmlFor="rule-keywords">{t('projectInbox.ruleKeywordsLabel')}</Label>
                                <Input
                                    id="rule-keywords"
                                    value={ruleKeywords}
                                    onChange={(e) => setRuleKeywords(e.target.value)}
                                    placeholder={t('projectInbox.ruleKeywordsPlaceholder')}
                                />
                            </div>
                            <div className="space-y-1">
                                <Label htmlFor="rule-source">{t('projectInbox.sourceLabel')}</Label>
                                <Input
                                    id="rule-source"
                                    value={ruleSource}
                                    onChange={(e) => setRuleSource(e.target.value)}
                                    placeholder={t('projectInbox.matchSourcePlaceholder')}
                                />
                            </div>
                            <div className="flex items-center gap-2">
                                <Checkbox
                                    id="rule-auto-accept"
                                    checked={ruleAutoAccept}
                                    onCheckedChange={(checked) => setRuleAutoAccept(checked === true)}
                                />
                                <Label htmlFor="rule-auto-accept" className="cursor-pointer">
                                    {t('projectInbox.autoAcceptLabel')}
                                </Label>
                            </div>
                            <div className="flex justify-end gap-2">
                                <Button type="button" variant="ghost" onClick={() => setRulesOpen(false)}>
                                    {t('common.close')}
                                </Button>
                                <Button type="submit" disabled={busy || !ruleName.trim()}>
                                    {t('projectInbox.addRule')}
                                </Button>
                            </div>
                        </form>
                    </div>
                </DialogContent>
            </Dialog>

            <AlertDialog open={deleteRuleTarget !== null} onOpenChange={(o) => !o && setDeleteRuleTarget(null)}>
                <AlertDialogContent>
                    <AlertDialogHeader>
                        <AlertDialogTitle>{t('projectInbox.deleteRuleTitle')}</AlertDialogTitle>
                        <AlertDialogDescription>{t('projectInbox.deleteRuleDesc')}</AlertDialogDescription>
                    </AlertDialogHeader>
                    <AlertDialogFooter>
                        <AlertDialogCancel>{t('common.cancel')}</AlertDialogCancel>
                        <AlertDialogAction disabled={busy} onClick={() => void confirmDeleteRule()}>
                            {t('common.delete')}
                        </AlertDialogAction>
                    </AlertDialogFooter>
                </AlertDialogContent>
            </AlertDialog>
        </ProjectLayout>
    );
}
