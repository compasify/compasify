import { Head, router } from '@inertiajs/react';
import { AlarmClock, Check, GitMerge, Inbox as InboxIcon, Plus, Trash2, XCircle } from 'lucide-react';
import { useState } from 'react';
import { toast } from 'sonner';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Textarea } from '@/components/ui/textarea';
import { useTranslation } from '@/i18n';
import { ProjectLayout } from '@/layouts/ProjectLayout';
import { buildJsonHeaders } from '@/lib/http';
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

export default function ProjectInbox({
    project,
    items: initialItems,
    triageRules: initialRules,
    activeTargets,
    canTriage,
}: {
    project: Project;
    items: InboxItemDto[];
    triageRules: TriageRuleDto[];
    activeTargets: ActiveTargetDto[];
    canTriage: boolean;
}) {
    const { t } = useTranslation();
    const [items, setItems] = useState<InboxItemDto[]>(initialItems);
    const [rules, setRules] = useState<TriageRuleDto[]>(initialRules);
    const [tab, setTab] = useState<'pending' | 'snoozed' | 'declined' | 'merged'>('pending');

    const [mergeItem, setMergeItem] = useState<InboxItemDto | null>(null);
    const [mergeTargetId, setMergeTargetId] = useState<string>('');
    const [snoozeItem, setSnoozeItem] = useState<InboxItemDto | null>(null);
    const [snoozeHours, setSnoozeHours] = useState<string>('24');
    const [declineItem, setDeclineItem] = useState<InboxItemDto | null>(null);
    const [declineReason, setDeclineReason] = useState<string>('');

    const [ruleName, setRuleName] = useState('');
    const [ruleKeywords, setRuleKeywords] = useState('');

    const visibleItems = items.filter((i) => i.intake_status === tab);

    const handleAccept = async (item: InboxItemDto) => {
        const res = await fetch(`/projects/${project.id}/inbox/${item.id}/accept`, {
            method: 'POST',
            headers: buildJsonHeaders(),
            body: JSON.stringify({}),
        });
        if (res.ok) {
            setItems((prev) => prev.map((row) => (row.id === item.id ? { ...row, intake_status: 'accepted' } : row)));
            toast.success(t('projectInbox.acceptedToast'));
        }
    };

    const handleMerge = async () => {
        if (!mergeItem || !mergeTargetId) return;
        const res = await fetch(`/projects/${project.id}/inbox/${mergeItem.id}/merge`, {
            method: 'POST',
            headers: buildJsonHeaders(),
            body: JSON.stringify({ target_issue_id: Number(mergeTargetId) }),
        });
        if (res.ok) {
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
        }
    };

    const handleSnooze = async () => {
        if (!snoozeItem) return;
        const res = await fetch(`/projects/${project.id}/inbox/${snoozeItem.id}/snooze`, {
            method: 'POST',
            headers: buildJsonHeaders(),
            body: JSON.stringify({ hours: Number.parseInt(snoozeHours, 10) || 24 }),
        });
        if (res.ok) {
            setItems((prev) =>
                prev.map((row) => (row.id === snoozeItem.id ? { ...row, intake_status: 'snoozed' } : row)),
            );
            setSnoozeItem(null);
            toast.success(t('projectInbox.snoozedToast'));
        }
    };

    const handleDecline = async () => {
        if (!declineItem) return;
        const res = await fetch(`/projects/${project.id}/inbox/${declineItem.id}/decline`, {
            method: 'POST',
            headers: buildJsonHeaders(),
            body: JSON.stringify({ reason: declineReason.trim() || null }),
        });
        if (res.ok) {
            setItems((prev) =>
                prev.map((row) =>
                    row.id === declineItem.id
                        ? { ...row, intake_status: 'declined', declined_reason: declineReason.trim() || null }
                        : row,
                ),
            );
            setDeclineItem(null);
            setDeclineReason('');
            toast.success(t('projectInbox.declinedToast'));
        }
    };

    const handleUnsnoozeDue = async () => {
        const res = await fetch(`/projects/${project.id}/inbox/unsnooze-due`, {
            method: 'POST',
            headers: buildJsonHeaders(),
            body: JSON.stringify({}),
        });
        if (res.ok) router.reload();
    };

    const handleAddRule = async (e: React.FormEvent) => {
        e.preventDefault();
        if (!ruleName.trim()) return;
        const keywords = ruleKeywords
            .split(',')
            .map((k) => k.trim())
            .filter(Boolean);
        const res = await fetch(`/projects/${project.id}/inbox/rules`, {
            method: 'POST',
            headers: buildJsonHeaders(),
            body: JSON.stringify({ name: ruleName.trim(), match_keywords: keywords }),
        });
        if (res.ok) {
            const data = (await res.json()) as { rule: TriageRuleDto };
            setRules((prev) => [...prev, data.rule]);
            setRuleName('');
            setRuleKeywords('');
        }
    };

    const handleDeleteRule = async (ruleId: number) => {
        const res = await fetch(`/projects/${project.id}/inbox/rules/${ruleId}`, {
            method: 'DELETE',
            headers: buildJsonHeaders(),
        });
        if (res.ok) setRules((prev) => prev.filter((r) => r.id !== ruleId));
    };

    return (
        <ProjectLayout project={project} tabs activeTab="inbox">
            <Head title={`${project.key} · ${t('projectInbox.title')}`} />
            <div className="space-y-5">
                <div className="flex flex-wrap items-center justify-between gap-3">
                    <div>
                        <h1 className="flex items-center gap-2 text-xl font-bold">
                            <InboxIcon className="h-5 w-5 text-[var(--accent-fg)]" />
                            <span>{t('projectInbox.title')}</span>
                        </h1>
                        <p className="text-xs text-[var(--text-muted)]">{t('projectInbox.subtitle')}</p>
                    </div>
                    {canTriage && (
                        <Button type="button" size="sm" variant="outline" onClick={() => void handleUnsnoozeDue()}>
                            <AlarmClock className="h-3.5 w-3.5" />
                            <span>{t('projectInbox.unsnoozeDue')}</span>
                        </Button>
                    )}
                </div>

                <div className="flex flex-wrap gap-2">
                    {(['pending', 'snoozed', 'declined', 'merged'] as const).map((statusKey) => {
                        const count = items.filter((i) => i.intake_status === statusKey).length;
                        const labelKey =
                            statusKey === 'pending'
                                ? 'projectInbox.tabPending'
                                : statusKey === 'snoozed'
                                  ? 'projectInbox.tabSnoozed'
                                  : statusKey === 'declined'
                                    ? 'projectInbox.tabDeclined'
                                    : 'projectInbox.tabMerged';
                        return (
                            <Button
                                key={statusKey}
                                type="button"
                                size="sm"
                                variant={tab === statusKey ? 'default' : 'outline'}
                                onClick={() => setTab(statusKey)}
                            >
                                <span>{t(labelKey)}</span>
                                <Badge variant="outline" className="ml-1.5 text-[10px]">
                                    {count}
                                </Badge>
                            </Button>
                        );
                    })}
                </div>

                {visibleItems.length === 0 ? (
                    <Card>
                        <CardContent className="py-10 text-center text-sm text-[var(--text-muted)]">
                            {t('projectInbox.empty')}
                        </CardContent>
                    </Card>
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
                                            <span className="font-semibold text-sm">{item.summary}</span>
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
                                    {canTriage &&
                                        (item.intake_status === 'pending' || item.intake_status === 'snoozed') && (
                                            <div className="flex shrink-0 flex-wrap items-center gap-1.5">
                                                <Button
                                                    type="button"
                                                    size="sm"
                                                    onClick={() => void handleAccept(item)}
                                                    data-testid={`inbox-accept-${item.id}`}
                                                >
                                                    <Check className="h-3.5 w-3.5" />
                                                    <span>{t('projectInbox.accept')}</span>
                                                </Button>
                                                <Button
                                                    type="button"
                                                    size="sm"
                                                    variant="outline"
                                                    onClick={() => {
                                                        setMergeItem(item);
                                                        setMergeTargetId(
                                                            item.duplicate_suggestions[0]
                                                                ? String(item.duplicate_suggestions[0].id)
                                                                : '',
                                                        );
                                                    }}
                                                >
                                                    <GitMerge className="h-3.5 w-3.5" />
                                                    <span>{t('projectInbox.merge')}</span>
                                                </Button>
                                                <Button
                                                    type="button"
                                                    size="sm"
                                                    variant="outline"
                                                    onClick={() => setSnoozeItem(item)}
                                                >
                                                    <AlarmClock className="h-3.5 w-3.5" />
                                                    <span>{t('projectInbox.snooze')}</span>
                                                </Button>
                                                <Button
                                                    type="button"
                                                    size="sm"
                                                    variant="ghost"
                                                    onClick={() => setDeclineItem(item)}
                                                    className="text-[var(--danger-fg)]"
                                                >
                                                    <XCircle className="h-3.5 w-3.5" />
                                                    <span>{t('projectInbox.decline')}</span>
                                                </Button>
                                            </div>
                                        )}
                                </CardContent>
                            </Card>
                        ))}
                    </div>
                )}

                {canTriage && (
                    <Card>
                        <CardHeader className="pb-2">
                            <CardTitle className="text-sm">{t('projectInbox.rulesTitle')}</CardTitle>
                        </CardHeader>
                        <CardContent className="space-y-3">
                            {rules.map((r) => (
                                <div
                                    key={r.id}
                                    className="flex items-center justify-between gap-2 rounded-md border border-[var(--border-subtle)] px-3 py-2 text-xs"
                                >
                                    <div>
                                        <span className="font-medium">{r.name}</span>
                                        {Array.isArray(r.match_keywords) && r.match_keywords.length > 0 && (
                                            <span className="ml-2 text-[var(--text-muted)]">
                                                [{r.match_keywords.join(', ')}]
                                            </span>
                                        )}
                                    </div>
                                    <Button
                                        type="button"
                                        size="icon"
                                        variant="ghost"
                                        className="h-7 w-7 text-[var(--danger-fg)]"
                                        onClick={() => void handleDeleteRule(r.id)}
                                    >
                                        <Trash2 className="h-3.5 w-3.5" />
                                    </Button>
                                </div>
                            ))}
                            <form onSubmit={(e) => void handleAddRule(e)} className="grid gap-2 sm:grid-cols-3">
                                <Input
                                    value={ruleName}
                                    onChange={(e) => setRuleName(e.target.value)}
                                    placeholder={t('projectInbox.ruleNamePlaceholder')}
                                    className="h-8 text-xs"
                                />
                                <Input
                                    value={ruleKeywords}
                                    onChange={(e) => setRuleKeywords(e.target.value)}
                                    placeholder={t('projectInbox.ruleKeywordsPlaceholder')}
                                    className="h-8 text-xs"
                                />
                                <Button type="submit" size="sm" variant="outline" className="h-8">
                                    <Plus className="h-3.5 w-3.5" />
                                    <span>{t('projectInbox.addRule')}</span>
                                </Button>
                            </form>
                        </CardContent>
                    </Card>
                )}
            </div>

            <Dialog open={mergeItem !== null} onOpenChange={(o) => !o && setMergeItem(null)}>
                <DialogContent className="max-w-md">
                    <DialogHeader>
                        <DialogTitle>{t('projectInbox.mergeTitle')}</DialogTitle>
                        <DialogDescription>{t('projectInbox.mergeDesc')}</DialogDescription>
                    </DialogHeader>
                    <div className="space-y-4">
                        <Select value={mergeTargetId} onValueChange={setMergeTargetId}>
                            <SelectTrigger>
                                <SelectValue placeholder="Select target issue" />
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
                            <Button type="button" disabled={!mergeTargetId} onClick={() => void handleMerge()}>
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
                            <Button type="button" onClick={() => void handleSnooze()}>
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
                            <Button type="button" variant="destructive" onClick={() => void handleDecline()}>
                                {t('projectInbox.decline')}
                            </Button>
                        </div>
                    </div>
                </DialogContent>
            </Dialog>
        </ProjectLayout>
    );
}
