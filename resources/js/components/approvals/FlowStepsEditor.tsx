import { ArrowDown, ArrowUp, Plus, Shield, Trash2, UserCheck, UserPlus, Users, UserSearch } from 'lucide-react';
import { useState } from 'react';
import { MAX_STEPS, newStep, stepProblem, type StepDraft } from '@/components/approvals/flow-draft';
import { isGeneratedStepName } from '@/components/approvals/labels';
import { PersonChip } from '@/components/approvals/PersonChip';
import { Button } from '@/components/ui/button';
import { Command, CommandEmpty, CommandGroup, CommandInput, CommandItem, CommandList } from '@/components/ui/command';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { useTranslation } from '@/i18n';
import type { ApprovalFlowOptions, ApprovalFlowSource, ApprovalRule } from '@/types/approvals';

export type FlowSubject = 'space' | 'project';

type Role = Exclude<ApprovalFlowSource['type'], 'users' | 'groups'>;

const ROLE_ICONS = { submitter_team_lead: UserCheck, subject_admins: Shield, submitter_choice: UserSearch };
const MAX_REVIEWERS = 25;

function useRoleLabels(subject: FlowSubject): Record<Role, string> {
    const { t } = useTranslation();
    return {
        submitter_team_lead: t('approvalFlow.whoTeamLead'),
        subject_admins: subject === 'space' ? t('approvalFlow.whoSpaceAdmins') : t('approvalFlow.whoProjectAdmins'),
        submitter_choice: t('approvalFlow.whoSenderPicks'),
    };
}

const idsOf = (sources: ApprovalFlowSource[], type: 'users' | 'groups') =>
    sources.find((source) => source.type === type)?.ids ?? [];

/** Adds or removes one approver of a step; a source without anyone left disappears. */
function toggled(sources: ApprovalFlowSource[], type: ApprovalFlowSource['type'], id?: number): ApprovalFlowSource[] {
    const others = sources.filter((source) => source.type !== type);
    if (type !== 'users' && type !== 'groups') {
        return others.length < sources.length ? others : [...sources, { type }];
    }
    if (id === undefined) return sources;
    const ids = idsOf(sources, type);
    const next = ids.includes(id) ? ids.filter((other) => other !== id) : [...ids, id];
    return next.length > 0 ? [...others, { type, ids: next }] : others;
}

