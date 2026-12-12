import { Check, ChevronDown, Loader2, X } from 'lucide-react';
import { useEffect, useState } from 'react';
import { PriorityIcon, StatusBadge } from '@/components/icons/JiraIcons';
import { CustomFieldInput, formatCustomFieldDisplay } from '@/components/issues/CustomFieldRenderer';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Checkbox } from '@/components/ui/checkbox';
import { Command, CommandEmpty, CommandGroup, CommandInput, CommandItem, CommandList } from '@/components/ui/command';
import { Input } from '@/components/ui/input';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { useTranslation } from '@/i18n';
import { buildJsonHeaders } from '@/lib/http';
import { cn } from '@/lib/utils';
import type { UserSummary } from '@/types/auth';
import type { AvailableTransitionDto, SprintDto } from '@/types/board';
import type { LabelDto, PriorityDto } from '@/types/issue';
import type { CustomFieldDto } from '@/types/search';
import type { TableIssueRowDto } from '@/types/views';
import type { TeamDto } from '@/types/org';

export interface TableCellEditorProps {
    issue: TableIssueRowDto;
    fieldKey: string;
    canEdit: boolean;
    canAssign: boolean;
    canTransition: boolean;
    priorities: PriorityDto[];
    users: UserSummary[];
    teams: TeamDto[];
    sprints: SprintDto[];
    labels: LabelDto[];
    customField?: CustomFieldDto;
    onCommitStandard: (
        issue: TableIssueRowDto,
        patch: Record<string, unknown>,
        optimisticUpdate: (row: TableIssueRowDto) => TableIssueRowDto,
    ) => void;
    onCommitCustomField: (issue: TableIssueRowDto, fieldKey: string, nextValue: unknown) => void;
    onTransitionSelect: (issue: TableIssueRowDto, transition: AvailableTransitionDto) => void;
}

