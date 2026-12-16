import { Badge } from '@/components/ui/badge';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Switch } from '@/components/ui/switch';
import { Textarea } from '@/components/ui/textarea';
import { type TranslationKey, useTranslation } from '@/i18n';
import type { UserSummary } from '@/types/auth';

export interface DocsSpaceOption {
    id: number;
    key: string;
    name: string;
    kind: string;
    project_id?: number | null;
}

export interface DocsLabelOption {
    id: number;
    name: string;
    color: string;
}

export interface DocsTemplateOption {
    id: number;
    name: string;
    slug: string;
    category: string;
    space_id?: number | null;
    project_id?: number | null;
}

export interface DocsBuilderMetadata {
    users: UserSummary[];
    spaces?: DocsSpaceOption[];
    pageLabels?: DocsLabelOption[];
    pageTemplates?: DocsTemplateOption[];
}

export const DOCS_TRIGGER_TYPES = [
    'page.created',
    'page.updated',
    'page.published',
    'page.commented',
    'page.approval_requested',
    'page.approved',
    'page.verified_expired',
    'page.stale',
] as const;

export const DOCS_CONDITION_TYPES = [
    'space',
    'label',
    'cql_matches',
    'author_actor_type',
    'days_since_updated',
] as const;

export const DOCS_ACTION_TYPES = [
    'create_doc_from_template',
    'attach_label',
    'move_to_archive',
    'request_approval',
    'send_notification',
    'sync_project_memory',
] as const;

const MEMORY_CATEGORIES = [
    'domain_facts',
    'decision',
    'architecture',
    'conventions',
    'runbook',
    'lessons',
    'active_context',
] as const;

export function isDocsTrigger(triggerType: string): boolean {
    return (DOCS_TRIGGER_TYPES as readonly string[]).includes(triggerType);
}

export function isDocsConditionType(condType: string): boolean {
    return (DOCS_CONDITION_TYPES as readonly string[]).includes(condType);
}

export function isDocsActionType(actionType: string): boolean {
    return (DOCS_ACTION_TYPES as readonly string[]).includes(actionType);
}

export function defaultDocsCondition(type: string, metadata: DocsBuilderMetadata): Record<string, unknown> {
    switch (type) {
        case 'space':
            return {
                type: 'space',
                operator: 'eq',
                space_id: metadata.spaces?.[0]?.id ?? '',
            };
        case 'label':
            return {
                type: 'label',
                operator: 'has',
                label_id: metadata.pageLabels?.[0]?.id ?? '',
                label_name: metadata.pageLabels?.[0] ? '' : 'needs-review',
            };
        case 'cql_matches':
            return {
                type: 'cql_matches',
                cql: 'status = "verified"',
            };
        case 'author_actor_type':
            return {
                type: 'author_actor_type',
                operator: 'eq',
                actor_type: 'human',
            };
        case 'days_since_updated':
        default:
            return {
                type: 'days_since_updated',
                operator: 'gte',
                days: 90,
            };
    }
}

export function defaultDocsAction(type: string, metadata: DocsBuilderMetadata): Record<string, unknown> {
    switch (type) {
        case 'create_doc_from_template':
            return {
                type: 'create_doc_from_template',
                template_id: metadata.pageTemplates?.[0]?.id ?? '',
                space_id: metadata.spaces?.[0]?.id ?? '',
                title_template: '{{sprint.name}} — {{page.title}}',
            };
        case 'attach_label':
            return {
                type: 'attach_label',
                label_id: metadata.pageLabels?.[0]?.id ?? '',
                label_name: metadata.pageLabels?.[0] ? '' : 'stale',
            };
        case 'move_to_archive':
            return {
                type: 'move_to_archive',
            };
        case 'request_approval':
            return {
                type: 'request_approval',
                reviewer_ids: metadata.users[0] ? [metadata.users[0].id] : [],
                due_days: 7,
                note: '',
            };
        case 'send_notification':
            return {
                type: 'send_notification',
                recipient_type: 'page_owner',
                user_ids: [],
                title_template: 'Docs Automation: {{page.title}}',
                body_template: 'Rule triggered for {{page.title}} ({{page.url}}).',
            };
        case 'sync_project_memory':
        default:
            return {
                type: 'sync_project_memory',
                category: 'domain_facts',
                verified_only: true,
                max_chars: 4000,
            };
    }
}

