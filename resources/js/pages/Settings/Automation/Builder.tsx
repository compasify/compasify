import { Head, Link, router, usePage } from '@inertiajs/react';
import { ArrowDown, ArrowLeft, GitBranch, Play, Plus, ShieldCheck, Trash2, Zap } from 'lucide-react';
import { type ReactNode, useState } from 'react';
import { toast } from 'sonner';
import {
    DOCS_ACTION_TYPES,
    DOCS_CONDITION_TYPES,
    DOCS_TRIGGER_TYPES,
    DocsActionFields,
    DocsConditionFields,
    type DocsLabelOption,
    type DocsSpaceOption,
    type DocsTemplateOption,
    DocsTriggerFields,
    defaultDocsAction,
    defaultDocsCondition,
    isDocsActionType,
    isDocsConditionType,
    isDocsTrigger,
} from '@/components/automation/DocsAutomationFields';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Textarea } from '@/components/ui/textarea';
import { type TranslationKey, useTranslation } from '@/i18n';
import { OrgAdminLayout } from '@/layouts/OrgAdminLayout';
import { ProjectLayout } from '@/layouts/ProjectLayout';
import { findAutomationTemplate } from '@/lib/automationTemplates';
import type { SharedPageProps, UserSummary } from '@/types/auth';
import type { PriorityDto, StatusDto } from '@/types/issue';
import type { AutomationRuleDto } from '@/types/automation';
import type { AutomationActionDescriptor } from '@/types/integrations';
import type { ChatConnectionDto, ConfluenceInstanceDto } from '@/types/enterprise-integrations';
import type { GroupDto, Project, ProjectRole } from '@/types/org';
import { RulePreview, previewCopy } from './RulePreview';

interface BuilderMetadata {
    statuses: StatusDto[];
    priorities: PriorityDto[];
    groups: GroupDto[];
    roles: ProjectRole[];
    users: UserSummary[];
    pluginActions?: AutomationActionDescriptor[];
    chatConnections?: Pick<ChatConnectionDto, 'id' | 'name' | 'platform'>[];
    confluenceInstances?: Pick<ConfluenceInstanceDto, 'id' | 'name'>[];
    spaces?: DocsSpaceOption[];
    pageLabels?: DocsLabelOption[];
    pageTemplates?: DocsTemplateOption[];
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
    return <OrgAdminLayout maxWidth="max-w-5xl">{children}</OrgAdminLayout>;
}

const VALID_URL_TRIGGERS = new Set([
    'issue_created',
    'issue_transitioned',
    'field_value_changed',
    'comment_added',
    'sprint_started',
    'sprint_completed',
    'release.published',
    'scheduled',
    'manual_button',
    'incoming_webhook',
]);

function readBuilderQueryPreset(): { templateId: string | null; trigger: string | null } {
    if (typeof window === 'undefined') return { templateId: null, trigger: null };
    const params = new URLSearchParams(window.location.search);
    const templateId = params.get('template');
    const rawTrigger = params.get('trigger');
    const trigger = rawTrigger && VALID_URL_TRIGGERS.has(rawTrigger) ? rawTrigger : null;
    return { templateId, trigger };
}