export function TableCellEditor({
    issue,
    fieldKey,
    canEdit,
    canAssign,
    canTransition,
    priorities,
    users,
    teams,
    sprints,
    labels,
    customField,
    onCommitStandard,
    onCommitCustomField,
    onTransitionSelect,
}: TableCellEditorProps) {
    const { t } = useTranslation();

    if (fieldKey === 'summary') {
        return (
            <SummaryCellEditor
                value={issue.summary}
                disabled={!canEdit}
                onCommit={(nextSummary) => {
                    if (nextSummary === issue.summary || !nextSummary.trim()) return;
                    const trimmed = nextSummary.trim();
                    onCommitStandard(issue, { summary: trimmed }, (row) => ({ ...row, summary: trimmed }));
                }}
            />
        );
    }

    if (fieldKey === 'status_id') {
        return (
            <StatusCellEditor
                issue={issue}
                disabled={!canTransition}
                onSelect={(tr) => onTransitionSelect(issue, tr)}
            />
        );
    }

    if (fieldKey === 'priority_id') {
        return (
            <PriorityCellEditor
                issue={issue}
                priorities={priorities}
                disabled={!canEdit}
                onSelect={(pr) => {
                    if (pr.id === issue.priority_id) return;
                    onCommitStandard(issue, { priority_id: pr.id }, (row) => ({
                        ...row,
                        priority_id: pr.id,
                        priority: pr,
                    }));
                }}
            />
        );
    }

    if (fieldKey === 'assignee_id') {
        return (
            <AssigneeCellEditor
                issue={issue}
                users={users}
                disabled={!canAssign}
                unassignedLabel={t('views.table.unassigned')}
                onSelect={(nextUser) => {
                    const nextId = nextUser?.id ?? null;
                    if (nextId === issue.assignee_id) return;
                    onCommitStandard(issue, { assignee_id: nextId }, (row) => ({
                        ...row,
                        assignee_id: nextId,
                        assignee: nextUser,
                    }));
                }}
            />
        );
    }

    if (fieldKey === 'team_id') {
        return (
            <TeamCellEditor
                issue={issue}
                teams={teams}
                disabled={!canAssign}
                onSelect={(nextTeam) => {
                    const nextId = nextTeam?.id ?? null;
                    if (nextId === issue.team_id) return;
                    onCommitStandard(issue, { team_id: nextId }, (row) => ({
                        ...row,
                        team_id: nextId,
                        team: nextTeam,
                    }));
                }}
            />
        );
    }

    if (fieldKey === 'sprint_id') {
        return (
            <SprintCellEditor
                issue={issue}
                sprints={sprints}
                disabled={!canEdit}
                onSelect={(nextSprint) => {
                    const nextId = nextSprint?.id ?? null;
                    if (nextId === issue.sprint_id) return;
                    onCommitStandard(issue, { sprint_id: nextId }, (row) => ({
                        ...row,
                        sprint_id: nextId,
                        sprint: nextSprint,
                    }));
                }}
            />
        );
    }

    if (fieldKey === 'story_points') {
        return (
            <NumericCellEditor
                value={issue.story_points}
                disabled={!canEdit}
                onCommit={(nextVal) => {
                    if (nextVal === issue.story_points) return;
                    onCommitStandard(issue, { story_points: nextVal }, (row) => ({
                        ...row,
                        story_points: nextVal,
                    }));
                }}
            />
        );
    }

    if (fieldKey === 'start_date' || fieldKey === 'due_date') {
        const currentVal = fieldKey === 'start_date' ? issue.start_date : issue.due_date;
        return (
            <DateCellEditor
                value={currentVal}
                disabled={!canEdit}
                onCommit={(nextDate) => {
                    if (nextDate === currentVal) return;
                    onCommitStandard(issue, { [fieldKey]: nextDate }, (row) => ({
                        ...row,
                        [fieldKey]: nextDate,
                    }));
                }}
            />
        );
    }

    if (fieldKey === 'labels') {
        return (
            <LabelsCellEditor
                issue={issue}
                availableLabels={labels}
                disabled={!canEdit}
                onCommit={(nextLabelNames) => {
                    const nextLabels: LabelDto[] = nextLabelNames.map((name, idx) => {
                        const existing =
                            labels.find((l) => l.name.toLowerCase() === name.toLowerCase()) ??
                            issue.labels.find((l) => l.name.toLowerCase() === name.toLowerCase());
                        return (
                            existing ?? {
                                id: -(idx + 1),
                                organization_id: issue.issue_type.organization_id,
                                name,
                                color: '#0C66E4',
                            }
                        );
                    });
                    onCommitStandard(issue, { labels: nextLabelNames }, (row) => ({
                        ...row,
                        labels: nextLabels,
                    }));
                }}
            />
        );
    }

    if (fieldKey.startsWith('cf_') && customField) {
        return (
            <CustomFieldCellEditor
                field={customField}
                value={issue.custom_fields?.[fieldKey]}
                users={users}
                disabled={!canEdit}
                onCommit={(nextVal) => onCommitCustomField(issue, fieldKey, nextVal)}
            />
        );
    }

    return <span className="text-xs text-[var(--text-muted)]">—</span>;
}

function SummaryCellEditor({
    value,
    disabled,
    onCommit,
}: {
    value: string;
    disabled: boolean;
    onCommit: (next: string) => void;
}) {
    const [editing, setEditing] = useState(false);
    const [draft, setDraft] = useState(value);

    useEffect(() => {
        setDraft(value);
    }, [value]);

    if (disabled) {
        return <span className="block truncate text-xs font-medium text-[var(--text-primary)]">{value}</span>;
    }

    if (!editing) {
        return (
            <button
                type="button"
                onClick={() => {
                    setDraft(value);
                    setEditing(true);
                }}
                className="block w-full truncate rounded px-1 py-0.5 text-left text-xs font-medium text-[var(--text-primary)] hover:bg-[var(--bg-subtle)]"
                title={value}
            >
                {value}
            </button>
        );
    }

    return (
        <Input
            autoFocus
            value={draft}
            onChange={(e) => setDraft(e.target.value)}
            onKeyDown={(e) => {
                if (e.key === 'Enter') {
                    e.preventDefault();
                    setEditing(false);
                    onCommit(draft);
                } else if (e.key === 'Escape') {
                    e.preventDefault();
                    setDraft(value);
                    setEditing(false);
                }
            }}
            onBlur={() => {
                setEditing(false);
                onCommit(draft);
            }}
            className="h-7 px-1.5 text-xs"
        />
    );
}