function ApproverSources({
    sources,
    options,
    subject,
    namedOnly,
    named,
    onChange,
}: {
    sources: ApprovalFlowSource[];
    options: ApprovalFlowOptions;
    subject: FlowSubject;
    namedOnly: boolean;
    /** Names a control after the step it belongs to. */
    named: (label: string) => string;
    onChange: (sources: ApprovalFlowSource[]) => void;
}) {
    const { t } = useTranslation();
    const [open, setOpen] = useState(false);
    const roles = useRoleLabels(subject);
    const users = idsOf(sources, 'users');
    const groups = idsOf(sources, 'groups');
    const pick = (type: ApprovalFlowSource['type'], id?: number) => {
        onChange(toggled(sources, type, id));
        setOpen(false);
    };
    const freeRoles = (Object.keys(roles) as Role[]).filter((role) => !sources.some((source) => source.type === role));
    const addLabel = namedOnly ? t('approvalFlow.addPeople') : t('approvalFlow.addApprover');

    return (
        <div
            className="flex min-w-0 flex-wrap items-center gap-1.5"
            role="group"
            aria-label={named(t('approvalFlow.who'))}
        >
            {sources.map((source) => {
                if (source.type === 'users' || source.type === 'groups') return null;
                const Icon = ROLE_ICONS[source.type];
                const role = source.type;
                return (
                    <PersonChip
                        key={role}
                        name={roles[role]}
                        icon={<Icon className="h-3 w-3 shrink-0" />}
                        onRemove={() => onChange(toggled(sources, role))}
                    />
                );
            })}
            {groups.map((id) => {
                const group = options.groups.find((other) => other.id === id);
                return (
                    <PersonChip
                        key={`group-${id}`}
                        name={group?.name ?? t('approvalFlow.missingGroup')}
                        warning={!group}
                        icon={<Users className="h-3 w-3 shrink-0" />}
                        onRemove={() => onChange(toggled(sources, 'groups', id))}
                    />
                );
            })}
            {users.map((id) => {
                const user = options.users.find((other) => other.id === id);
                return (
                    <PersonChip
                        key={`user-${id}`}
                        name={user?.name ?? t('approvalFlow.missingPerson')}
                        warning={!user}
                        onRemove={() => onChange(toggled(sources, 'users', id))}
                    />
                );
            })}
            <Popover open={open} onOpenChange={setOpen}>
                <PopoverTrigger asChild>
                    <Button
                        type="button"
                        variant="outline"
                        size="sm"
                        className="max-sm:h-11"
                        aria-label={named(addLabel)}
                        data-testid="flow-add-approver"
                    >
                        <UserPlus className="h-3.5 w-3.5" />
                        {addLabel}
                    </Button>
                </PopoverTrigger>
                <PopoverContent align="start" className="w-72 max-w-[calc(100vw-2rem)] p-0">
                    <Command>
                        <CommandInput placeholder={t('approvalFlow.searchApprovers')} />
                        <CommandList>
                            <CommandEmpty>{t('common.noResults')}</CommandEmpty>
                            {!namedOnly && freeRoles.length > 0 && (
                                <CommandGroup heading={t('approvalFlow.roles')}>
                                    {freeRoles.map((role) => {
                                        const Icon = ROLE_ICONS[role];
                                        return (
                                            <CommandItem key={role} value={roles[role]} onSelect={() => pick(role)}>
                                                <Icon className="h-4 w-4 shrink-0 text-[var(--text-muted)]" />
                                                {roles[role]}
                                            </CommandItem>
                                        );
                                    })}
                                </CommandGroup>
                            )}
                            {options.groups.length > groups.length && (
                                <CommandGroup heading={t('approvalFlow.groups')}>
                                    {options.groups
                                        .filter((group) => !groups.includes(group.id))
                                        .map((group) => (
                                            <CommandItem
                                                key={group.id}
                                                value={`${group.name} group-${group.id}`}
                                                onSelect={() => pick('groups', group.id)}
                                            >
                                                <Users className="h-4 w-4 shrink-0 text-[var(--text-muted)]" />
                                                <span className="truncate">{group.name}</span>
                                            </CommandItem>
                                        ))}
                                </CommandGroup>
                            )}
                            <CommandGroup heading={t('approvalFlow.people')}>
                                {options.users
                                    .filter((user) => !users.includes(user.id))
                                    .map((user) => (
                                        <CommandItem
                                            key={user.id}
                                            value={`${user.name} ${user.email} user-${user.id}`}
                                            onSelect={() => pick('users', user.id)}
                                        >
                                            <span className="min-w-0 flex-1">
                                                <span className="block truncate">{user.name}</span>
                                                <span className="block truncate text-[11px] text-[var(--text-muted)]">
                                                    {user.email}
                                                </span>
                                            </span>
                                        </CommandItem>
                                    ))}
                            </CommandGroup>
                        </CommandList>
                    </Command>
                </PopoverContent>
            </Popover>
        </div>
    );
}