export default function AutomationBuilder({
    project,
    rule,
    metadata,
}: {
    project: Project | null;
    rule: AutomationRuleDto | null;
    metadata: BuilderMetadata | null;
}) {
    const { t, locale } = useTranslation();
    const td = (key: string) => t(key as TranslationKey);
    const user = usePage<SharedPageProps>().props.auth.user;
    const canEdit = !rule || rule.actor_user_id === user?.id;
    const basePath = project ? `/projects/${project.id}/automation` : '/admin/automation';

    const queryPreset = !rule ? readBuilderQueryPreset() : { templateId: null, trigger: null };
    const initialTemplate = !rule ? findAutomationTemplate(queryPreset.templateId) : null;

    const [name, setName] = useState(
        rule?.name ??
            (initialTemplate ? (locale === 'vi' ? initialTemplate.defaultNameVi : initialTemplate.defaultNameEn) : ''),
    );
    const [description, setDescription] = useState(
        rule?.description ??
            (initialTemplate
                ? locale === 'vi'
                    ? initialTemplate.defaultDescriptionVi
                    : initialTemplate.defaultDescriptionEn
                : ''),
    );
    const [triggerType, setTriggerType] = useState(
        rule?.trigger_type ?? initialTemplate?.triggerType ?? queryPreset.trigger ?? 'issue_created',
    );
    const [cronExpr, setCronExpr] = useState(asStr(rule?.trigger_config?.cron, '0 * * * *'));
    const [scheduledJql, setScheduledJql] = useState(asStr(rule?.trigger_config?.jql, ''));
    const [transitionToStatusId, setTransitionToStatusId] = useState(asStr(rule?.trigger_config?.to_status_id, 'any'));
    const [watchedFields, setWatchedFields] = useState(
        Array.isArray(rule?.trigger_config?.fields) ? rule.trigger_config.fields.join(', ') : '',
    );
    const [docsSpaceId, setDocsSpaceId] = useState(asStr(rule?.trigger_config?.space_id, 'any'));
    const [staleDays, setStaleDays] = useState(asStr(rule?.trigger_config?.days, '90'));
    const [staleCooldownDays, setStaleCooldownDays] = useState(asStr(rule?.trigger_config?.cooldown_days, '7'));
    const [manualButtonLabel, setManualButtonLabel] = useState(
        asStr(rule?.trigger_config?.button_label, initialTemplate?.triggerConfig?.button_label ?? ''),
    );
    const [manualPlacement, setManualPlacement] = useState(
        asStr(
            rule?.trigger_config?.placement,
            initialTemplate?.triggerConfig?.placement ??
                (queryPreset.trigger === 'manual_button' ? 'issue_card' : 'both'),
        ),
    );
    const [manualJqlCondition, setManualJqlCondition] = useState(
        asStr(rule?.trigger_config?.jql_condition, initialTemplate?.triggerConfig?.jql_condition ?? ''),
    );
    const [conditions, setConditions] = useState<Record<string, unknown>[]>(
        (rule?.rule_tree?.conditions as Record<string, unknown>[]) ??
            (initialTemplate ? initialTemplate.conditions.map((c) => ({ ...c })) : []),
    );
    const [branches, setBranches] = useState<Record<string, unknown>[]>(
        (rule?.rule_tree?.branches as Record<string, unknown>[]) ??
            (initialTemplate ? initialTemplate.branches.map((b) => ({ ...b })) : []),
    );
    const [actions, setActions] = useState<Record<string, unknown>[]>(
        (rule?.rule_tree?.actions as Record<string, unknown>[]) ??
            (initialTemplate
                ? initialTemplate.actions.map((a) => ({ ...a }))
                : [{ type: 'add_comment', body: 'Automated rule ran for {{issue.key}}.' }]),
    );
    const [saving, setSaving] = useState(false);

    const triggerConfig = { ...rule?.trigger_config };
    delete triggerConfig.cron;
    delete triggerConfig.jql;
    delete triggerConfig.to_status_id;
    delete triggerConfig.fields;
    delete triggerConfig.space_id;
    delete triggerConfig.days;
    delete triggerConfig.cooldown_days;
    delete triggerConfig.button_label;
    delete triggerConfig.placement;
    delete triggerConfig.jql_condition;
    if (triggerType === 'scheduled') {
        triggerConfig.cron = cronExpr;
        if (scheduledJql.trim()) triggerConfig.jql = scheduledJql.trim();
    }
    if (triggerType === 'manual_button') {
        if (manualButtonLabel.trim()) triggerConfig.button_label = manualButtonLabel.trim();
        triggerConfig.placement = manualPlacement;
        if (manualJqlCondition.trim()) triggerConfig.jql_condition = manualJqlCondition.trim();
    }
    if (triggerType === 'issue_transitioned' && transitionToStatusId !== 'any') {
        triggerConfig.to_status_id = Number(transitionToStatusId);
    }
    if (triggerType === 'field_value_changed') {
        triggerConfig.fields = watchedFields
            .split(',')
            .map((field) => field.trim())
            .filter(Boolean);
    }
    if (isDocsTrigger(triggerType)) {
        if (docsSpaceId && docsSpaceId !== 'any') {
            triggerConfig.space_id = Number(docsSpaceId);
        }
        if (triggerType === 'page.stale') {
            const parsedDays = Number(staleDays);
            if (Number.isFinite(parsedDays) && parsedDays > 0) {
                triggerConfig.days = parsedDays;
            }
            const parsedCooldown = Number(staleCooldownDays);
            if (Number.isFinite(parsedCooldown) && parsedCooldown > 0) {
                triggerConfig.cooldown_days = parsedCooldown;
            }
        }
    }

    const draft = {
        project_id: project?.id ?? rule?.project_id ?? null,
        trigger_type: triggerType,
        trigger_config: triggerConfig,
        rule_tree: { conditions, branches, actions },
    };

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
        if (!canEdit) return;
        setSaving(true);
        const payload = {
            ...draft,
            name: name.trim() || t('ui.untitledRule'),
            description: description.trim() || null,
        };

        const onError = (errors: Record<string, string | undefined>) => {
            const first = Object.values(errors)[0];
            toast.error(typeof first === 'string' ? first : t('errors.serverErrorTitle'));
        };

        if (rule) {
            router.patch(`${basePath}/${rule.id}`, payload as never, {
                onFinish: () => setSaving(false),
                onSuccess: () => router.visit(basePath),
                onError,
            });
        } else {
            router.post(basePath, payload as never, {
                onFinish: () => setSaving(false),
                onError,
            });
        }
    };

    if (!canEdit || !metadata) {
        return (
            <Wrapper project={project}>
                <Head title={rule?.name} />
                <div className="space-y-3">
                    <Button variant="outline" size="sm" asChild>
                        <Link href={basePath}>{t('common.cancel')}</Link>
                    </Button>
                    <h1 className="text-xl font-bold">{rule?.name}</h1>
                    {rule?.description && <p>{rule.description}</p>}
                    <p className="text-sm text-[var(--text-muted)]">
                        {locale === 'vi'
                            ? 'Chỉ người thực thi quy tắc mới có thể xem và sửa cấu hình.'
                            : 'Only the rule actor can view and edit the configuration.'}
                    </p>
                </div>
            </Wrapper>
        );
    }

    return (
        <Wrapper project={project}>
            <Head title={rule ? t('platform.automation.editRule') : t('platform.automation.createRule')} />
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
                            {rule ? t('platform.automation.editRule') : t('platform.automation.createRule')}
                        </h1>
                    </div>
                    <Button type="submit" disabled={saving || !canEdit} data-testid="save-automation-rule-btn">
                        {t('platform.automation.saveRule')}
                    </Button>
                </div>

                <Card>
                    <CardContent className="grid gap-4 pt-5 sm:grid-cols-2">
                        <div className="space-y-1.5">
                            <Label>{t('platform.automation.ruleName')}</Label>
                            <Input
                                required
                                value={name}
                                onChange={(e) => setName(e.target.value)}
                                placeholder={t('ui.autoNamePlaceholder')}
                                data-testid="automation-name-input"
                            />
                        </div>
                        <div className="space-y-1.5">
                            <Label>{t('platform.automation.description')}</Label>
                            <Input
                                value={description}
                                onChange={(e) => setDescription(e.target.value)}
                                placeholder={t('ui.autoDescPlaceholder')}
                            />
                        </div>
                    </CardContent>
                </Card>

                {/* Step 1: WHEN TRIGGER */}
                <Card className="border-l-4 border-l-[#0C66E4]">
                    <CardHeader className="pb-2">
                        <CardTitle className="flex items-center gap-2 text-sm">
                            <Zap className="h-4 w-4 text-[#0C66E4]" />
                            <span>1. {t('platform.automation.trigger')}</span>
                        </CardTitle>
                    </CardHeader>
                    <CardContent className="space-y-3">
                        <Select value={triggerType} onValueChange={setTriggerType}>
                            <SelectTrigger data-testid="automation-trigger-select">
                                <SelectValue />
                            </SelectTrigger>
                            <SelectContent>
                                <SelectItem value="issue_created">{t('ui.trigIssueCreated')}</SelectItem>
                                <SelectItem value="issue_transitioned">{t('ui.trigIssueTransitioned')}</SelectItem>
                                <SelectItem value="field_value_changed">{t('ui.trigFieldChanged')}</SelectItem>
                                <SelectItem value="comment_added">{t('ui.trigCommentAdded')}</SelectItem>
                                <SelectItem value="sprint_started">{t('ui.trigSprintStarted')}</SelectItem>
                                <SelectItem value="sprint_completed">{t('ui.trigSprintCompleted')}</SelectItem>
                                <SelectItem value="release.published">
                                    {td('docsAutomation.trigReleasePublished')}
                                </SelectItem>
                                <SelectItem value="scheduled">{t('ui.trigScheduledFull')}</SelectItem>
                                <SelectItem value="manual_button">{t('automationV2.trigManualButton')}</SelectItem>
                                <SelectItem value="incoming_webhook">{t('ui.trigWebhook')}</SelectItem>
                                {DOCS_TRIGGER_TYPES.map((dt) => (
                                    <SelectItem key={dt} value={dt}>
                                        {td(`docsAutomation.trig_${dt.replace('.', '_')}`)}
                                    </SelectItem>
                                ))}
                            </SelectContent>
                        </Select>

                        <DocsTriggerFields
                            triggerType={triggerType}
                            spaceId={docsSpaceId}
                            onSpaceIdChange={setDocsSpaceId}
                            staleDays={staleDays}
                            onStaleDaysChange={setStaleDays}
                            cooldownDays={staleCooldownDays}
                            onCooldownDaysChange={setStaleCooldownDays}
                            spaces={metadata.spaces ?? []}
                        />

                        {triggerType === 'manual_button' && (
                            <div className="grid gap-3 sm:grid-cols-3">
                                <div className="space-y-1">
                                    <Label className="text-xs">{t('automationV2.buttonLabel')}</Label>
                                    <Input
                                        value={manualButtonLabel}
                                        onChange={(e) => setManualButtonLabel(e.target.value)}
                                        placeholder={t('automationV2.buttonLabelPlaceholder')}
                                        className="h-8 text-xs"
                                    />
                                </div>
                                <div className="space-y-1">
                                    <Label className="text-xs">{t('automationV2.placement')}</Label>
                                    <Select value={manualPlacement} onValueChange={setManualPlacement}>
                                        <SelectTrigger className="h-8 text-xs">
                                            <SelectValue />
                                        </SelectTrigger>
                                        <SelectContent>
                                            <SelectItem value="both">{t('automationV2.placementBoth')}</SelectItem>
                                            <SelectItem value="issue_card">
                                                {t('automationV2.placementIssueCard')}
                                            </SelectItem>
                                            <SelectItem value="board">{t('automationV2.placementBoard')}</SelectItem>
                                        </SelectContent>
                                    </Select>
                                </div>
                                <div className="space-y-1">
                                    <Label className="text-xs">{t('automationV2.jqlCondition')}</Label>
                                    <Input
                                        value={manualJqlCondition}
                                        onChange={(e) => setManualJqlCondition(e.target.value)}
                                        placeholder="priority = High"
                                        className="h-8 font-mono text-xs"
                                    />
                                </div>
                            </div>
                        )}

                        {triggerType === 'issue_transitioned' && (
                            <div className="space-y-1">
                                <Label className="text-xs">{t('ui.targetStatusFilter')}</Label>
                                <Select value={transitionToStatusId} onValueChange={setTransitionToStatusId}>
                                    <SelectTrigger>
                                        <SelectValue />
                                    </SelectTrigger>
                                    <SelectContent>
                                        <SelectItem value="any">{t('ui.anyStatusLabel')}</SelectItem>
                                        {metadata.statuses.map((st) => (
                                            <SelectItem key={st.id} value={String(st.id)}>
                                                {st.name}
                                            </SelectItem>
                                        ))}
                                    </SelectContent>
                                </Select>
                            </div>
                        )}

                        {triggerType === 'field_value_changed' && (
                            <div className="space-y-1">
                                <Label htmlFor="automation-watched-fields" className="text-xs">
                                    {previewCopy[locale].watchedFields}
                                </Label>
                                <Input
                                    id="automation-watched-fields"
                                    value={watchedFields}
                                    onChange={(e) => setWatchedFields(e.target.value)}
                                    placeholder="summary, status_id"
                                />
                                <p className="text-xs text-[var(--text-muted)]">
                                    {previewCopy[locale].watchedFieldsHint}
                                </p>
                            </div>
                        )}

                        {triggerType === 'scheduled' && (
                            <div className="grid gap-3 sm:grid-cols-2">
                                <div className="space-y-1">
                                    <Label className="text-xs">{t('ui.cronExprLabel')}</Label>
                                    <Input value={cronExpr} onChange={(e) => setCronExpr(e.target.value)} />
                                </div>
                                <div className="space-y-1">
                                    <Label className="text-xs">{t('ui.jqlScopeLabel')}</Label>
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
                                {t('platform.automation.webhookUrl')}: /api/v1/automation/webhooks/{rule.webhook_token}
                            </div>
                        )}
                        {canEdit && rule && triggerType === 'incoming_webhook' && !rule.webhook_token && (
                            <p className="text-xs text-[var(--text-muted)]">
                                {locale === 'vi'
                                    ? 'Lưu quy tắc để cấp URL webhook mới.'
                                    : 'Save this rule to issue a new webhook URL.'}
                            </p>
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
                            <span>2. {t('platform.automation.conditions')}</span>
                        </CardTitle>
                        <Button type="button" variant="outline" size="sm" onClick={addCondition}>
                            <Plus className="mr-1 h-3.5 w-3.5" />
                            {t('platform.automation.addCondition')}
                        </Button>
                    </CardHeader>
                    <CardContent className="space-y-3">
                        {conditions.length === 0 ? (
                            <p className="text-xs text-[var(--text-muted)]">{t('ui.noConditionsHint')}</p>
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
                                                next[idx] = isDocsConditionType(v)
                                                    ? defaultDocsCondition(v, metadata)
                                                    : v === 'jql'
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
                                                <SelectItem value="jql">{t('ui.condJql')}</SelectItem>
                                                <SelectItem value="issue_fields">{t('ui.condIssueFields')}</SelectItem>
                                                <SelectItem value="user_condition">
                                                    {t('ui.condUserCondition')}
                                                </SelectItem>
                                                <SelectItem value="related_issues">
                                                    {t('ui.condRelatedIssues')}
                                                </SelectItem>
                                                {DOCS_CONDITION_TYPES.map((ct) => (
                                                    <SelectItem key={ct} value={ct}>
                                                        {td(`docsAutomation.cond_${ct}`)}
                                                    </SelectItem>
                                                ))}
                                            </SelectContent>
                                        </Select>
                                        <Button
                                            type="button"
                                            variant="ghost"
                                            size="icon"
                                            aria-label={t('common.delete')}
                                            title={t('common.delete')}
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
                                                placeholder={t('ui.fieldCondPlaceholder')}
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
                                                    <SelectItem value="eq">{t('ui.opEquals')}</SelectItem>
                                                    <SelectItem value="ne">{t('ui.opNotEquals')}</SelectItem>
                                                    <SelectItem value="contains">{t('ui.opContains')}</SelectItem>
                                                    <SelectItem value="gt">{t('ui.opGt')}</SelectItem>
                                                    <SelectItem value="lt">{t('ui.opLt')}</SelectItem>
                                                    <SelectItem value="is_empty">{t('ui.opIsEmpty')}</SelectItem>
                                                    <SelectItem value="not_empty">{t('ui.opIsNotEmpty')}</SelectItem>
                                                </SelectContent>
                                            </Select>
                                            <Input
                                                value={asStr(cond.value)}
                                                onChange={(e) => {
                                                    const next = [...conditions];
                                                    next[idx] = { ...cond, value: e.target.value };
                                                    setConditions(next);
                                                }}
                                                placeholder={t('ui.valuePlaceholder')}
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
                                                    <SelectItem value="actor">{t('ui.userActor')}</SelectItem>
                                                    <SelectItem value="assignee">{t('ui.userAssignee')}</SelectItem>
                                                    <SelectItem value="reporter">{t('ui.userReporter')}</SelectItem>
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
                                                    <SelectItem value="not_empty">{t('ui.opIsNotEmpty')}</SelectItem>
                                                    <SelectItem value="is_empty">{t('ui.opIsEmpty')}</SelectItem>
                                                    <SelectItem value="is_user">{t('ui.checkIsUser')}</SelectItem>
                                                    <SelectItem value="in_group">{t('ui.checkInGroup')}</SelectItem>
                                                    <SelectItem value="in_role">{t('ui.checkInRole')}</SelectItem>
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
                                                        <SelectValue placeholder={t('ui.selectUser')} />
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
                                                        <SelectValue placeholder={t('ui.selectGroup')} />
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
                                                        <SelectValue placeholder={t('ui.selectRole')} />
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
                                                    <SelectItem value="sub_tasks">{t('ui.relSubtasks')}</SelectItem>
                                                    <SelectItem value="parent">{t('ui.relParent')}</SelectItem>
                                                    <SelectItem value="epic_stories">
                                                        {t('ui.relEpicStories')}
                                                    </SelectItem>
                                                    <SelectItem value="linked_issues">
                                                        {t('ui.relLinkedIssues')}
                                                    </SelectItem>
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
                                                    <SelectItem value="all">{t('ui.matchAll')}</SelectItem>
                                                    <SelectItem value="any">{t('ui.matchAny')}</SelectItem>
                                                    <SelectItem value="none">{t('ui.matchNone')}</SelectItem>
                                                    <SelectItem value="exists">{t('ui.matchExists')}</SelectItem>
                                                </SelectContent>
                                            </Select>
                                            <Input
                                                value={asStr(cond.jql)}
                                                onChange={(e) => {
                                                    const next = [...conditions];
                                                    next[idx] = { ...cond, jql: e.target.value };
                                                    setConditions(next);
                                                }}
                                                placeholder={t('ui.automationJqlExample')}
                                                className="font-mono text-xs"
                                            />
                                        </div>
                                    )}

                                    {isDocsConditionType(asStr(cond.type)) && (
                                        <DocsConditionFields
                                            cond={cond}
                                            metadata={metadata}
                                            onChange={(updated) => {
                                                const next = [...conditions];
                                                next[idx] = updated;
                                                setConditions(next);
                                            }}
                                        />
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
                            <span>3. {t('platform.automation.branches')}</span>
                        </CardTitle>
                        <Button type="button" variant="outline" size="sm" onClick={addBranch}>
                            <Plus className="mr-1 h-3.5 w-3.5" />
                            {t('platform.automation.addBranch')}
                        </Button>
                    </CardHeader>
                    <CardContent className="space-y-3">
                        {branches.length === 0 ? (
                            <p className="text-xs text-[var(--text-muted)]">{t('ui.branchHint')}</p>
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
                                                <SelectItem value="parent">{t('ui.branchParent')}</SelectItem>
                                                <SelectItem value="sub_tasks">{t('ui.branchSubtasks')}</SelectItem>
                                                <SelectItem value="epic_stories">
                                                    {t('ui.branchEpicChildren')}
                                                </SelectItem>
                                                <SelectItem value="linked_issues">
                                                    {t('ui.branchLinkedIssues')}
                                                </SelectItem>
                                            </SelectContent>
                                        </Select>
                                        <Button
                                            type="button"
                                            variant="ghost"
                                            size="icon"
                                            aria-label={t('common.delete')}
                                            title={t('common.delete')}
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
                                                    placeholder={t('ui.branchJqlPlaceholder')}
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
                                                                {t('ui.branchActTransition')}
                                                            </SelectItem>
                                                            <SelectItem value="add_comment">
                                                                {t('ui.branchActComment')}
                                                            </SelectItem>
                                                            <SelectItem value="edit_issue">
                                                                {t('ui.branchActEditPriority')}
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
                                                                <SelectValue
                                                                    placeholder={t('ui.targetStatusPlaceholder')}
                                                                />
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
                                                            placeholder={t('ui.commentTextPlaceholder')}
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
                            <span>4. {t('platform.automation.actions')}</span>
                        </CardTitle>
                        <Button type="button" variant="outline" size="sm" onClick={addAction}>
                            <Plus className="mr-1 h-3.5 w-3.5" />
                            {t('platform.automation.addAction')}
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
                                            next[idx] = isDocsActionType(v)
                                                ? defaultDocsAction(v, metadata)
                                                : v === 'assign'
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
                                                            : v === 'send_chat_message'
                                                              ? {
                                                                    type: 'send_chat_message',
                                                                    chat_connection_id:
                                                                        metadata.chatConnections?.[0]?.id ?? '',
                                                                    channel: '#general',
                                                                    message: '{{issue.key}}: {{issue.summary}}',
                                                                }
                                                              : v === 'create_confluence_page'
                                                                ? {
                                                                      type: 'create_confluence_page',
                                                                      confluence_instance_id:
                                                                          metadata.confluenceInstances?.[0]?.id ?? '',
                                                                      space_key: 'ENG',
                                                                      title: '{{issue.key}}: {{issue.summary}}',
                                                                      parent_id: '',
                                                                      content_markdown:
                                                                          '## {{issue.key}}\n\n{{issue.summary}}',
                                                                  }
                                                                : v === 'plugin_action'
                                                                  ? (() => {
                                                                        const firstPa = (
                                                                            metadata.pluginActions ?? []
                                                                        )[0];
                                                                        return {
                                                                            type: 'plugin_action',
                                                                            plugin_id: firstPa?.plugin_id ?? '',
                                                                            action_id: firstPa?.action_id ?? '',
                                                                            params: {},
                                                                        };
                                                                    })()
                                                                  : v === 'delay'
                                                                    ? { type: 'delay', minutes: 60, hours: 0, days: 0 }
                                                                    : v === 'lookup_issues'
                                                                      ? {
                                                                            type: 'lookup_issues',
                                                                            jql: 'statusCategory != Done',
                                                                        }
                                                                      : v === 'create_issue'
                                                                        ? {
                                                                              type: 'create_issue',
                                                                              summary: 'Follow-up: {{ issue.key }}',
                                                                              due_date:
                                                                                  '{{ issue.due_date.businessDays(2) }}',
                                                                          }
                                                                        : v === 'if_else'
                                                                          ? {
                                                                                type: 'if_else',
                                                                                conditions: [],
                                                                                then_actions: [
                                                                                    {
                                                                                        type: 'add_comment',
                                                                                        body: 'Matched condition on {{ issue.key }}',
                                                                                    },
                                                                                ],
                                                                                else_actions: [],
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
                                            <SelectItem value="edit_issue">{t('ui.actEditIssue')}</SelectItem>
                                            <SelectItem value="transition_issue">
                                                {t('ui.actTransitionIssue')}
                                            </SelectItem>
                                            <SelectItem value="assign">{t('ui.actAssignFull')}</SelectItem>
                                            <SelectItem value="create_subtasks">{t('ui.actCreateSubtasks')}</SelectItem>
                                            <SelectItem value="add_comment">{t('ui.actAddComment')}</SelectItem>
                                            <SelectItem value="send_email">{t('ui.actSendEmail')}</SelectItem>
                                            <SelectItem value="send_webhook">{t('ui.actSendWebhookFull')}</SelectItem>
                                            <SelectItem value="send_chat_message">
                                                {t('enterpriseIntegrations.automation.actSendChatMessage')}
                                            </SelectItem>
                                            <SelectItem value="create_confluence_page">
                                                {t('enterpriseIntegrations.automation.actCreateConfluencePage')}
                                            </SelectItem>
                                            <SelectItem value="plugin_action">
                                                {t('integrations.automation.actPluginAction')}
                                            </SelectItem>
                                            <SelectItem value="delay">{t('automationV2.actDelay')}</SelectItem>
                                            <SelectItem value="lookup_issues">
                                                {t('automationV2.actLookupIssues')}
                                            </SelectItem>
                                            <SelectItem value="create_issue">
                                                {t('automationV2.actCreateIssue')}
                                            </SelectItem>
                                            <SelectItem value="if_else">{t('automationV2.actIfElse')}</SelectItem>
                                            {DOCS_ACTION_TYPES.map((at) => (
                                                <SelectItem key={at} value={at}>
                                                    {td(`docsAutomation.act_${at}`)}
                                                </SelectItem>
                                            ))}
                                        </SelectContent>
                                    </Select>
                                    <Button
                                        type="button"
                                        variant="ghost"
                                        size="icon"
                                        aria-label={t('common.delete')}
                                        title={t('common.delete')}
                                        onClick={() => setActions(actions.filter((_, i) => i !== idx))}
                                    >
                                        <Trash2 className="h-3.5 w-3.5 text-[var(--danger-fg)]" />
                                    </Button>
                                </div>

                                {act.type === 'add_comment' && (
                                    <div className="space-y-1">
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
                                        <p className="text-[11px] text-[var(--text-muted)]">
                                            {t('automationV2.smartValuesHint')}
                                        </p>
                                    </div>
                                )}

                                {act.type === 'delay' && (
                                    <div className="grid gap-2 sm:grid-cols-3">
                                        <div className="space-y-1">
                                            <Label className="text-[11px]">{t('automationV2.delayDays')}</Label>
                                            <Input
                                                type="number"
                                                min={0}
                                                value={asStr(act.days, '0')}
                                                onChange={(e) => {
                                                    const next = [...actions];
                                                    next[idx] = { ...act, days: Number(e.target.value) || 0 };
                                                    setActions(next);
                                                }}
                                                className="h-8 text-xs"
                                            />
                                        </div>
                                        <div className="space-y-1">
                                            <Label className="text-[11px]">{t('automationV2.delayHours')}</Label>
                                            <Input
                                                type="number"
                                                min={0}
                                                value={asStr(act.hours, '0')}
                                                onChange={(e) => {
                                                    const next = [...actions];
                                                    next[idx] = { ...act, hours: Number(e.target.value) || 0 };
                                                    setActions(next);
                                                }}
                                                className="h-8 text-xs"
                                            />
                                        </div>
                                        <div className="space-y-1">
                                            <Label className="text-[11px]">{t('automationV2.delayMinutes')}</Label>
                                            <Input
                                                type="number"
                                                min={0}
                                                value={asStr(act.minutes, '60')}
                                                onChange={(e) => {
                                                    const next = [...actions];
                                                    next[idx] = { ...act, minutes: Number(e.target.value) || 0 };
                                                    setActions(next);
                                                }}
                                                className="h-8 text-xs"
                                            />
                                        </div>
                                    </div>
                                )}

                                {act.type === 'lookup_issues' && (
                                    <Input
                                        value={asStr(act.jql)}
                                        onChange={(e) => {
                                            const next = [...actions];
                                            next[idx] = { ...act, jql: e.target.value };
                                            setActions(next);
                                        }}
                                        placeholder={t('automationV2.lookupJqlPlaceholder')}
                                        className="h-8 font-mono text-xs"
                                    />
                                )}

                                {act.type === 'create_issue' && (
                                    <div className="grid gap-2 sm:grid-cols-3">
                                        <Input
                                            value={asStr(act.summary)}
                                            onChange={(e) => {
                                                const next = [...actions];
                                                next[idx] = { ...act, summary: e.target.value };
                                                setActions(next);
                                            }}
                                            placeholder={t('automationV2.createIssueSummary')}
                                            className="h-8 text-xs sm:col-span-2"
                                        />
                                        <Input
                                            type="number"
                                            value={asStr(act.project_id)}
                                            onChange={(e) => {
                                                const next = [...actions];
                                                const parsed = Number.parseInt(e.target.value, 10);
                                                next[idx] = {
                                                    ...act,
                                                    project_id:
                                                        Number.isFinite(parsed) && parsed > 0 ? parsed : undefined,
                                                };
                                                setActions(next);
                                            }}
                                            placeholder={t('automationV2.createIssueProjectId')}
                                            className="h-8 text-xs"
                                        />
                                        <Input
                                            value={asStr(act.due_date)}
                                            onChange={(e) => {
                                                const next = [...actions];
                                                next[idx] = { ...act, due_date: e.target.value };
                                                setActions(next);
                                            }}
                                            placeholder={t('automationV2.createIssueDueDate')}
                                            className="h-8 font-mono text-xs sm:col-span-3"
                                        />
                                    </div>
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
                                            <SelectValue placeholder={t('ui.targetStatusPlaceholder')} />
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
                                                <SelectItem value="specific">{t('ui.assignSpecificUser')}</SelectItem>
                                                <SelectItem value="round_robin">
                                                    {t('ui.assigneeRoundRobin')}
                                                </SelectItem>
                                                <SelectItem value="balanced_workload">
                                                    {t('ui.assigneeBalanced')}
                                                </SelectItem>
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
                                                    <SelectValue placeholder={t('ui.selectUser')} />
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
                                                    placeholder={t('ui.summaryTemplateOpt')}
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
                                                        <SelectValue placeholder={t('issues.priority')} />
                                                    </SelectTrigger>
                                                    <SelectContent>
                                                        <SelectItem value="unchanged">
                                                            {t('ui.keepPriority')}
                                                        </SelectItem>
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
                                                    placeholder={t('ui.labelsCommaSep')}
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
                                                placeholder={t('ui.subtaskSummaryPlaceholder')}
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
                                                    <SelectItem value="http">{t('ui.webhookHttp')}</SelectItem>
                                                    <SelectItem value="slack">{t('ui.webhookSlack')}</SelectItem>
                                                    <SelectItem value="discord">{t('ui.webhookDiscord')}</SelectItem>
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
                                            placeholder={t('ui.webhookPayloadPlaceholder')}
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
                                                placeholder={t('ui.emailToHint')}
                                                className="text-xs"
                                            />
                                            <Input
                                                value={asStr(act.subject)}
                                                onChange={(e) => {
                                                    const next = [...actions];
                                                    next[idx] = { ...act, subject: e.target.value };
                                                    setActions(next);
                                                }}
                                                placeholder={t('ui.emailSubjectPlaceholder')}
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
                                            placeholder={t('ui.emailBodyTemplate')}
                                            className="text-xs"
                                        />
                                    </div>
                                )}

                                {act.type === 'plugin_action' &&
                                    (() => {
                                        const pluginActions = metadata.pluginActions ?? [];
                                        const currentKey =
                                            act.plugin_id && act.action_id
                                                ? `${asStr(act.plugin_id)}::${asStr(act.action_id)}`
                                                : '';
                                        const selectedMeta = pluginActions.find(
                                            (pa) => `${pa.plugin_id}::${pa.action_id}` === currentKey,
                                        );
                                        const schemaProps = (
                                            selectedMeta?.input_schema as
                                                | {
                                                      properties?: Record<
                                                          string,
                                                          { title?: string; description?: string }
                                                      >;
                                                  }
                                                | undefined
                                        )?.properties;
                                        const paramsObj = (act.params as Record<string, unknown> | undefined) ?? {};

                                        return (
                                            <div className="space-y-2" data-testid={`plugin-action-editor-${idx}`}>
                                                {pluginActions.length === 0 ? (
                                                    <p className="text-xs text-[var(--text-muted)]">
                                                        {t('integrations.automation.noPluginActions')}
                                                    </p>
                                                ) : (
                                                    <>
                                                        <Select
                                                            value={currentKey}
                                                            onValueChange={(val) => {
                                                                const [plugin_id, action_id] = val.split('::');
                                                                const next = [...actions];
                                                                next[idx] = {
                                                                    ...act,
                                                                    plugin_id: plugin_id ?? '',
                                                                    action_id: action_id ?? '',
                                                                    params: {},
                                                                };
                                                                setActions(next);
                                                            }}
                                                        >
                                                            <SelectTrigger
                                                                className="h-8 text-xs"
                                                                data-testid={`plugin-action-select-${idx}`}
                                                            >
                                                                <SelectValue
                                                                    placeholder={t(
                                                                        'integrations.automation.selectPluginAction',
                                                                    )}
                                                                />
                                                            </SelectTrigger>
                                                            <SelectContent>
                                                                {pluginActions.map((pa) => (
                                                                    <SelectItem
                                                                        key={`${pa.plugin_id}::${pa.action_id}`}
                                                                        value={`${pa.plugin_id}::${pa.action_id}`}
                                                                    >
                                                                        {pa.plugin_id}: {pa.label}
                                                                    </SelectItem>
                                                                ))}
                                                            </SelectContent>
                                                        </Select>
                                                        {selectedMeta?.description && (
                                                            <p className="text-[11px] text-[var(--text-muted)]">
                                                                {selectedMeta.description}
                                                            </p>
                                                        )}
                                                        {schemaProps && Object.keys(schemaProps).length > 0 ? (
                                                            <div className="grid gap-2 sm:grid-cols-2">
                                                                {Object.entries(schemaProps).map(
                                                                    ([propKey, propMeta]) => (
                                                                        <div key={propKey} className="space-y-1">
                                                                            <Label className="text-[11px] font-mono">
                                                                                {propMeta?.title || propKey}
                                                                            </Label>
                                                                            <Input
                                                                                value={asStr(paramsObj[propKey])}
                                                                                onChange={(e) => {
                                                                                    const next = [...actions];
                                                                                    next[idx] = {
                                                                                        ...act,
                                                                                        params: {
                                                                                            ...paramsObj,
                                                                                            [propKey]: e.target.value,
                                                                                        },
                                                                                    };
                                                                                    setActions(next);
                                                                                }}
                                                                                placeholder={
                                                                                    propMeta?.description || propKey
                                                                                }
                                                                                className="text-xs"
                                                                            />
                                                                        </div>
                                                                    ),
                                                                )}
                                                            </div>
                                                        ) : (
                                                            <Textarea
                                                                rows={2}
                                                                value={JSON.stringify(paramsObj, null, 2)}
                                                                onChange={(e) => {
                                                                    try {
                                                                        const parsed = JSON.parse(
                                                                            e.target.value || '{}',
                                                                        ) as unknown;
                                                                        if (
                                                                            parsed &&
                                                                            typeof parsed === 'object' &&
                                                                            !Array.isArray(parsed)
                                                                        ) {
                                                                            const next = [...actions];
                                                                            next[idx] = { ...act, params: parsed };
                                                                            setActions(next);
                                                                        }
                                                                    } catch {
                                                                        // Ignore incomplete JSON while typing
                                                                    }
                                                                }}
                                                                placeholder={t(
                                                                    'integrations.automation.paramsJsonHint',
                                                                )}
                                                                className="font-mono text-xs"
                                                            />
                                                        )}
                                                    </>
                                                )}
                                            </div>
                                        );
                                    })()}

                                {act.type === 'send_chat_message' && (
                                    <div className="space-y-2" data-testid={`chat-action-editor-${idx}`}>
                                        <div className="grid gap-2 sm:grid-cols-2">
                                            {metadata.chatConnections && metadata.chatConnections.length > 0 ? (
                                                <Select
                                                    value={asStr(act.chat_connection_id)}
                                                    onValueChange={(v) => {
                                                        const next = [...actions];
                                                        next[idx] = { ...act, chat_connection_id: Number(v) };
                                                        setActions(next);
                                                    }}
                                                >
                                                    <SelectTrigger className="h-8 text-xs">
                                                        <SelectValue
                                                            placeholder={t(
                                                                'enterpriseIntegrations.automation.chatConnectionLabel',
                                                            )}
                                                        />
                                                    </SelectTrigger>
                                                    <SelectContent>
                                                        {metadata.chatConnections.map((cc) => (
                                                            <SelectItem key={cc.id} value={String(cc.id)}>
                                                                {cc.name} ({cc.platform})
                                                            </SelectItem>
                                                        ))}
                                                    </SelectContent>
                                                </Select>
                                            ) : (
                                                <Input
                                                    type="number"
                                                    value={asStr(act.chat_connection_id)}
                                                    onChange={(e) => {
                                                        const next = [...actions];
                                                        next[idx] = {
                                                            ...act,
                                                            chat_connection_id: e.target.value
                                                                ? Number(e.target.value)
                                                                : '',
                                                        };
                                                        setActions(next);
                                                    }}
                                                    placeholder={t(
                                                        'enterpriseIntegrations.automation.chatConnectionLabel',
                                                    )}
                                                    className="h-8 text-xs"
                                                />
                                            )}
                                            <Input
                                                value={asStr(act.channel ?? act.channel_id)}
                                                onChange={(e) => {
                                                    const next = [...actions];
                                                    const { channel_id: _legacyChannelId, ...rest } = act;
                                                    next[idx] = { ...rest, channel: e.target.value };
                                                    setActions(next);
                                                }}
                                                placeholder={t('enterpriseIntegrations.automation.chatChannelLabel')}
                                                className="h-8 text-xs"
                                            />
                                        </div>
                                        <Textarea
                                            rows={2}
                                            value={asStr(act.message)}
                                            onChange={(e) => {
                                                const next = [...actions];
                                                next[idx] = { ...act, message: e.target.value };
                                                setActions(next);
                                            }}
                                            placeholder={t('enterpriseIntegrations.automation.chatMessageLabel')}
                                            className="text-xs"
                                        />
                                    </div>
                                )}

                                {act.type === 'create_confluence_page' && (
                                    <div className="space-y-2" data-testid={`confluence-action-editor-${idx}`}>
                                        <div className="grid gap-2 sm:grid-cols-3">
                                            {metadata.confluenceInstances && metadata.confluenceInstances.length > 0 ? (
                                                <Select
                                                    value={asStr(act.confluence_instance_id)}
                                                    onValueChange={(v) => {
                                                        const next = [...actions];
                                                        next[idx] = { ...act, confluence_instance_id: Number(v) };
                                                        setActions(next);
                                                    }}
                                                >
                                                    <SelectTrigger className="h-8 text-xs">
                                                        <SelectValue
                                                            placeholder={t(
                                                                'enterpriseIntegrations.automation.confluenceInstanceLabel',
                                                            )}
                                                        />
                                                    </SelectTrigger>
                                                    <SelectContent>
                                                        {metadata.confluenceInstances.map((ci) => (
                                                            <SelectItem key={ci.id} value={String(ci.id)}>
                                                                {ci.name}
                                                            </SelectItem>
                                                        ))}
                                                    </SelectContent>
                                                </Select>
                                            ) : (
                                                <Input
                                                    type="number"
                                                    value={asStr(act.confluence_instance_id)}
                                                    onChange={(e) => {
                                                        const next = [...actions];
                                                        next[idx] = {
                                                            ...act,
                                                            confluence_instance_id: e.target.value
                                                                ? Number(e.target.value)
                                                                : '',
                                                        };
                                                        setActions(next);
                                                    }}
                                                    placeholder={t(
                                                        'enterpriseIntegrations.automation.confluenceInstanceLabel',
                                                    )}
                                                    className="h-8 text-xs"
                                                />
                                            )}
                                            <Input
                                                value={asStr(act.space_key)}
                                                onChange={(e) => {
                                                    const next = [...actions];
                                                    next[idx] = { ...act, space_key: e.target.value };
                                                    setActions(next);
                                                }}
                                                placeholder={t('enterpriseIntegrations.automation.spaceKeyLabel')}
                                                className="h-8 text-xs"
                                            />
                                            <Input
                                                value={asStr(act.parent_id)}
                                                onChange={(e) => {
                                                    const next = [...actions];
                                                    next[idx] = { ...act, parent_id: e.target.value };
                                                    setActions(next);
                                                }}
                                                placeholder={t('enterpriseIntegrations.automation.pageParentLabel')}
                                                className="h-8 text-xs"
                                            />
                                        </div>
                                        <Input
                                            value={asStr(act.title)}
                                            onChange={(e) => {
                                                const next = [...actions];
                                                next[idx] = { ...act, title: e.target.value };
                                                setActions(next);
                                            }}
                                            placeholder={t('enterpriseIntegrations.automation.pageTitleLabel')}
                                            className="h-8 text-xs"
                                        />
                                        <Textarea
                                            rows={3}
                                            value={asStr(act.content_markdown)}
                                            onChange={(e) => {
                                                const next = [...actions];
                                                next[idx] = { ...act, content_markdown: e.target.value };
                                                setActions(next);
                                            }}
                                            placeholder={t('enterpriseIntegrations.automation.pageContentLabel')}
                                            className="text-xs"
                                        />
                                    </div>
                                )}

                                {isDocsActionType(asStr(act.type)) && (
                                    <DocsActionFields
                                        act={act}
                                        metadata={metadata}
                                        onChange={(updated) => {
                                            const next = [...actions];
                                            next[idx] = updated;
                                            setActions(next);
                                        }}
                                    />
                                )}
                            </div>
                        ))}
                    </CardContent>
                </Card>
            </form>
            <RulePreview basePath={basePath} draft={draft} />
        </Wrapper>
    );
}