function StatusCellEditor({
    issue,
    disabled,
    onSelect,
}: {
    issue: TableIssueRowDto;
    disabled: boolean;
    onSelect: (tr: AvailableTransitionDto) => void;
}) {
    const { t } = useTranslation();
    const [open, setOpen] = useState(false);
    const [loading, setLoading] = useState(false);
    const [transitions, setTransitions] = useState<AvailableTransitionDto[]>([]);

    useEffect(() => {
        if (!open || typeof window === 'undefined') return;
        let cancelled = false;
        setLoading(true);
        fetch(`/issues/${issue.id}/transitions`, {
            headers: buildJsonHeaders(),
        })
            .then(async (res) => {
                if (!res.ok) return [];
                const data = (await res.json()) as { transitions?: AvailableTransitionDto[] };
                return data.transitions ?? [];
            })
            .then((list) => {
                if (!cancelled) setTransitions(list);
            })
            .catch(() => {
                if (!cancelled) setTransitions([]);
            })
            .finally(() => {
                if (!cancelled) setLoading(false);
            });
        return () => {
            cancelled = true;
        };
    }, [open, issue.id]);

    if (disabled) {
        return <StatusBadge name={issue.status.name} category={issue.status.category} className="text-[10px]" />;
    }

    return (
        <Popover open={open} onOpenChange={setOpen}>
            <PopoverTrigger asChild>
                <button
                    type="button"
                    className="inline-flex items-center gap-1 rounded px-1 py-0.5 hover:bg-[var(--bg-subtle)]"
                    data-testid={`table-status-trigger-${issue.id}`}
                >
                    <StatusBadge name={issue.status.name} category={issue.status.category} className="text-[10px]" />
                    <ChevronDown className="h-3 w-3 text-[var(--text-muted)]" />
                </button>
            </PopoverTrigger>
            <PopoverContent align="start" className="w-60 p-1.5">
                {loading ? (
                    <div className="flex items-center justify-center gap-2 py-4 text-xs text-[var(--text-muted)]">
                        <Loader2 className="h-3.5 w-3.5 animate-spin" />
                        <span>{t('common.loading')}</span>
                    </div>
                ) : transitions.length === 0 ? (
                    <div className="px-2 py-3 text-center text-xs text-[var(--text-muted)]">
                        {t('common.noResults')}
                    </div>
                ) : (
                    <div className="space-y-0.5">
                        {transitions.map((tr) => (
                            <button
                                key={tr.id}
                                type="button"
                                disabled={!tr.allowed}
                                onClick={() => {
                                    setOpen(false);
                                    onSelect(tr);
                                }}
                                className={cn(
                                    'flex w-full items-center justify-between rounded px-2 py-1.5 text-left text-xs transition-colors',
                                    tr.allowed
                                        ? 'hover:bg-[var(--bg-subtle)] text-[var(--text-primary)]'
                                        : 'cursor-not-allowed opacity-50 text-[var(--text-muted)]',
                                )}
                                title={tr.denial_reason ?? undefined}
                            >
                                <span className="truncate font-medium">{tr.name}</span>
                                <StatusBadge
                                    name={tr.to_status.name}
                                    category={tr.to_status.category}
                                    className="text-[10px]"
                                />
                            </button>
                        ))}
                    </div>
                )}
            </PopoverContent>
        </Popover>
    );
}

function PriorityCellEditor({
    issue,
    priorities,
    disabled,
    onSelect,
}: {
    issue: TableIssueRowDto;
    priorities: PriorityDto[];
    disabled: boolean;
    onSelect: (pr: PriorityDto) => void;
}) {
    const [open, setOpen] = useState(false);

    const content = (
        <span className="inline-flex items-center gap-1.5 text-xs text-[var(--text-secondary)]">
            <PriorityIcon slug={issue.priority.slug} color={issue.priority.color} size={13} />
            <span className="truncate">{issue.priority.name}</span>
        </span>
    );

    if (disabled) return content;

    return (
        <Popover open={open} onOpenChange={setOpen}>
            <PopoverTrigger asChild>
                <button
                    type="button"
                    className="inline-flex w-full items-center justify-between gap-1 rounded px-1 py-0.5 text-left hover:bg-[var(--bg-subtle)]"
                >
                    {content}
                    <ChevronDown className="h-3 w-3 shrink-0 text-[var(--text-muted)]" />
                </button>
            </PopoverTrigger>
            <PopoverContent align="start" className="w-44 p-1">
                {priorities.map((pr) => (
                    <button
                        key={pr.id}
                        type="button"
                        onClick={() => {
                            setOpen(false);
                            onSelect(pr);
                        }}
                        className="flex w-full items-center justify-between rounded px-2 py-1.5 text-xs hover:bg-[var(--bg-subtle)]"
                    >
                        <span className="inline-flex items-center gap-1.5">
                            <PriorityIcon slug={pr.slug} color={pr.color} size={13} />
                            <span>{pr.name}</span>
                        </span>
                        {pr.id === issue.priority_id && <Check className="h-3.5 w-3.5 text-[var(--accent-fg)]" />}
                    </button>
                ))}
            </PopoverContent>
        </Popover>
    );
}

