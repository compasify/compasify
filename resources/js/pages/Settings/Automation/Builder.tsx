import { Head, Link, router } from '@inertiajs/react';
import { ArrowDown, ArrowLeft, GitBranch, Play, Plus, ShieldCheck, Trash2, Zap } from 'lucide-react';
import { type ReactNode, useState } from 'react';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Textarea } from '@/components/ui/textarea';
import { useTranslation } from '@/i18n';
import { AppShell } from '@/layouts/AppShell';
import { ProjectLayout } from '@/layouts/ProjectLayout';
import type { UserSummary } from '@/types/auth';
import type { PriorityDto, StatusDto } from '@/types/issue';
import type { AutomationRuleDto } from '@/types/m4';
import type { GroupDto, Project, ProjectRole } from '@/types/org';

interface BuilderMetadata {
    statuses: StatusDto[];
    priorities: PriorityDto[];
    projects: Project[];
    groups: GroupDto[];
    roles: ProjectRole[];
    users: UserSummary[];
}

function asStr(val: unknown, fallback = ''): string {
    if (typeof val === 'string') return val;
    if (typeof val === 'number' || typeof val === 'boolean') return String(val);
    return fallback;
}

function Wrapper({ project, children }: { project: Project | null; children: ReactNode }) {
    if (project) {
        return <ProjectLayout project={project}>{children}</ProjectLayout>;
    }
    return (
        <AppShell>
            <div className="mx-auto max-w-5xl p-6">{children}</div>
        </AppShell>
    );
}