/** The steps of a flow. Each step asks two things only: who approves, and how many of them. */
export function FlowStepsEditor({
    steps,
    options,
    subject,
    single = false,
    showProblems,
    onChange,
}: {
    steps: StepDraft[];
    options: ApprovalFlowOptions;
    subject: FlowSubject;
    /** One step that names people or groups, without the controls of a list. */
    single?: boolean;
    showProblems: boolean;
    onChange: (steps: StepDraft[]) => void;
}) {
    const { t } = useTranslation();
    const update = (key: number, patch: Partial<StepDraft>) =>
        onChange(steps.map((step) => (step.key === key ? { ...step, ...patch } : step)));
    const move = (index: number, by: number) => {
        const next = [...steps];
        const [step] = next.splice(index, 1);
        next.splice(index + by, 0, step);
        onChange(next);
    };

    return (
        <div className="space-y-2">
            <ol className="space-y-2">
                {steps.map((step, index) => {
                    const id = `flow-step-${step.key}`;
                    const number = index + 1;
                    const problem = showProblems ? stepProblem(step) : null;
                    const named = (label: string) => (single ? label : t('approvalReview.inStep', { label, number }));
                    return (
                        <li
                            key={step.key}
                            className="min-w-0 space-y-2.5 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-3"
                            data-testid="flow-step"
                        >
                            {!single && (
                                <div className="flex items-center justify-between gap-2">
                                    <p className="min-w-0 truncate text-xs font-semibold text-[var(--text-primary)]">
                                        {t('approvalReview.stepNumber', { number })}
                                        {step.name && !isGeneratedStepName(step.name) ? `: ${step.name}` : ''}
                                    </p>
                                    {steps.length > 1 && (
                                        <div className="flex shrink-0 items-center">
                                            <Button
                                                type="button"
                                                variant="ghost"
                                                size="icon"
                                                className="max-sm:size-11"
                                                disabled={index === 0}
                                                onClick={() => move(index, -1)}
                                                aria-label={t('approvalFlow.moveUp', { number })}
                                            >
                                                <ArrowUp className="h-3.5 w-3.5" />
                                            </Button>
                                            <Button
                                                type="button"
                                                variant="ghost"
                                                size="icon"
                                                className="max-sm:size-11"
                                                disabled={index === steps.length - 1}
                                                onClick={() => move(index, 1)}
                                                aria-label={t('approvalFlow.moveDown', { number })}
                                            >
                                                <ArrowDown className="h-3.5 w-3.5" />
                                            </Button>
                                            <Button
                                                type="button"
                                                variant="ghost"
                                                size="icon"
                                                className="text-[var(--danger-fg)] max-sm:size-11"
                                                onClick={() => onChange(steps.filter((other) => other !== step))}
                                                aria-label={t('approvalFlow.removeStep', { number })}
                                            >
                                                <Trash2 className="h-3.5 w-3.5" />
                                            </Button>
                                        </div>
                                    )}
                                </div>
                            )}
                            <div className="space-y-1.5">
                                <p className="text-xs font-medium text-[var(--text-primary)]" aria-hidden="true">
                                    {t('approvalFlow.who')}
                                </p>
                                <ApproverSources
                                    sources={step.sources}
                                    options={options}
                                    subject={subject}
                                    namedOnly={single}
                                    named={named}
                                    onChange={(sources) => update(step.key, { sources })}
                                />
                            </div>
                            <div className="space-y-1.5">
                                <Label htmlFor={`${id}-rule`} className="text-xs">
                                    {t('approvalFlow.howMany')}
                                </Label>
                                <div className="flex flex-wrap items-center gap-2">
                                    <Select
                                        value={step.rule.mode}
                                        onValueChange={(mode) =>
                                            update(step.key, {
                                                rule: {
                                                    mode: mode as ApprovalRule,
                                                    count: mode === 'quorum' ? Math.max(2, step.rule.count) : 1,
                                                },
                                            })
                                        }
                                    >
                                        <SelectTrigger
                                            id={`${id}-rule`}
                                            className="w-full max-sm:h-11 sm:w-60"
                                            aria-label={named(t('approvalFlow.howMany'))}
                                        >
                                            <SelectValue />
                                        </SelectTrigger>
                                        <SelectContent>
                                            <SelectItem value="all">{t('approvalReview.ruleAll')}</SelectItem>
                                            <SelectItem value="any">{t('approvalReview.ruleAny')}</SelectItem>
                                            <SelectItem value="quorum">{t('governanceHub.ruleSetNumber')}</SelectItem>
                                        </SelectContent>
                                    </Select>
                                    {step.rule.mode === 'quorum' && (
                                        <Input
                                            type="number"
                                            min={1}
                                            max={MAX_REVIEWERS}
                                            className="w-20 max-sm:h-11"
                                            value={step.rule.count || ''}
                                            onChange={(event) =>
                                                update(step.key, {
                                                    rule: {
                                                        mode: 'quorum',
                                                        count: Math.min(
                                                            MAX_REVIEWERS,
                                                            Math.max(0, Number.parseInt(event.target.value, 10) || 0),
                                                        ),
                                                    },
                                                })
                                            }
                                            aria-label={named(t('governanceHub.requiredCountLabel'))}
                                        />
                                    )}
                                </div>
                            </div>
                            {problem && (
                                <p className="text-xs text-[var(--danger-fg)]" role="alert">
                                    {problem === 'nobody'
                                        ? t('approvalFlow.problemNobody')
                                        : problem === 'no_count'
                                          ? t('approvalFlow.problemNoCount')
                                          : t('approvalFlow.problemTooFew')}
                                </p>
                            )}
                        </li>
                    );
                })}
            </ol>
            {!single && steps.length < MAX_STEPS && (
                <Button
                    type="button"
                    variant="outline"
                    size="sm"
                    className="max-sm:h-11"
                    onClick={() => onChange([...steps, newStep()])}
                    data-testid="flow-add-step"
                >
                    <Plus className="h-3.5 w-3.5" />
                    {t('approvalFlow.addStep')}
                </Button>
            )}
        </div>
    );
}