function AssigneeCellEditor({
    issue,
    users,
    disabled,
    unassignedLabel,
    onSelect,
}: {
    issue: TableIssueRowDto;
    users: UserSummary[];
    disabled: boolean;
    unassignedLabel: string;
    onSelect: (u: UserSummary | null) => void;
}) {
    const { t } = useTranslation();
    const [open, setOpen] = useState(false);

    if (disabled) {
        return (
            <span className="block truncate text-xs text-[var(--text-secondary)]">
                {issue.assignee?.name ?? unassignedLabel}
            </span>
        );
    }

    return (
        <Popover open={open} onOpenChange={setOpen}>
            <PopoverTrigger asChild>
                <button
                    type="button"
                    className="flex w-full items-center justify-between gap-1 rounded px-1 py-0.5 text-left text-xs text-[var(--text-secondary)] hover:bg-[var(--bg-subtle)]"
                >
                    <span className="truncate">{issue.assignee?.name ?? unassignedLabel}</span>
                    <ChevronDown className="h-3 w-3 shrink-0 text-[var(--text-muted)]" />
                </button>
            </PopoverTrigger>
            <PopoverContent align="start" className="w-60 p-0">
                <Command>
                    <CommandInput placeholder={t('common.search')} />
                    <CommandList>
                        <CommandEmpty>{t('common.noResults')}</CommandEmpty>
                        <CommandGroup>
                            <CommandItem
                                value={unassignedLabel}
                                onSelect={() => {
                                    setOpen(false);
                                    onSelect(null);
                                }}
                            >
                                <Check
                                    className={cn(
                                        'h-3.5 w-3.5 text-[var(--accent-fg)]',
                                        issue.assignee_id === null ? 'opacity-100' : 'opacity-0',
                                    )}
                                />
                                <span>{unassignedLabel}</span>
                            </CommandItem>
                            {users.map((u) => (
                                <CommandItem
                                    key={u.id}
                                    value={`${u.name} ${u.email}`}
                                    onSelect={() => {
                                        setOpen(false);
                                        onSelect(u);
                                    }}
                                >
                                    <Check
                                        className={cn(
                                            'h-3.5 w-3.5 text-[var(--accent-fg)]',
                                            issue.assignee_id === u.id ? 'opacity-100' : 'opacity-0',
                                        )}
                                    />
                                    <span className="truncate">{u.name}</span>
                                </CommandItem>
                            ))}
                        </CommandGroup>
                    </CommandList>
                </Command>
            </PopoverContent>
        </Popover>
    );
}

function TeamCellEditor({
    issue,
    teams,
    disabled,
    onSelect,
}: {
    issue: TableIssueRowDto;
    teams: TeamDto[];
    disabled: boolean;
    onSelect: (team: TeamDto | null) => void;
}) {
    const { t } = useTranslation();
    const [open, setOpen] = useState(false);
    const label = issue.team?.name ?? t('common.none');

    if (disabled) {
        return <span className="block truncate text-xs text-[var(--text-secondary)]">{label}</span>;
    }

    return (
        <Popover open={open} onOpenChange={setOpen}>
            <PopoverTrigger asChild>
                <button
                    type="button"
                    className="flex w-full items-center justify-between gap-1 rounded px-1 py-0.5 text-left text-xs text-[var(--text-secondary)] hover:bg-[var(--bg-subtle)]"
                >
                    <span className="truncate">{label}</span>
                    <ChevronDown className="h-3 w-3 shrink-0 text-[var(--text-muted)]" />
                </button>
            </PopoverTrigger>
            <PopoverContent align="start" className="w-52 p-1">
                <button
                    type="button"
                    onClick={() => {
                        setOpen(false);
                        onSelect(null);
                    }}
                    className="flex w-full items-center justify-between rounded px-2 py-1.5 text-xs hover:bg-[var(--bg-subtle)]"
                >
                    <span>{t('common.none')}</span>
                    {issue.team_id === null && <Check className="h-3.5 w-3.5 text-[var(--accent-fg)]" />}
                </button>
                {teams.map((tm) => (
                    <button
                        key={tm.id}
                        type="button"
                        onClick={() => {
                            setOpen(false);
                            onSelect(tm);
                        }}
                        className="flex w-full items-center justify-between rounded px-2 py-1.5 text-xs hover:bg-[var(--bg-subtle)]"
                    >
                        <span className="truncate">{tm.name}</span>
                        {issue.team_id === tm.id && <Check className="h-3.5 w-3.5 text-[var(--accent-fg)]" />}
                    </button>
                ))}
            </PopoverContent>
        </Popover>
    );
}