function asStr(val: unknown, fallback = ''): string {
    if (typeof val === 'string') return val;
    if (typeof val === 'number' || typeof val === 'boolean') return String(val);
    return fallback;
}

function asIdList(val: unknown): number[] {
    if (!Array.isArray(val)) return [];
    return val.map((item) => Number(item)).filter((n) => Number.isFinite(n) && n > 0);
}

export function DocsTriggerFields({
    triggerType,
    spaceId,
    onSpaceIdChange,
    staleDays,
    onStaleDaysChange,
    cooldownDays,
    onCooldownDaysChange,
    spaces,
}: {
    triggerType: string;
    spaceId: string;
    onSpaceIdChange: (val: string) => void;
    staleDays: string;
    onStaleDaysChange: (val: string) => void;
    cooldownDays: string;
    onCooldownDaysChange: (val: string) => void;
    spaces: DocsSpaceOption[];
}) {
    const { t } = useTranslation();
    const td = (key: string) => t(key as TranslationKey);

    if (!isDocsTrigger(triggerType)) {
        return null;
    }

    return (
        <div
            className="grid gap-3 rounded-md border border-[var(--border-default)] bg-[var(--bg-surface)] p-3 sm:grid-cols-3"
            data-testid="docs-trigger-fields"
        >
            <div className="space-y-1">
                <Label className="text-xs text-[var(--text-primary)]">{td('docsAutomation.spaceFilterLabel')}</Label>
                <Select value={spaceId || 'any'} onValueChange={onSpaceIdChange}>
                    <SelectTrigger className="h-8 text-xs" data-testid="docs-trigger-space-select">
                        <SelectValue />
                    </SelectTrigger>
                    <SelectContent>
                        <SelectItem value="any">{td('docsAutomation.anySpaceOption')}</SelectItem>
                        {spaces.map((sp) => (
                            <SelectItem key={sp.id} value={String(sp.id)}>
                                {sp.key} — {sp.name}
                            </SelectItem>
                        ))}
                    </SelectContent>
                </Select>
            </div>

            {triggerType === 'page.stale' && (
                <>
                    <div className="space-y-1">
                        <Label className="text-xs text-[var(--text-primary)]">
                            {td('docsAutomation.staleDaysLabel')}
                        </Label>
                        <Input
                            type="number"
                            min={1}
                            max={3650}
                            value={staleDays}
                            onChange={(e) => onStaleDaysChange(e.target.value)}
                            className="h-8 text-xs"
                            data-testid="docs-trigger-stale-days"
                        />
                    </div>
                    <div className="space-y-1">
                        <Label className="text-xs text-[var(--text-primary)]">
                            {td('docsAutomation.cooldownDaysLabel')}
                        </Label>
                        <Input
                            type="number"
                            min={1}
                            max={365}
                            value={cooldownDays}
                            onChange={(e) => onCooldownDaysChange(e.target.value)}
                            className="h-8 text-xs"
                            data-testid="docs-trigger-cooldown-days"
                        />
                    </div>
                </>
            )}

            <div className="sm:col-span-3">
                <p className="text-xs text-[var(--text-muted)]">{td('docsAutomation.antiLoopHint')}</p>
            </div>
        </div>
    );
}