export default function AutomationBuilder({
    project,
    rule,
    metadata,
}: {
    project: Project | null;
    rule: AutomationRuleDto | null;
    metadata: BuilderMetadata;
}) {
    const { t } = useTranslation();
    const basePath = project ? `/projects/${project.id}/automation` : '/admin/automation';

    const [name, setName] = useState(rule?.name ?? '');
    const [description, setDescription] = useState(rule?.description ?? '');
    const [triggerType, setTriggerType] = useState(rule?.trigger_type ?? 'issue_created');
    const [cronExpr, setCronExpr] = useState(asStr(rule?.trigger_config?.cron, '0 * * * *'));
    const [scheduledJql, setScheduledJql] = useState(asStr(rule?.trigger_config?.jql, ''));
    const [transitionToStatusId, setTransitionToStatusId] = useState(asStr(rule?.trigger_config?.to_status_id, 'any'));
    const [conditions, setConditions] = useState<Record<string, unknown>[]>(
        (rule?.rule_tree?.conditions as Record<string, unknown>[]) ?? [],
    );
    const [branches, setBranches] = useState<Record<string, unknown>[]>(
        (rule?.rule_tree?.branches as Record<string, unknown>[]) ?? [],
    );
    const [actions, setActions] = useState<Record<string, unknown>[]>(
        (rule?.rule_tree?.actions as Record<string, unknown>[]) ?? [
            { type: 'add_comment', body: 'Automated rule ran for {{issue.key}}.' },
        ],
    );
    const [saving, setSaving] = useState(false);

    const addCondition = () => {
        setConditions((prev) => [...prev, { type: 'jql', jql: 'statusCategory != Done' }]);
    };

    const addBranch = () => {
        setBranches((prev) => [
            ...prev,
            {
                relation: 'sub_tasks',
                conditions: [],
                actions: [{ type: 'transition_issue', status_name: 'Done' }],
            },
        ]);
    };

    const addAction = () => {
        setActions((prev) => [...prev, { type: 'add_comment', body: 'Updated by Compasify Automation.' }]);
    };

    const submitRule = (e: React.FormEvent) => {
        e.preventDefault();
        setSaving(true);
        const triggerConfig: Record<string, unknown> = {};
        if (triggerType === 'scheduled') {
            triggerConfig.cron = cronExpr;
            if (scheduledJql.trim()) triggerConfig.jql = scheduledJql.trim();
        }
        if (triggerType === 'issue_transitioned' && transitionToStatusId !== 'any') {
            triggerConfig.to_status_id = Number(transitionToStatusId);
        }

        const payload = {
            name: name.trim() || 'Untitled Automation Rule',
            description: description.trim() || null,
            project_id: project?.id ?? null,
            trigger_type: triggerType,
            trigger_config: triggerConfig,
            rule_tree: {
                conditions,
                branches,
                actions,
            },
        };

        if (rule) {
            router.patch(`${basePath}/${rule.id}`, payload as never, {
                onFinish: () => setSaving(false),
                onSuccess: () => router.visit(basePath),
            });
        } else {
            router.post(basePath, payload as never, {
                onFinish: () => setSaving(false),
            });
        }
    };

    return (
        <Wrapper project={project}>
            <Head title={rule ? t('m4.automation.editRule') : t('m4.automation.createRule')} />
            <form onSubmit={submitRule} className="space-y-5" data-testid="automation-builder">
                <div className="flex flex-wrap items-center justify-between gap-3">
                    <div className="flex items-center gap-3">
                        <Button variant="outline" size="sm" asChild>
                            <Link href={basePath}>
                                <ArrowLeft className="mr-1.5 h-3.5 w-3.5" />
                                {t('common.cancel')}
                            </Link>
                        </Button>
                        <h1 className="text-xl font-bold text-[var(--text-primary)]">
                            {rule ? t('m4.automation.editRule') : t('m4.automation.createRule')}
                        </h1>
                    </div>
                    <Button type="submit" disabled={saving} data-testid="save-automation-rule-btn">
                        {t('m4.automation.saveRule')}
                    </Button>
                </div>

                <Card>
                    <CardContent className="grid gap-4 pt-5 sm:grid-cols-2">
                        <div className="space-y-1.5">
                            <Label>{t('m4.automation.ruleName')}</Label>
                            <Input
                                required
                                value={name}
                                onChange={(e) => setName(e.target.value)}
                                placeholder="e.g. Auto-assign High Priority Bugs"
                                data-testid="automation-name-input"
                            />
                        </div>
                        <div className="space-y-1.5">
                            <Label>{t('m4.automation.description')}</Label>
                            <Input
                                value={description}
                                onChange={(e) => setDescription(e.target.value)}
                                placeholder="Optional description..."
                            />
                        </div>
                    </CardContent>
                </Card>

                {/* Step 1: WHEN TRIGGER */}
                <Card className="border-l-4 border-l-[#0C66E4]">
                    <CardHeader className="pb-2">
                        <CardTitle className="flex items-center gap-2 text-sm">
                            <Zap className="h-4 w-4 text-[#0C66E4]" />
                            <span>1. {t('m4.automation.trigger')}</span>
                        </CardTitle>
                    </CardHeader>
                    <CardContent className="space-y-3">
                        <Select value={triggerType} onValueChange={setTriggerType}>
                            <SelectTrigger data-testid="automation-trigger-select">
                                <SelectValue />
                            </SelectTrigger>
                            <SelectContent>
                                <SelectItem value="issue_created">Issue Created</SelectItem>
                                <SelectItem value="issue_transitioned">Issue Transitioned</SelectItem>
                                <SelectItem value="field_value_changed">Field Value Changed</SelectItem>
                                <SelectItem value="comment_added">Comment Added</SelectItem>
                                <SelectItem value="sprint_started">Sprint Started</SelectItem>
                                <SelectItem value="sprint_completed">Sprint Completed</SelectItem>
                                <SelectItem value="scheduled">Scheduled (Cron + JQL)</SelectItem>
                                <SelectItem value="incoming_webhook">Incoming Webhook</SelectItem>
                            </SelectContent>
                        </Select>

                        {triggerType === 'issue_transitioned' && (
                            <div className="space-y-1">
                                <Label className="text-xs">Target Status Filter</Label>
                                <Select value={transitionToStatusId} onValueChange={setTransitionToStatusId}>
                                    <SelectTrigger>
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        <SelectItem value="any">Any status</SelectItem>
                                        {metadata.statuses.map((st) => (
                                            <SelectItem key={st.id} value={String(st.id)}>
                                                {st.name}
                                            </SelectItem>
                                        ))}
                                    </SelectContent>
                                </Select>
                            </div>
                        )}

                        {triggerType === 'scheduled' && (
                            <div className="grid gap-3 sm:grid-cols-2">
                                <div className="space-y-1">
                                    <Label className="text-xs">Cron Expression</Label>
                                    <Input value={cronExpr} onChange={(e) => setCronExpr(e.target.value)} />
                                </div>
                                <div className="space-y-1">
                                    <Label className="text-xs">JQL Issue Scope (optional)</Label>
                                    <Input
                                        value={scheduledJql}
                                        onChange={(e) => setScheduledJql(e.target.value)}
                                        placeholder="statusCategory != Done"
                                    />
                                </div>
                            </div>
                        )}

                        {rule?.webhook_token && (
                            <div className="rounded bg-[var(--bg-surface)] p-2.5 text-xs font-mono">
                                {t('m4.automation.webhookUrl')}: /api/v1/automation/webhooks/{rule.webhook_token}
                            </div>
                        )}
                    </CardContent>
                </Card>

                <div className="flex justify-center">
                    <ArrowDown className="h-4 w-4 text-[var(--text-muted)]" />
                </div>

                {/* Step 2: IF CONDITION */}
                <Card className="border-l-4 border-l-amber-500">
                    <CardHeader className="flex flex-row items-center justify-between pb-2">
                        <CardTitle className="flex items-center gap-2 text-sm">
                            <ShieldCheck className="h-4 w-4 text-amber-500" />
                            <span>2. {t('m4.automation.conditions')}</span>
                        </CardTitle>
                        <Button type="button" variant="outline" size="sm" onClick={addCondition}>
                            <Plus className="mr-1 h-3.5 w-3.5" />
                            {t('m4.automation.addCondition')}
                        </Button>
                    </CardHeader>
                    <CardContent className="space-y-3">
                        {conditions.length === 0 ? (
                            <p className="text-xs text-[var(--text-muted)]">
                                No conditions configured — runs on every matching trigger.
                            </p>
                        ) : (
                            conditions.map((cond, idx) => (
                                <div
                                    key={idx}
                                    className="rounded-md border border-[var(--border-default)] p-3 space-y-2.5"
                                >
                                    <div className="flex items-center justify-between gap-2">
                                        <Select
                                            value={asStr(cond.type, 'jql')}
                                            onValueChange={(v) => {
                                                const next = [...conditions];
                                                next[idx] =
                                                    v === 'jql'
                                                        ? { type: 'jql', jql: '' }
                                                        : v === 'issue_fields'
                                                          ? {
                                                                type: 'issue_fields',
                                                                field: 'priority',
                                                                operator: 'eq',
                                                                value: 'High',
                                                            }
                                                          : v === 'user_condition'
                                                            ? {
                                                                  type: 'user_condition',
                                                                  user_field: 'actor',
                                                                  check: 'not_empty',
                                                              }
                                                            : {
                                                                  type: 'related_issues',
                                                                  relation: 'sub_tasks',
                                                                  match: 'all',
                                                                  jql: 'statusCategory = Done',
                                                              };
                                                setConditions(next);
                                            }}
                                        >
                                            <SelectTrigger className="w-56 h-8 text-xs">
                                                <SelectValue />
                                            </SelectTrigger>
                                            <SelectContent>
                                                <SelectItem value="jql">JQL Condition</SelectItem>
                                                <SelectItem value="issue_fields">Issue Fields Condition</SelectItem>
                                                <SelectItem value="user_condition">User Condition</SelectItem>
                                                <SelectItem value="related_issues">Related Issues Condition</SelectItem>
                                            </SelectContent>
                                        </Select>
                                        <Button
                                            type="button"
                                            variant="ghost"
                                            size="icon"
                                            onClick={() => setConditions(conditions.filter((_, i) => i !== idx))}
                                        >
                                            <Trash2 className="h-3.5 w-3.5 text-[var(--danger-fg)]" />
                                        </Button>
                                    </div>

                                    {cond.type === 'jql' && (
                                        <Input
                                            value={asStr(cond.jql)}
                                            onChange={(e) => {
                                                const next = [...conditions];
                                                next[idx] = { ...cond, jql: e.target.value };
                                                setConditions(next);
                                            }}
                                            placeholder="priority = High AND statusCategory != Done"
                                            className="font-mono text-xs"
                                        />
                                    )}

                                    {cond.type === 'issue_fields' && (
                                        <div className="grid gap-2 sm:grid-cols-3">
                                            <Input
                                                value={asStr(cond.field, 'priority')}
                                                onChange={(e) => {
                                                    const next = [...conditions];
                                                    next[idx] = { ...cond, field: e.target.value };
                                                    setConditions(next);
                                                }}
                                                placeholder="Field (priority, status, labels...)"
                                                className="text-xs"
                                            />
                                            <Select
                                                value={asStr(cond.operator, 'eq')}
                                                onValueChange={(v) => {
                                                    const next = [...conditions];
                                                    next[idx] = { ...cond, operator: v };
                                                    setConditions(next);
                                                }}
                                            >
                                                <SelectTrigger className="h-8 text-xs">
                                                    <SelectValue />
                                                </SelectTrigger>
                                                <SelectContent>
                                                    <SelectItem value="eq">Equals</SelectItem>
                                                    <SelectItem value="ne">Not Equals</SelectItem>
                                                    <SelectItem value="contains">Contains</SelectItem>
                                                    <SelectItem value="gt">Greater Than</SelectItem>
                                                    <SelectItem value="lt">Less Than</SelectItem>
                                                    <SelectItem value="is_empty">Is Empty</SelectItem>
                                                    <SelectItem value="not_empty">Not Empty</SelectItem>
                                                </SelectContent>
                                            </Select>
                                            <Input
                                                value={asStr(cond.value)}
                                                onChange={(e) => {
                                                    const next = [...conditions];
                                                    next[idx] = { ...cond, value: e.target.value };
                                                    setConditions(next);
                                                }}
                                                placeholder="Value"
                                                className="text-xs"
                                            />
                                        </div>
                                    )}

                                    {cond.type === 'user_condition' && (
                                        <div className="grid gap-2 sm:grid-cols-3">
                                            <Select
                                                value={asStr(cond.user_field, 'actor')}
                                                onValueChange={(v) => {
                                                    const next = [...conditions];
                                                    next[idx] = { ...cond, user_field: v };
                                                    setConditions(next);
                                                }}
                                            >
                                                <SelectTrigger className="h-8 text-xs">
                                                    <SelectValue />
                                                </SelectTrigger>
                                                <SelectContent>
                                                    <SelectItem value="actor">Trigger Actor</SelectItem>
                                                    <SelectItem value="assignee">Issue Assignee</SelectItem>
                                                    <SelectItem value="reporter">Issue Reporter</SelectItem>
                                                </SelectContent>
                                            </Select>
                                            <Select
                                                value={asStr(cond.check, 'not_empty')}
                                                onValueChange={(v) => {
                                                    const next = [...conditions];
                                                    next[idx] = { ...cond, check: v };
                                                    setConditions(next);
                                                }}
                                            >
                                                <SelectTrigger className="h-8 text-xs">
                                                    <SelectValue />
                                                </SelectTrigger>
                                                <SelectContent>
                                                    <SelectItem value="not_empty">Is not empty</SelectItem>
                                                    <SelectItem value="is_empty">Is empty</SelectItem>
                                                    <SelectItem value="is_user">Is specific user</SelectItem>
                                                    <SelectItem value="in_group">Is in group</SelectItem>
                                                    <SelectItem value="in_role">Is in project role</SelectItem>
                                                </SelectContent>
                                            </Select>
                                            {cond.check === 'is_user' && (
                                                <Select
                                                    value={asStr(cond.target_id)}
                                                    onValueChange={(v) => {
                                                        const next = [...conditions];
                                                        next[idx] = { ...cond, target_id: Number(v) };
                                                        setConditions(next);
                                                    }}
                                                >
                                                    <SelectTrigger className="h-8 text-xs">
                                                        <SelectValue placeholder="Select user" />
                                                    </SelectTrigger>
                                                    <SelectContent>
                                                        {metadata.users.map((u) => (
                                                            <SelectItem key={u.id} value={String(u.id)}>
                                                                {u.name}
                                                            </SelectItem>
                                                        ))}
                                                    </SelectContent>
                                                </Select>
                                            )}
                                            {cond.check === 'in_group' && (
                                                <Select
                                                    value={asStr(cond.target_id)}
                                                    onValueChange={(v) => {
                                                        const next = [...conditions];
                                                        next[idx] = { ...cond, target_id: Number(v) };
                                                        setConditions(next);
                                                    }}
                                                >
                                                    <SelectTrigger className="h-8 text-xs">
                                                        <SelectValue placeholder="Select group" />
                                                    </SelectTrigger>
                                                    <SelectContent>
                                                        {metadata.groups.map((g) => (
                                                            <SelectItem key={g.id} value={String(g.id)}>
                                                                {g.name}
                                                            </SelectItem>
                                                        ))}
                                                    </SelectContent>
                                                </Select>
                                            )}
                                            {cond.check === 'in_role' && (
                                                <Select
                                                    value={asStr(cond.target_id)}
                                                    onValueChange={(v) => {
                                                        const next = [...conditions];
                                                        next[idx] = { ...cond, target_id: Number(v) };
                                                        setConditions(next);
                                                    }}
                                                >
                                                    <SelectTrigger className="h-8 text-xs">
                                                        <SelectValue placeholder="Select role" />
                                                    </SelectTrigger>
                                                    <SelectContent>
                                                        {metadata.roles.map((r) => (
                                                            <SelectItem key={r.id} value={String(r.id)}>
                                                                {r.name}
                                                            </SelectItem>
                                                        ))}
                                                    </SelectContent>
                                                </Select>
                                            )}
                                        </div>
                                    )}

                                    {cond.type === 'related_issues' && (
                                        <div className="grid gap-2 sm:grid-cols-3">
                                            <Select
                                                value={asStr(cond.relation, 'sub_tasks')}
                                                onValueChange={(v) => {
                                                    const next = [...conditions];
                                                    next[idx] = { ...cond, relation: v };
                                                    setConditions(next);
                                                }}
                                            >
                                                <SelectTrigger className="h-8 text-xs">
                                                    <SelectValue />
                                                </SelectTrigger>
                                                <SelectContent>
                                                    <SelectItem value="sub_tasks">Sub-tasks</SelectItem>
                                                    <SelectItem value="parent">Parent</SelectItem>
                                                    <SelectItem value="epic_stories">Epic Stories</SelectItem>
                                                    <SelectItem value="linked_issues">Linked Issues</SelectItem>
                                                </SelectContent>
                                            </Select>
                                            <Select
                                                value={asStr(cond.match, 'all')}
                                                onValueChange={(v) => {
                                                    const next = [...conditions];
                                                    next[idx] = { ...cond, match: v };
                                                    setConditions(next);
                                                }}
                                            >
                                                <SelectTrigger className="h-8 text-xs">
                                                    <SelectValue />
                                                </SelectTrigger>
                                                <SelectContent>
                                                    <SelectItem value="all">All match</SelectItem>
                                                    <SelectItem value="any">Any match</SelectItem>
                                                    <SelectItem value="none">None match</SelectItem>
                                                    <SelectItem value="exists">Exists</SelectItem>
                                                </SelectContent>
                                            </Select>
                                            <Input
                                                value={asStr(cond.jql)}
                                                onChange={(e) => {
                                                    const next = [...conditions];
                                                    next[idx] = { ...cond, jql: e.target.value };
                                                    setConditions(next);
                                                }}
                                                placeholder="JQL (e.g. statusCategory = Done)"
                                                className="font-mono text-xs"
                                            />
                                        </div>
                                    )}
                                </div>
                            ))
                        )}
                    </CardContent>
                </Card>

                <div className="flex justify-center">
                    <ArrowDown className="h-4 w-4 text-[var(--text-muted)]" />
                </div>

                {/* Step 3: BRANCH RELATED ISSUES */}
                <Card className="border-l-4 border-l-purple-500">
                    <CardHeader className="flex flex-row items-center justify-between pb-2">
                        <CardTitle className="flex items-center gap-2 text-sm">
                            <GitBranch className="h-4 w-4 text-purple-500" />
                            <span>3. {t('m4.automation.branches')}</span>
                        </CardTitle>
                        <Button type="button" variant="outline" size="sm" onClick={addBranch}>
                            <Plus className="mr-1 h-3.5 w-3.5" />
                            {t('m4.automation.addBranch')}
                        </Button>
                    </CardHeader>
                    <CardContent className="space-y-3">
                        {branches.length === 0 ? (
                            <p className="text-xs text-[var(--text-muted)]">
                                Optional: branch actions onto Parent, Sub-tasks, Epic Stories, or Linked Issues.
                            </p>
                        ) : (
                            branches.map((br, idx) => (
                                <div
                                    key={idx}
                                    className="rounded-md border border-[var(--border-default)] p-3 space-y-2"
                                >
                                    <div className="flex items-center justify-between">
                                        <Select
                                            value={asStr(br.relation, 'sub_tasks')}
                                            onValueChange={(v) => {
                                                const next = [...branches];
                                                next[idx] = { ...br, relation: v };
                                                setBranches(next);
                                            }}
                                        >
                                            <SelectTrigger className="w-56 h-8 text-xs">
                                                <SelectValue />
                                            </SelectTrigger>
                                            <SelectContent>
                                                <SelectItem value="parent">For Parent Issue</SelectItem>
                                                <SelectItem value="sub_tasks">For All Sub-tasks</SelectItem>
                                                <SelectItem value="epic_stories">For Stories in Epic</SelectItem>
                                                <SelectItem value="linked_issues">For Linked Issues</SelectItem>
                                            </SelectContent>
                                        </Select>
                                        <Button
                                            type="button"
                                            variant="ghost"
                                            size="icon"
                                            onClick={() => setBranches(branches.filter((_, i) => i !== idx))}
                                        >
                                            <Trash2 className="h-3.5 w-3.5 text-[var(--danger-fg)]" />
                                        </Button>
                                    </div>
                                    {(() => {
                                        const brConds = (br.conditions as Record<string, unknown>[] | undefined) ?? [];
                                        const brActions = (br.actions as Record<string, unknown>[] | undefined) ?? [
                                            { type: 'transition_issue', status_name: 'Done' },
                                        ];
                                        const firstAct = brActions[0] ?? {
                                            type: 'transition_issue',
                                            status_name: 'Done',
                                        };
                                        const firstCond = brConds[0];
                                        return (
                                            <div className="space-y-2 border-t border-[var(--border-subtle)] pt-2">
                                                <Input
                                                    value={asStr(firstCond?.jql)}
                                                    onChange={(e) => {
                                                        const next = [...branches];
                                                        const val = e.target.value;
                                                        next[idx] = {
                                                            ...br,
                                                            conditions: val.trim() ? [{ type: 'jql', jql: val }] : [],
                                                        };
                                                        setBranches(next);
                                                    }}
                                                    placeholder="Optional JQL filter for branch issues (e.g. statusCategory != Done)"
                                                    className="font-mono text-xs"
                                                />
                                                <div className="grid gap-2 sm:grid-cols-2">
                                                    <Select
                                                        value={asStr(firstAct.type, 'transition_issue')}
                                                        onValueChange={(v) => {
                                                            const next = [...branches];
                                                            const nextAct =
                                                                v === 'add_comment'
                                                                    ? {
                                                                          type: 'add_comment',
                                                                          body: 'Related issue {{issue.key}} updated.',
                                                                      }
                                                                    : v === 'edit_issue'
                                                                      ? {
                                                                            type: 'edit_issue',
                                                                            fields: { priority: 'High' },
                                                                        }
                                                                      : {
                                                                            type: 'transition_issue',
                                                                            status_name: 'Done',
                                                                        };
                                                            next[idx] = { ...br, actions: [nextAct] };
                                                            setBranches(next);
                                                        }}
                                                    >
                                                        <SelectTrigger className="h-8 text-xs">
                                                            <SelectValue />
                                                        </SelectTrigger>
                                                        <SelectContent>
                                                            <SelectItem value="transition_issue">
                                                                Branch: Transition Issue
                                                            </SelectItem>
                                                            <SelectItem value="add_comment">
                                                                Branch: Add Comment
                                                            </SelectItem>
                                                            <SelectItem value="edit_issue">
                                                                Branch: Edit Priority
                                                            </SelectItem>
                                                        </SelectContent>
                                                    </Select>

                                                    {firstAct.type === 'transition_issue' && (
                                                        <Select
                                                            value={asStr(firstAct.status_name, 'Done')}
                                                            onValueChange={(v) => {
                                                                const next = [...branches];
                                                                next[idx] = {
                                                                    ...br,
                                                                    actions: [{ ...firstAct, status_name: v }],
                                                                };
                                                                setBranches(next);
                                                            }}
                                                        >
                                                            <SelectTrigger className="h-8 text-xs">
                                                                <SelectValue placeholder="Target status" />
                                                            </SelectTrigger>
                                                            <SelectContent>
                                                                {metadata.statuses.map((st) => (
                                                                    <SelectItem key={st.id} value={st.name}>
                                                                        {st.name}
                                                                    </SelectItem>
                                                                ))}
                                                            </SelectContent>
                                                        </Select>
                                                    )}

                                                    {firstAct.type === 'add_comment' && (
                                                        <Input
                                                            value={asStr(firstAct.body)}
                                                            onChange={(e) => {
                                                                const next = [...branches];
                                                                next[idx] = {
                                                                    ...br,
                                                                    actions: [{ ...firstAct, body: e.target.value }],
                                                                };
                                                                setBranches(next);
                                                            }}
                                                            placeholder="Comment text..."
                                                            className="text-xs"
                                                        />
                                                    )}

                                                    {firstAct.type === 'edit_issue' && (
                                                        <Select
                                                            value={asStr(
                                                                (firstAct.fields as Record<string, unknown> | undefined)
                                                                    ?.priority,
                                                                'High',
                                                            )}
                                                            onValueChange={(v) => {
                                                                const next = [...branches];
                                                                next[idx] = {
                                                                    ...br,
                                                                    actions: [{ ...firstAct, fields: { priority: v } }],
                                                                };
                                                                setBranches(next);
                                                            }}
                                                        >
                                                            <SelectTrigger className="h-8 text-xs">
                                                                <SelectValue />
                                                            </SelectTrigger>
                                                            <SelectContent>
                                                                {metadata.priorities.map((pr) => (
                                                                    <SelectItem key={pr.id} value={pr.name}>
                                                                        {pr.name}
                                                                    </SelectItem>
                                                                ))}
                                                            </SelectContent>
                                                        </Select>
                                                    )}
                                                </div>
                                            </div>
                                        );
                                    })()}
                                </div>
                            ))
                        )}
                    </CardContent>
                </Card>

                <div className="flex justify-center">
                    <ArrowDown className="h-4 w-4 text-[var(--text-muted)]" />
                </div>

                {/* Step 4: THEN ACTION */}
                <Card className="border-l-4 border-l-emerald-600">
                    <CardHeader className="flex flex-row items-center justify-between pb-2">
                        <CardTitle className="flex items-center gap-2 text-sm">
                            <Play className="h-4 w-4 text-emerald-600" />
                            <span>4. {t('m4.automation.actions')}</span>
                        </CardTitle>
                        <Button type="button" variant="outline" size="sm" onClick={addAction}>
                            <Plus className="mr-1 h-3.5 w-3.5" />
                            {t('m4.automation.addAction')}
                        </Button>
                    </CardHeader>
                    <CardContent className="space-y-3">
                        {actions.map((act, idx) => (
                            <div key={idx} className="rounded-md border border-[var(--border-default)] p-3 space-y-2.5">
                                <div className="flex items-center justify-between gap-2">
                                    <Select
                                        value={asStr(act.type, 'add_comment')}
                                        onValueChange={(v) => {
                                            const next = [...actions];
                                            next[idx] =
                                                v === 'assign'
                                                    ? {
                                                          type: 'assign',
                                                          mode: 'round_robin',
                                                          candidate_user_ids: metadata.users.map((u) => u.id),
                                                      }
                                                    : v === 'transition_issue'
                                                      ? { type: 'transition_issue', status_name: 'In Progress' }
                                                      : v === 'edit_issue'
                                                        ? { type: 'edit_issue', fields: { priority: 'High' } }
                                                        : v === 'create_subtasks'
                                                          ? {
                                                                type: 'create_subtasks',
                                                                subtasks: [{ summary: 'Sub-task for {{issue.key}}' }],
                                                            }
                                                          : v === 'send_email'
                                                            ? {
                                                                  type: 'send_email',
                                                                  to: 'assignee',
                                                                  subject: 'Update on {{issue.key}}',
                                                                  body: 'Automated alert.',
                                                              }
                                                            : v === 'send_webhook'
                                                              ? {
                                                                    type: 'send_webhook',
                                                                    channel_type: 'http',
                                                                    url: 'https://example.com/hook',
                                                                    message: '{{issue.key}} updated',
                                                                }
                                                              : {
                                                                    type: 'add_comment',
                                                                    body: 'Automated comment on {{issue.key}}.',
                                                                };
                                            setActions(next);
                                        }}
                                    >
                                        <SelectTrigger className="w-56 h-8 text-xs">
                                            <SelectValue />
                                        </SelectTrigger>
                                        <SelectContent>
                                            <SelectItem value="edit_issue">Edit Issue</SelectItem>
                                            <SelectItem value="transition_issue">Transition Issue</SelectItem>
                                            <SelectItem value="assign">
                                                Assign Issue (Specific / Round-Robin / Balanced)
                                            </SelectItem>
                                            <SelectItem value="create_subtasks">Create Sub-tasks</SelectItem>
                                            <SelectItem value="add_comment">Add Comment</SelectItem>
                                            <SelectItem value="send_email">Send Email</SelectItem>
                                            <SelectItem value="send_webhook">Send Webhook / Slack / Discord</SelectItem>
                                        </SelectContent>
                                    </Select>
                                    <Button
                                        type="button"
                                        variant="ghost"
                                        size="icon"
                                        onClick={() => setActions(actions.filter((_, i) => i !== idx))}
                                    >
                                        <Trash2 className="h-3.5 w-3.5 text-[var(--danger-fg)]" />
                                    </Button>
                                </div>

                                {act.type === 'add_comment' && (
                                    <Textarea
                                        rows={2}
                                        value={asStr(act.body)}
                                        onChange={(e) => {
                                            const next = [...actions];
                                            next[idx] = { ...act, body: e.target.value };
                                            setActions(next);
                                        }}
                                        className="text-xs"
                                    />
                                )}

                                {act.type === 'transition_issue' && (
                                    <Select
                                        value={asStr(act.status_name)}
                                        onValueChange={(v) => {
                                            const next = [...actions];
                                            next[idx] = { ...act, status_name: v };
                                            setActions(next);
                                        }}
                                    >
                                        <SelectTrigger className="h-8 text-xs">
                                            <SelectValue placeholder="Target status" />
                                        </SelectTrigger>
                                        <SelectContent>
                                            {metadata.statuses.map((st) => (
                                                <SelectItem key={st.id} value={st.name}>
                                                    {st.name}
                                                </SelectItem>
                                            ))}
                                        </SelectContent>
                                    </Select>
                                )}

                                {act.type === 'assign' && (
                                    <div className="grid gap-2 sm:grid-cols-2">
                                        <Select
                                            value={asStr(act.mode, 'round_robin')}
                                            onValueChange={(v) => {
                                                const next = [...actions];
                                                next[idx] = { ...act, mode: v };
                                                setActions(next);
                                            }}
                                        >
                                            <SelectTrigger className="h-8 text-xs">
                                                <SelectValue />
                                            </SelectTrigger>
                                            <SelectContent>
                                                <SelectItem value="specific">Specific user</SelectItem>
                                                <SelectItem value="round_robin">Round-robin</SelectItem>
                                                <SelectItem value="balanced_workload">Balanced workload</SelectItem>
                                            </SelectContent>
                                        </Select>
                                        {act.mode === 'specific' && (
                                            <Select
                                                value={asStr(act.user_id)}
                                                onValueChange={(v) => {
                                                    const next = [...actions];
                                                    next[idx] = { ...act, user_id: Number(v) };
                                                    setActions(next);
                                                }}
                                            >
                                                <SelectTrigger className="h-8 text-xs">
                                                    <SelectValue placeholder="Select user" />
                                                </SelectTrigger>
                                                <SelectContent>
                                                    {metadata.users.map((u) => (
                                                        <SelectItem key={u.id} value={String(u.id)}>
                                                            {u.name}
                                                        </SelectItem>
                                                    ))}
                                                </SelectContent>
                                            </Select>
                                        )}
                                    </div>
                                )}

                                {act.type === 'edit_issue' &&
                                    (() => {
                                        const fieldsObj = (act.fields as Record<string, unknown> | undefined) ?? {};
                                        const labelsVal = Array.isArray(fieldsObj.labels)
                                            ? (fieldsObj.labels as unknown[])
                                                  .map((l) => asStr(l))
                                                  .filter(Boolean)
                                                  .join(', ')
                                            : '';
                                        return (
                                            <div className="grid gap-2 sm:grid-cols-3">
                                                <Input
                                                    value={asStr(fieldsObj.summary)}
                                                    onChange={(e) => {
                                                        const next = [...actions];
                                                        const updatedFields = { ...fieldsObj };
                                                        if (e.target.value) {
                                                            updatedFields.summary = e.target.value;
                                                        } else {
                                                            delete updatedFields.summary;
                                                        }
                                                        next[idx] = { ...act, fields: updatedFields };
                                                        setActions(next);
                                                    }}
                                                    placeholder="Summary template (optional)"
                                                    className="text-xs"
                                                />
                                                <Select
                                                    value={asStr(fieldsObj.priority, 'unchanged')}
                                                    onValueChange={(v) => {
                                                        const next = [...actions];
                                                        const updatedFields = { ...fieldsObj };
                                                        if (v === 'unchanged') {
                                                            delete updatedFields.priority;
                                                        } else {
                                                            updatedFields.priority = v;
                                                        }
                                                        next[idx] = { ...act, fields: updatedFields };
                                                        setActions(next);
                                                    }}
                                                >
                                                    <SelectTrigger className="h-8 text-xs">
                                                        <SelectValue placeholder="Priority" />
                                                    </SelectTrigger>
                                                    <SelectContent>
                                                        <SelectItem value="unchanged">Keep priority</SelectItem>
                                                        {metadata.priorities.map((pr) => (
                                                            <SelectItem key={pr.id} value={pr.name}>
                                                                {pr.name}
                                                            </SelectItem>
                                                        ))}
                                                    </SelectContent>
                                                </Select>
                                                <Input
                                                    value={labelsVal}
                                                    onChange={(e) => {
                                                        const next = [...actions];
                                                        const list = e.target.value
                                                            .split(',')
                                                            .map((s) => s.trim())
                                                            .filter(Boolean);
                                                        const updatedFields = { ...fieldsObj };
                                                        if (list.length > 0) {
                                                            updatedFields.labels = list;
                                                        } else {
                                                            delete updatedFields.labels;
                                                        }
                                                        next[idx] = { ...act, fields: updatedFields };
                                                        setActions(next);
                                                    }}
                                                    placeholder="Labels (comma-separated)"
                                                    className="text-xs"
                                                />
                                            </div>
                                        );
                                    })()}

                                {act.type === 'create_subtasks' &&
                                    (() => {
                                        const subSpecs = (act.subtasks as Record<string, unknown>[] | undefined) ?? [
                                            { summary: 'Sub-task for {{issue.key}}' },
                                        ];
                                        const firstSub = subSpecs[0] ?? { summary: '' };
                                        return (
                                            <Input
                                                value={asStr(firstSub.summary)}
                                                onChange={(e) => {
                                                    const next = [...actions];
                                                    next[idx] = {
                                                        ...act,
                                                        subtasks: [{ ...firstSub, summary: e.target.value }],
                                                    };
                                                    setActions(next);
                                                }}
                                                placeholder="Sub-task summary template (e.g. Review {{issue.key}})"
                                                className="text-xs"
                                            />
                                        );
                                    })()}

                                {act.type === 'send_webhook' && (
                                    <div className="space-y-2">
                                        <div className="grid gap-2 sm:grid-cols-3">
                                            <Select
                                                value={asStr(act.channel_type, 'http')}
                                                onValueChange={(v) => {
                                                    const next = [...actions];
                                                    next[idx] = { ...act, channel_type: v };
                                                    setActions(next);
                                                }}
                                            >
                                                <SelectTrigger className="h-8 text-xs">
                                                    <SelectValue />
                                                </SelectTrigger>
                                                <SelectContent>
                                                    <SelectItem value="http">HTTP JSON</SelectItem>
                                                    <SelectItem value="slack">Slack Webhook</SelectItem>
                                                    <SelectItem value="discord">Discord Webhook</SelectItem>
                                                </SelectContent>
                                            </Select>
                                            <Input
                                                value={asStr(act.url)}
                                                onChange={(e) => {
                                                    const next = [...actions];
                                                    next[idx] = { ...act, url: e.target.value };
                                                    setActions(next);
                                                }}
                                                placeholder="https://..."
                                                className="sm:col-span-2 text-xs"
                                            />
                                        </div>
                                        <Input
                                            value={asStr(act.message)}
                                            onChange={(e) => {
                                                const next = [...actions];
                                                next[idx] = { ...act, message: e.target.value };
                                                setActions(next);
                                            }}
                                            placeholder="Payload message template (e.g. {{issue.key}}: {{issue.summary}})"
                                            className="text-xs"
                                        />
                                    </div>
                                )}

                                {act.type === 'send_email' && (
                                    <div className="space-y-2">
                                        <div className="grid gap-2 sm:grid-cols-2">
                                            <Input
                                                value={asStr(act.to, 'assignee')}
                                                onChange={(e) => {
                                                    const next = [...actions];
                                                    next[idx] = { ...act, to: e.target.value };
                                                    setActions(next);
                                                }}
                                                placeholder="assignee | reporter | watchers | email"
                                                className="text-xs"
                                            />
                                            <Input
                                                value={asStr(act.subject)}
                                                onChange={(e) => {
                                                    const next = [...actions];
                                                    next[idx] = { ...act, subject: e.target.value };
                                                    setActions(next);
                                                }}
                                                placeholder="Subject"
                                                className="text-xs"
                                            />
                                        </div>
                                        <Textarea
                                            rows={2}
                                            value={asStr(act.body)}
                                            onChange={(e) => {
                                                const next = [...actions];
                                                next[idx] = { ...act, body: e.target.value };
                                                setActions(next);
                                            }}
                                            placeholder="Email body template..."
                                            className="text-xs"
                                        />
                                    </div>
                                )}
                            </div>
                        ))}
                    </CardContent>
                </Card>
            </form>
        </Wrapper>
    );
}