function SprintCellEditor({
    issue,
    sprints,
    disabled,
    onSelect,
}: {
    issue: TableIssueRowDto;
    sprints: SprintDto[];
    disabled: boolean;
    onSelect: (sprint: SprintDto | null) => void;
}) {
    const { t } = useTranslation();
    const [open, setOpen] = useState(false);
    const label = issue.sprint?.name ?? t('common.none');
    const selectableSprints = sprints.filter((s) => s.state !== 'closed' || s.id === issue.sprint_id);

    if (disabled) {
        return <span className="block truncate text-xs text-[var(--text-secondary)]">{label}</span>;
    }

    return (
        <Popover open={open} onOpenChange={setOpen}>
            <PopoverTrigger asChild>
                <button
                    type="button"
                    className="flex w-full items-center justify-between gap-1 rounded px-1 py-0.5 text-left text-xs text-[var(--text-secondary)] hover:bg-[var(--bg-subtle)]"
                >
                    <span className="truncate">{label}</span>
                    <ChevronDown className="h-3 w-3 shrink-0 text-[var(--text-muted)]" />
                </button>
            </PopoverTrigger>
            <PopoverContent align="start" className="w-56 p-1">
                <button
                    type="button"
                    onClick={() => {
                        setOpen(false);
                        onSelect(null);
                    }}
                    className="flex w-full items-center justify-between rounded px-2 py-1.5 text-xs hover:bg-[var(--bg-subtle)]"
                >
                    <span>{t('common.none')}</span>
                    {issue.sprint_id === null && <Check className="h-3.5 w-3.5 text-[var(--accent-fg)]" />}
                </button>
                {selectableSprints.map((sp) => (
                    <button
                        key={sp.id}
                        type="button"
                        disabled={sp.state === 'closed'}
                        onClick={() => {
                            setOpen(false);
                            onSelect(sp);
                        }}
                        className="flex w-full items-center justify-between rounded px-2 py-1.5 text-xs hover:bg-[var(--bg-subtle)] disabled:opacity-50"
                    >
                        <span className="truncate">{sp.name}</span>
                        {issue.sprint_id === sp.id && <Check className="h-3.5 w-3.5 text-[var(--accent-fg)]" />}
                    </button>
                ))}
            </PopoverContent>
        </Popover>
    );
}

export function NumericCellEditor({
    value,
    disabled,
    onCommit,
    minutesLabel,
    display,
}: {
    value: number | null;
    disabled: boolean;
    onCommit: (next: number | null) => void;
    minutesLabel?: string;
    display?: string;
}) {
    const [editing, setEditing] = useState(false);
    const [draft, setDraft] = useState(value !== null && value !== undefined ? String(value) : '');

    useEffect(() => {
        setDraft(value !== null && value !== undefined ? String(value) : '');
    }, [value]);

    const commitDraft = () => {
        setEditing(false);
        const trimmed = draft.trim();
        if (trimmed === '') {
            onCommit(null);
            return;
        }
        const parsed = Number(trimmed);
        if (
            Number.isFinite(parsed) &&
            parsed >= 0 &&
            (!minutesLabel || (Number.isInteger(parsed) && parsed <= 2147483647))
        ) {
            onCommit(parsed);
        } else {
            setDraft(value !== null && value !== undefined ? String(value) : '');
        }
    };

    if (disabled) {
        return <span className="font-mono text-xs text-[var(--text-muted)]">{display ?? value ?? '—'}</span>;
    }

    if (!editing) {
        return (
            <button
                type="button"
                onClick={() => {
                    setDraft(value !== null && value !== undefined ? String(value) : '');
                    setEditing(true);
                }}
                className="w-full rounded px-1 py-0.5 text-left font-mono text-xs text-[var(--text-secondary)] hover:bg-[var(--bg-subtle)]"
            >
                {display ?? value ?? '—'}
            </button>
        );
    }

    return (
        <Input
            autoFocus
            type="number"
            aria-label={minutesLabel}
            title={minutesLabel}
            step={minutesLabel ? 1 : 0.5}
            min="0"
            value={draft}
            onChange={(e) => setDraft(e.target.value)}
            onKeyDown={(e) => {
                if (e.key === 'Enter') {
                    e.preventDefault();
                    commitDraft();
                } else if (e.key === 'Escape') {
                    e.preventDefault();
                    setDraft(value !== null && value !== undefined ? String(value) : '');
                    setEditing(false);
                }
            }}
            onBlur={commitDraft}
            className="h-7 px-1.5 font-mono text-xs"
        />
    );
}