export function DocsConditionFields({
    cond,
    metadata,
    onChange,
}: {
    cond: Record<string, unknown>;
    metadata: DocsBuilderMetadata;
    onChange: (next: Record<string, unknown>) => void;
}) {
    const { t } = useTranslation();
    const td = (key: string) => t(key as TranslationKey);
    const spaces = metadata.spaces ?? [];
    const labels = metadata.pageLabels ?? [];

    if (cond.type === 'space') {
        return (
            <div className="grid gap-2 sm:grid-cols-2" data-testid="docs-cond-space">
                <Select value={asStr(cond.operator, 'eq')} onValueChange={(v) => onChange({ ...cond, operator: v })}>
                    <SelectTrigger className="h-8 text-xs">
                        <SelectValue />
                    </SelectTrigger>
                    <SelectContent>
                        <SelectItem value="eq">{td('docsAutomation.opIsSpace')}</SelectItem>
                        <SelectItem value="neq">{td('docsAutomation.opNotSpace')}</SelectItem>
                    </SelectContent>
                </Select>
                {spaces.length > 0 ? (
                    <Select
                        value={asStr(cond.space_id)}
                        onValueChange={(v) => onChange({ ...cond, space_id: Number(v) })}
                    >
                        <SelectTrigger className="h-8 text-xs">
                            <SelectValue placeholder={td('docsAutomation.selectSpacePlaceholder')} />
                        </SelectTrigger>
                        <SelectContent>
                            {spaces.map((sp) => (
                                <SelectItem key={sp.id} value={String(sp.id)}>
                                    {sp.key} — {sp.name}
                                </SelectItem>
                            ))}
                        </SelectContent>
                    </Select>
                ) : (
                    <Input
                        value={asStr(cond.space_key)}
                        onChange={(e) => onChange({ ...cond, space_key: e.target.value })}
                        placeholder={td('docsAutomation.spaceKeyPlaceholder')}
                        className="h-8 text-xs"
                    />
                )}
            </div>
        );
    }

    if (cond.type === 'label') {
        const useCustom = !cond.label_id && typeof cond.label_name === 'string';
        return (
            <div className="grid gap-2 sm:grid-cols-3" data-testid="docs-cond-label">
                <Select value={asStr(cond.operator, 'has')} onValueChange={(v) => onChange({ ...cond, operator: v })}>
                    <SelectTrigger className="h-8 text-xs">
                        <SelectValue />
                    </SelectTrigger>
                    <SelectContent>
                        <SelectItem value="has">{td('docsAutomation.opHasLabel')}</SelectItem>
                        <SelectItem value="not_has">{td('docsAutomation.opMissingLabel')}</SelectItem>
                    </SelectContent>
                </Select>
                {labels.length > 0 && (
                    <Select
                        value={useCustom ? '__custom__' : asStr(cond.label_id, '__custom__')}
                        onValueChange={(v) => {
                            if (v === '__custom__') {
                                onChange({ ...cond, label_id: '', label_name: asStr(cond.label_name) });
                            } else {
                                onChange({ ...cond, label_id: Number(v), label_name: '' });
                            }
                        }}
                    >
                        <SelectTrigger className="h-8 text-xs">
                            <SelectValue placeholder={td('docsAutomation.selectLabelPlaceholder')} />
                        </SelectTrigger>
                        <SelectContent>
                            {labels.map((lb) => (
                                <SelectItem key={lb.id} value={String(lb.id)}>
                                    {lb.name}
                                </SelectItem>
                            ))}
                            <SelectItem value="__custom__">{td('docsAutomation.customLabelOption')}</SelectItem>
                        </SelectContent>
                    </Select>
                )}
                {(useCustom || labels.length === 0) && (
                    <Input
                        value={asStr(cond.label_name)}
                        onChange={(e) => onChange({ ...cond, label_id: '', label_name: e.target.value })}
                        placeholder={td('docsAutomation.labelNamePlaceholder')}
                        className="h-8 text-xs"
                    />
                )}
            </div>
        );
    }

    if (cond.type === 'cql_matches') {
        return (
            <Input
                value={asStr(cond.cql)}
                onChange={(e) => onChange({ ...cond, cql: e.target.value })}
                placeholder='space = "ENG" AND label = "runbook"'
                className="font-mono text-xs"
                data-testid="docs-cond-cql"
            />
        );
    }

    if (cond.type === 'author_actor_type') {
        return (
            <div className="grid gap-2 sm:grid-cols-2" data-testid="docs-cond-actor-type">
                <Select value={asStr(cond.operator, 'eq')} onValueChange={(v) => onChange({ ...cond, operator: v })}>
                    <SelectTrigger className="h-8 text-xs">
                        <SelectValue />
                    </SelectTrigger>
                    <SelectContent>
                        <SelectItem value="eq">{t('ui.opEquals')}</SelectItem>
                        <SelectItem value="neq">{t('ui.opNotEquals')}</SelectItem>
                    </SelectContent>
                </Select>
                <Select
                    value={asStr(cond.actor_type, 'human')}
                    onValueChange={(v) => onChange({ ...cond, actor_type: v })}
                >
                    <SelectTrigger className="h-8 text-xs">
                        <SelectValue />
                    </SelectTrigger>
                    <SelectContent>
                        <SelectItem value="human">{td('docsAutomation.actorHuman')}</SelectItem>
                        <SelectItem value="agent">{td('docsAutomation.actorAgent')}</SelectItem>
                        <SelectItem value="automation">{td('docsAutomation.actorAutomation')}</SelectItem>
                        <SelectItem value="sync">{td('docsAutomation.actorSync')}</SelectItem>
                    </SelectContent>
                </Select>
            </div>
        );
    }

    if (cond.type === 'days_since_updated') {
        return (
            <div className="grid gap-2 sm:grid-cols-2" data-testid="docs-cond-days-stale">
                <Select value={asStr(cond.operator, 'gte')} onValueChange={(v) => onChange({ ...cond, operator: v })}>
                    <SelectTrigger className="h-8 text-xs">
                        <SelectValue />
                    </SelectTrigger>
                    <SelectContent>
                        <SelectItem value="gte">{td('docsAutomation.opDaysGte')}</SelectItem>
                        <SelectItem value="gt">{t('ui.opGt')}</SelectItem>
                        <SelectItem value="lte">{td('docsAutomation.opDaysLte')}</SelectItem>
                        <SelectItem value="lt">{t('ui.opLt')}</SelectItem>
                        <SelectItem value="eq">{t('ui.opEquals')}</SelectItem>
                    </SelectContent>
                </Select>
                <Input
                    type="number"
                    min={0}
                    max={3650}
                    value={asStr(cond.days, '90')}
                    onChange={(e) => onChange({ ...cond, days: Number(e.target.value || 0) })}
                    placeholder="90"
                    className="h-8 text-xs"
                />
            </div>
        );
    }

    return null;
}

export function DocsActionFields({
    act,
    metadata,
    onChange,
}: {
    act: Record<string, unknown>;
    metadata: DocsBuilderMetadata;
    onChange: (next: Record<string, unknown>) => void;
}) {
    const { t } = useTranslation();
    const td = (key: string) => t(key as TranslationKey);
    const spaces = metadata.spaces ?? [];
    const labels = metadata.pageLabels ?? [];
    const templates = metadata.pageTemplates ?? [];

    if (act.type === 'create_doc_from_template') {
        return (
            <div className="space-y-2" data-testid="docs-act-create-from-template">
                <div className="grid gap-2 sm:grid-cols-2">
                    <div className="space-y-1">
                        <Label className="text-xs text-[var(--text-muted)]">{td('docsAutomation.templateLabel')}</Label>
                        <Select
                            value={asStr(act.template_id)}
                            onValueChange={(v) => onChange({ ...act, template_id: Number(v) })}
                        >
                            <SelectTrigger className="h-8 text-xs" data-testid="docs-act-template-select">
                                <SelectValue placeholder={td('docsAutomation.selectTemplatePlaceholder')} />
                            </SelectTrigger>
                            <SelectContent>
                                {templates.map((tpl) => (
                                    <SelectItem key={tpl.id} value={String(tpl.id)}>
                                        {tpl.name}
                                    </SelectItem>
                                ))}
                            </SelectContent>
                        </Select>
                    </div>
                    <div className="space-y-1">
                        <Label className="text-xs text-[var(--text-muted)]">
                            {td('docsAutomation.targetSpaceLabel')}
                        </Label>
                        <Select
                            value={asStr(act.space_id, '__default__')}
                            onValueChange={(v) => onChange({ ...act, space_id: v === '__default__' ? '' : Number(v) })}
                        >
                            <SelectTrigger className="h-8 text-xs">
                                <SelectValue />
                            </SelectTrigger>
                            <SelectContent>
                                <SelectItem value="__default__">{td('docsAutomation.defaultSpaceOption')}</SelectItem>
                                {spaces.map((sp) => (
                                    <SelectItem key={sp.id} value={String(sp.id)}>
                                        {sp.key} — {sp.name}
                                    </SelectItem>
                                ))}
                            </SelectContent>
                        </Select>
                    </div>
                </div>
                <Input
                    value={asStr(act.title_template)}
                    onChange={(e) => onChange({ ...act, title_template: e.target.value })}
                    placeholder={td('docsAutomation.titleTemplatePlaceholder')}
                    className="h-8 text-xs"
                />
            </div>
        );
    }

    if (act.type === 'attach_label') {
        const useCustom = !act.label_id && typeof act.label_name === 'string';
        return (
            <div className="grid gap-2 sm:grid-cols-2" data-testid="docs-act-attach-label">
                {labels.length > 0 && (
                    <Select
                        value={useCustom ? '__custom__' : asStr(act.label_id, '__custom__')}
                        onValueChange={(v) => {
                            if (v === '__custom__') {
                                onChange({ ...act, label_id: '', label_name: asStr(act.label_name, 'stale') });
                            } else {
                                onChange({ ...act, label_id: Number(v), label_name: '' });
                            }
                        }}
                    >
                        <SelectTrigger className="h-8 text-xs">
                            <SelectValue placeholder={td('docsAutomation.selectLabelPlaceholder')} />
                        </SelectTrigger>
                        <SelectContent>
                            {labels.map((lb) => (
                                <SelectItem key={lb.id} value={String(lb.id)}>
                                    {lb.name}
                                </SelectItem>
                            ))}
                            <SelectItem value="__custom__">{td('docsAutomation.customLabelOption')}</SelectItem>
                        </SelectContent>
                    </Select>
                )}
                {(useCustom || labels.length === 0) && (
                    <Input
                        value={asStr(act.label_name)}
                        onChange={(e) => onChange({ ...act, label_id: '', label_name: e.target.value })}
                        placeholder={td('docsAutomation.labelNamePlaceholder')}
                        className="h-8 text-xs"
                    />
                )}
            </div>
        );
    }

    if (act.type === 'move_to_archive') {
        return (
            <p className="text-xs text-[var(--text-muted)]" data-testid="docs-act-move-to-archive">
                {td('docsAutomation.archiveHint')}
            </p>
        );
    }

    if (act.type === 'request_approval') {
        const selectedIds = asIdList(act.reviewer_ids);
        const toggleReviewer = (uid: number) => {
            const exists = selectedIds.includes(uid);
            const next = exists ? selectedIds.filter((id) => id !== uid) : [...selectedIds, uid];
            onChange({ ...act, reviewer_ids: next });
        };
        return (
            <div className="space-y-2" data-testid="docs-act-request-approval">
                <Label className="text-xs text-[var(--text-muted)]">{td('docsAutomation.reviewersLabel')}</Label>
                <div className="flex flex-wrap gap-1.5">
                    {metadata.users.map((u) => {
                        const active = selectedIds.includes(u.id);
                        return (
                            <button
                                key={u.id}
                                type="button"
                                onClick={() => toggleReviewer(u.id)}
                                className={`rounded-md border px-2 py-1 text-xs transition cursor-pointer ${
                                    active
                                        ? 'border-[var(--accent-primary)] bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                        : 'border-[var(--border-default)] text-[var(--text-muted)]'
                                }`}
                            >
                                {u.name}
                            </button>
                        );
                    })}
                </div>
                <div className="grid gap-2 sm:grid-cols-2">
                    <Input
                        type="number"
                        min={1}
                        max={365}
                        value={asStr(act.due_days, '7')}
                        onChange={(e) => onChange({ ...act, due_days: Number(e.target.value || 7) })}
                        placeholder={td('docsAutomation.dueDaysPlaceholder')}
                        className="h-8 text-xs"
                    />
                    <Input
                        value={asStr(act.note)}
                        onChange={(e) => onChange({ ...act, note: e.target.value })}
                        placeholder={td('docsAutomation.approvalNotePlaceholder')}
                        className="h-8 text-xs"
                    />
                </div>
            </div>
        );
    }

    if (act.type === 'send_notification') {
        const recipientType = asStr(act.recipient_type, 'page_owner');
        const selectedUserIds = asIdList(act.user_ids);
        const toggleUser = (uid: number) => {
            const exists = selectedUserIds.includes(uid);
            const next = exists ? selectedUserIds.filter((id) => id !== uid) : [...selectedUserIds, uid];
            onChange({ ...act, user_ids: next });
        };
        return (
            <div className="space-y-2" data-testid="docs-act-send-notification">
                <Select value={recipientType} onValueChange={(v) => onChange({ ...act, recipient_type: v })}>
                    <SelectTrigger className="h-8 text-xs">
                        <SelectValue />
                    </SelectTrigger>
                    <SelectContent>
                        <SelectItem value="page_owner">{td('docsAutomation.recipPageOwner')}</SelectItem>
                        <SelectItem value="watchers">{td('docsAutomation.recipWatchers')}</SelectItem>
                        <SelectItem value="actor">{td('docsAutomation.recipActor')}</SelectItem>
                        <SelectItem value="users">{td('docsAutomation.recipUsers')}</SelectItem>
                    </SelectContent>
                </Select>
                {recipientType === 'users' && (
                    <div className="flex flex-wrap gap-1.5">
                        {metadata.users.map((u) => {
                            const active = selectedUserIds.includes(u.id);
                            return (
                                <button
                                    key={u.id}
                                    type="button"
                                    onClick={() => toggleUser(u.id)}
                                    className={`rounded-md border px-2 py-1 text-xs transition cursor-pointer ${
                                        active
                                            ? 'border-[var(--accent-primary)] bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                            : 'border-[var(--border-default)] text-[var(--text-muted)]'
                                    }`}
                                >
                                    {u.name}
                                </button>
                            );
                        })}
                    </div>
                )}
                <Input
                    value={asStr(act.title_template)}
                    onChange={(e) => onChange({ ...act, title_template: e.target.value })}
                    placeholder={td('docsAutomation.notifTitlePlaceholder')}
                    className="h-8 text-xs"
                />
                <Textarea
                    rows={2}
                    value={asStr(act.body_template)}
                    onChange={(e) => onChange({ ...act, body_template: e.target.value })}
                    placeholder={td('docsAutomation.notifBodyPlaceholder')}
                    className="text-xs"
                />
            </div>
        );
    }

    if (act.type === 'sync_project_memory') {
        const verifiedOnly = act.verified_only !== false;
        return (
            <div className="space-y-2" data-testid="docs-act-sync-memory">
                <div className="grid gap-2 sm:grid-cols-2">
                    <Select
                        value={asStr(act.category, 'domain_facts')}
                        onValueChange={(v) => onChange({ ...act, category: v })}
                    >
                        <SelectTrigger className="h-8 text-xs">
                            <SelectValue />
                        </SelectTrigger>
                        <SelectContent>
                            {MEMORY_CATEGORIES.map((cat) => (
                                <SelectItem key={cat} value={cat}>
                                    {cat}
                                </SelectItem>
                            ))}
                        </SelectContent>
                    </Select>
                    <Input
                        type="number"
                        min={100}
                        max={16000}
                        value={asStr(act.max_chars, '4000')}
                        onChange={(e) => onChange({ ...act, max_chars: Number(e.target.value || 4000) })}
                        placeholder={td('docsAutomation.maxCharsPlaceholder')}
                        className="h-8 text-xs"
                    />
                </div>
                <div className="flex items-center justify-between rounded-md border border-[var(--border-default)] px-2.5 py-1.5">
                    <span className="text-xs text-[var(--text-primary)]">{td('docsAutomation.verifiedOnlyLabel')}</span>
                    <div className="flex items-center gap-2">
                        <Badge variant="default" className="text-[10px]">
                            source_ref: doc:&lt;id&gt;
                        </Badge>
                        <Switch
                            checked={verifiedOnly}
                            onCheckedChange={(checked) => onChange({ ...act, verified_only: checked })}
                        />
                    </div>
                </div>
            </div>
        );
    }

    return null;
}