function DateCellEditor({
    value,
    disabled,
    onCommit,
}: {
    value: string | null;
    disabled: boolean;
    onCommit: (next: string | null) => void;
}) {
    const { t } = useTranslation();
    const [open, setOpen] = useState(false);
    const [draft, setDraft] = useState(value ? value.slice(0, 10) : '');

    useEffect(() => {
        setDraft(value ? value.slice(0, 10) : '');
    }, [value]);

    if (disabled) {
        return (
            <span className="font-mono text-xs text-[var(--text-secondary)]">{value ? value.slice(0, 10) : '—'}</span>
        );
    }

    return (
        <Popover open={open} onOpenChange={setOpen}>
            <PopoverTrigger asChild>
                <button
                    type="button"
                    className="w-full rounded px-1 py-0.5 text-left font-mono text-xs text-[var(--text-secondary)] hover:bg-[var(--bg-subtle)]"
                >
                    {value ? value.slice(0, 10) : '—'}
                </button>
            </PopoverTrigger>
            <PopoverContent align="start" className="w-56 space-y-2 p-2.5">
                <Input type="date" value={draft} onChange={(e) => setDraft(e.target.value)} className="h-8 text-xs" />
                <div className="flex items-center justify-between gap-2">
                    <Button
                        type="button"
                        variant="ghost"
                        size="sm"
                        className="h-7 px-2 text-xs"
                        onClick={() => {
                            setDraft('');
                            setOpen(false);
                            onCommit(null);
                        }}
                    >
                        <X className="h-3 w-3" />
                        <span>{t('common.none')}</span>
                    </Button>
                    <Button
                        type="button"
                        size="sm"
                        className="h-7 px-2.5 text-xs"
                        onClick={() => {
                            setOpen(false);
                            onCommit(draft || null);
                        }}
                    >
                        {t('common.save')}
                    </Button>
                </div>
            </PopoverContent>
        </Popover>
    );
}

function LabelsCellEditor({
    issue,
    availableLabels,
    disabled,
    onCommit,
}: {
    issue: TableIssueRowDto;
    availableLabels: LabelDto[];
    disabled: boolean;
    onCommit: (nextNames: string[]) => void;
}) {
    const { t } = useTranslation();
    const [open, setOpen] = useState(false);
    const [selected, setSelected] = useState<string[]>(() => issue.labels.map((l) => l.name));
    const [newLabel, setNewLabel] = useState('');

    useEffect(() => {
        if (open) {
            setSelected(issue.labels.map((l) => l.name));
            setNewLabel('');
        }
    }, [open, issue.labels]);

    const allNames = Array.from(new Set([...availableLabels.map((l) => l.name), ...selected]));

    const renderBadges = () =>
        issue.labels.length === 0 ? (
            <span className="text-xs text-[var(--text-muted)]">—</span>
        ) : (
            <div className="flex flex-wrap items-center gap-1 overflow-hidden">
                {issue.labels.slice(0, 2).map((lbl) => (
                    <Badge key={lbl.id || lbl.name} variant="default" className="h-4 px-1.5 text-[10px]">
                        {lbl.name}
                    </Badge>
                ))}
                {issue.labels.length > 2 && (
                    <span className="text-[10px] text-[var(--text-muted)]">+{issue.labels.length - 2}</span>
                )}
            </div>
        );

    if (disabled) return renderBadges();

    const addCustomLabel = () => {
        const trimmed = newLabel.trim();
        if (!trimmed) return;
        if (!selected.includes(trimmed)) {
            setSelected((prev) => [...prev, trimmed]);
        }
        setNewLabel('');
    };

    return (
        <Popover open={open} onOpenChange={setOpen}>
            <PopoverTrigger asChild>
                <button
                    type="button"
                    className="flex w-full items-center rounded px-1 py-0.5 text-left hover:bg-[var(--bg-subtle)]"
                >
                    {renderBadges()}
                </button>
            </PopoverTrigger>
            <PopoverContent align="start" className="w-64 space-y-2.5 p-3">
                <div className="max-h-40 space-y-1.5 overflow-y-auto">
                    {allNames.map((name) => {
                        const checked = selected.includes(name);
                        return (
                            <label key={name} className="flex cursor-pointer items-center gap-2 text-xs">
                                <Checkbox
                                    checked={checked}
                                    onCheckedChange={(val) => {
                                        if (val) setSelected((prev) => [...prev, name]);
                                        else setSelected((prev) => prev.filter((x) => x !== name));
                                    }}
                                />
                                <span className="truncate">{name}</span>
                            </label>
                        );
                    })}
                </div>
                <div className="flex gap-1.5">
                    <Input
                        value={newLabel}
                        onChange={(e) => setNewLabel(e.target.value)}
                        onKeyDown={(e) => {
                            if (e.key === 'Enter') {
                                e.preventDefault();
                                addCustomLabel();
                            }
                        }}
                        placeholder={t('ui.addTagPlaceholder')}
                        className="h-7 text-xs"
                    />
                    <Button
                        type="button"
                        size="sm"
                        variant="outline"
                        className="h-7 px-2 text-xs"
                        onClick={addCustomLabel}
                    >
                        {t('common.add')}
                    </Button>
                </div>
                <div className="flex justify-end gap-1.5">
                    <Button
                        type="button"
                        variant="ghost"
                        size="sm"
                        className="h-7 text-xs"
                        onClick={() => setOpen(false)}
                    >
                        {t('common.cancel')}
                    </Button>
                    <Button
                        type="button"
                        size="sm"
                        className="h-7 text-xs"
                        onClick={() => {
                            setOpen(false);
                            onCommit(selected);
                        }}
                    >
                        {t('common.save')}
                    </Button>
                </div>
            </PopoverContent>
        </Popover>
    );
}

function CustomFieldCellEditor({
    field,
    value,
    users,
    disabled,
    onCommit,
}: {
    field: CustomFieldDto;
    value: unknown;
    users: UserSummary[];
    disabled: boolean;
    onCommit: (next: unknown) => void;
}) {
    const { t } = useTranslation();
    const [open, setOpen] = useState(false);
    const [draft, setDraft] = useState<unknown>(value ?? null);

    useEffect(() => {
        if (open) {
            setDraft(value ?? null);
        }
    }, [open, value]);

    const display = formatCustomFieldDisplay(field, value, users, {
        yes: t('ui.yes'),
        no: t('ui.no'),
    });

    if (disabled) {
        return <span className="block truncate text-xs text-[var(--text-secondary)]">{display}</span>;
    }

    return (
        <Popover open={open} onOpenChange={setOpen}>
            <PopoverTrigger asChild>
                <button
                    type="button"
                    className="block w-full truncate rounded px-1 py-0.5 text-left text-xs text-[var(--text-secondary)] hover:bg-[var(--bg-subtle)]"
                    title={display}
                >
                    {display}
                </button>
            </PopoverTrigger>
            <PopoverContent align="start" className="w-72 space-y-3 p-3">
                <div className="text-xs font-semibold text-[var(--text-primary)]">{field.name}</div>
                <CustomFieldInput field={field} value={draft} users={users} onChange={setDraft} />
                <div className="flex items-center justify-between gap-2">
                    <Button
                        type="button"
                        variant="ghost"
                        size="sm"
                        className="h-7 px-2 text-xs"
                        onClick={() => {
                            setOpen(false);
                            onCommit(null);
                        }}
                    >
                        {t('common.none')}
                    </Button>
                    <div className="flex gap-1.5">
                        <Button
                            type="button"
                            variant="ghost"
                            size="sm"
                            className="h-7 text-xs"
                            onClick={() => setOpen(false)}
                        >
                            {t('common.cancel')}
                        </Button>
                        <Button
                            type="button"
                            size="sm"
                            className="h-7 text-xs"
                            onClick={() => {
                                setOpen(false);
                                onCommit(draft);
                            }}
                        >
                            {t('common.save')}
                        </Button>
                    </div>
                </div>
            </PopoverContent>
        </Popover>
    );
}
