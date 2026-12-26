import { router } from '@inertiajs/react';
import { Plus } from 'lucide-react';
import { useMemo, useState, type DragEvent, type ReactNode } from 'react';
import { toast } from 'sonner';
import { ConfirmDialog } from '@/components/approvals/ConfirmDialog';
import { FormRenderer } from '@/components/forms/FormRenderer';
import { IssueTypeIcon } from '@/components/icons/JiraIcons';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogDescription, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Switch } from '@/components/ui/switch';
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs';
import { Textarea } from '@/components/ui/textarea';
import { useTranslation } from '@/i18n';
import type { IssueTypeDto } from '@/types/issue';
import type { Project } from '@/types/org';
import type { FormFieldConfig, ProjectFormDto } from '@/types/views';
import {
    draftFromForm,
    draftFromPreset,
    getStandardFieldOptions,
    NO_REPORTER,
    parseEmailDomains,
    reindexFields,
    standardField,
    type FormDraft,
    type FormPreset,
} from './formDraft';
import { FormFieldCard, type FormMetadata } from './FormFieldCard';
import { isApplicableFormField, isPeopleField } from './formFields';

export type BuilderTab = 'questions' | 'settings' | 'preview';

export interface BuilderRequest {
    /** The form being changed; leave out to create one. */
    form?: ProjectFormDto;
    /** Start the new form as a copy of this one. */
    copyOf?: ProjectFormDto;
    preset?: FormPreset;
    tab?: BuilderTab;
}

const PALETTE_TYPE = 'text/x-compasify-field';

function SettingsCard({ title, children }: { title: string; children: ReactNode }) {
    return (
        <section className="space-y-2">
            <h3 className="text-sm font-semibold">{title}</h3>
            <div className="divide-y divide-[var(--border-subtle)] rounded-lg border border-[var(--border-default)] bg-[var(--bg-elevated)]">
                {children}
            </div>
        </section>
    );
}

function SettingRow({
    title,
    description,
    error,
    stacked = false,
    children,
}: {
    title: string;
    description?: string;
    error?: string;
    stacked?: boolean;
    children: ReactNode;
}) {
    return (
        <div className={stacked ? 'space-y-2 px-4 py-3' : 'flex flex-wrap items-center gap-x-6 gap-y-2 px-4 py-3'}>
            <div className="min-w-48 flex-1">
                <p className="text-[13px] font-medium">{title}</p>
                {description && <p className="text-xs text-[var(--text-muted)]">{description}</p>}
                {error && <p className="text-xs text-[var(--danger-fg)]">{error}</p>}
            </div>
            {children}
        </div>
    );
}

/** Mount it only while open: the draft is read once, so a page reload never overwrites what was typed. */
export function FormBuilder({
    request,
    onClose,
    project,
    issueTypes,
    metadata,
}: {
    request: BuilderRequest;
    onClose: () => void;
    project: Pick<Project, 'id' | 'name' | 'key' | 'avatar_color'>;
    issueTypes: IssueTypeDto[];
    metadata: FormMetadata;
}) {
    const { t } = useTranslation();
    const { form, copyOf } = request;
    const validIssueTypes = useMemo(
        () => issueTypes.filter((type) => !type.is_subtask && type.hierarchy_level > 0),
        [issueTypes],
    );
    const [initial] = useState<FormDraft>(() => {
        if (form) return draftFromForm(form);
        if (copyOf) {
            return {
                ...draftFromForm(copyOf),
                title: t('views.forms.copyTitle', { title: copyOf.title }).slice(0, 255),
                publicEnabled: false,
            };
        }
        return draftFromPreset(request.preset ?? 'blank', validIssueTypes, t);
    });
    const [draft, setDraft] = useState(initial);
    const [tab, setTab] = useState<BuilderTab>(request.tab ?? 'questions');
    const [openField, setOpenField] = useState<string | null>(null);
    const [dragKey, setDragKey] = useState<string | null>(null);
    const [dropIndex, setDropIndex] = useState<number | null>(null);
    const [previewChannel, setPreviewChannel] = useState<'internal' | 'public'>('internal');
    const [submitting, setSubmitting] = useState(false);
    const [confirmClose, setConfirmClose] = useState(false);
    const [errors, setErrors] = useState<Record<string, string>>({});

    const { fields } = draft;
    const dirty = !form || JSON.stringify(draft) !== JSON.stringify(initial);
    const issueType = validIssueTypes.find((type) => String(type.id) === draft.issueTypeId);
    const set = (patch: Partial<FormDraft>) => setDraft((current) => ({ ...current, ...patch }));
    const setFields = (change: (items: FormFieldConfig[]) => FormFieldConfig[]) =>
        setDraft((current) => ({ ...current, fields: reindexFields(change(current.fields)) }));

    const standardOptions = useMemo(() => getStandardFieldOptions(t), [t]);
    const applicableCustomFields = metadata.customFields.filter((field) =>
        isApplicableFormField(field, project.id, Number(draft.issueTypeId)),
    );
    const usedKeys = new Set(fields.map((field) => field.field_key));
    const standardChoices = standardOptions
        .filter((option) => !usedKeys.has(option.key) && (draft.internalEnabled || !option.internalOnly))
        .map((option) => ({ key: option.key, label: option.label, internalOnly: Boolean(option.internalOnly) }));
    const customChoices = applicableCustomFields
        .filter((field) => !usedKeys.has(`cf_${field.id}`))
        .filter((field) => draft.internalEnabled || !isPeopleField(field.field_type))
        .map((field) => ({ key: `cf_${field.id}`, label: field.name, internalOnly: isPeopleField(field.field_type) }));

    const fieldName = (field: FormFieldConfig) => {
        if (field.source === 'custom') {
            return metadata.customFields.find((item) => `cf_${item.id}` === field.field_key)?.name ?? field.label;
        }
        return standardOptions.find((option) => option.key === field.field_key)?.label ?? field.label;
    };

    const addField = (key: string, at = fields.length) => {
        if (usedKeys.has(key)) return;
        const option = standardOptions.find((item) => item.key === key);
        const custom = applicableCustomFields.find((item) => `cf_${item.id}` === key);
        if (!option && !custom) return;
        const next: FormFieldConfig = option
            ? standardField(option)
            : {
                  id: key,
                  source: 'custom',
                  field_key: key,
                  custom_field_id: custom!.id,
                  label: custom!.name,
                  help_text: custom!.description ?? null,
                  required: Boolean(custom!.is_required),
                  hidden: false,
                  default_value: custom!.default_value ?? null,
                  order: at,
              };
        setFields((items) => [...items.slice(0, at), next, ...items.slice(at)]);
        setOpenField(key);
    };

    const updateField = (key: string, patch: Partial<FormFieldConfig>) => {
        setFields((items) => items.map((item) => (item.field_key === key ? { ...item, ...patch } : item)));
        setErrors(({ [`field:${key}`]: _cleared, ...rest }) => rest);
    };

    const removeField = (key: string) =>
        setFields((items) =>
            items
                .filter((item) => item.field_key !== key)
                .map((item) => (item.show_when?.field_key === key ? { ...item, show_when: null } : item)),
        );

    const moveField = (key: string, target: number) =>
        setFields((items) => {
            const from = items.findIndex((item) => item.field_key === key);
            if (from < 0 || target < 0 || target >= items.length) return items;
            const copy = [...items];
            const [item] = copy.splice(from, 1);
            copy.splice(target, 0, item);
            return copy;
        });

    const allowDrop = (event: DragEvent, index: number) => {
        if (!dragKey && !event.dataTransfer.types.includes(PALETTE_TYPE)) return;
        event.preventDefault();
        event.stopPropagation();
        setDropIndex(index);
    };

    const handleDrop = (event: DragEvent, index: number) => {
        event.preventDefault();
        event.stopPropagation();
        const added = event.dataTransfer.getData(PALETTE_TYPE);
        if (added) addField(added, index);
        else if (dragKey) moveField(dragKey, Math.min(index, fields.length - 1));
        setDragKey(null);
        setDropIndex(null);
    };

    const showErrors = (found: Record<string, string>) => {
        setErrors(found);
        const [first] = Object.keys(found);
        if (!first) return;
        const settingKeys = ['issue_type_id', 'default_reporter_id', 'confirmation_message', 'allowed_email_domains'];
        setTab(settingKeys.includes(first) ? 'settings' : 'questions');
        if (first.startsWith('field:')) setOpenField(first.slice('field:'.length));
    };

    const save = () => {
        if (submitting) return;
        const domains = draft.publicEnabled ? parseEmailDomains(draft.emailDomains) : [];
        const problems: Record<string, string> = {};
        if (!draft.title.trim()) problems.title = t('views.forms.titleRequired');
        for (const field of fields) {
            if (!field.label.trim()) problems[`field:${field.field_key}`] = t('views.forms.labelRequired');
            else if (field.show_when && !field.show_when.equals.trim()) {
                problems[`field:${field.field_key}`] = t('views.forms.conditionRequired');
            }
        }
        if (domains.length > 0 && !fields.some((field) => field.field_key === 'reporter_email' && !field.hidden)) {
            problems.allowed_email_domains = t('views.forms.domainsNeedEmail');
        }
        if (!draft.issueTypeId) problems.issue_type_id = t('common.selectPlaceholder');
        if (Object.keys(problems).length > 0) {
            showErrors(problems);
            return;
        }

        setSubmitting(true);
        setErrors({});
        const payload = {
            title: draft.title.trim(),
            description: draft.description.trim() || null,
            issue_type_id: Number(draft.issueTypeId),
            default_reporter_id: draft.defaultReporterId === NO_REPORTER ? null : Number(draft.defaultReporterId),
            confirmation_message: draft.confirmationMessage.trim() || null,
            allow_attachments: draft.allowAttachments,
            internal_enabled: draft.internalEnabled,
            public_enabled: draft.publicEnabled,
            route_to_inbox: draft.routeToInbox,
            is_active: draft.isActive,
            allowed_email_domains: parseEmailDomains(draft.emailDomains),
            fields_config: reindexFields(fields),
            // Rules set through the API have no editor here, so a copy carries them over unchanged.
            ...(copyOf && {
                blueprint_id: copyOf.blueprint_id ?? null,
                blueprint_launch_date_field: copyOf.blueprint_launch_date_field ?? null,
                branding_config: copyOf.branding_config ?? {},
                branching_rules: copyOf.branching_rules ?? [],
            }),
        } as unknown as Record<string, never>;
        const options = {
            preserveScroll: true,
            preserveState: true,
            onSuccess: onClose,
            onError: (found: Record<string, string>) => {
                showErrors(found);
                toast.error(Object.values(found)[0] || t('errors.serverErrorTitle'));
            },
            onFinish: () => setSubmitting(false),
        };
        const url = `/projects/${project.id}/forms`;
        if (form) router.patch(`${url}/${form.id}`, payload, options);
        else router.post(url, payload, options);
    };

    const requestClose = () => {
        if (submitting) return;
        if (dirty && JSON.stringify(draft) !== JSON.stringify(initial)) setConfirmClose(true);
        else onClose();
    };

    const channels = (['internal', 'public'] as const).filter((channel) =>
        channel === 'internal' ? draft.internalEnabled || !draft.publicEnabled : draft.publicEnabled,
    );
    const channel = channels.includes(previewChannel) ? previewChannel : channels[0];

    const palette = (title: string, choices: { key: string; label: string; internalOnly: boolean }[]) =>
        choices.length > 0 && (
            <div className="space-y-1.5">
                <h4 className="text-xs font-semibold text-[var(--text-secondary)]">{title}</h4>
                <div className="flex flex-wrap gap-1.5 md:flex-col md:flex-nowrap">
                    {choices.map((choice) => (
                        <button
                            key={choice.key}
                            type="button"
                            draggable
                            onDragStart={(event) => {
                                event.dataTransfer.setData(PALETTE_TYPE, choice.key);
                                event.dataTransfer.effectAllowed = 'copy';
                            }}
                            onDragEnd={() => setDropIndex(null)}
                            onClick={() => addField(choice.key)}
                            data-testid={`form-builder-add-${choice.key}`}
                            className="flex cursor-pointer items-center gap-2 rounded-md border border-[var(--border-default)] bg-[var(--bg-elevated)] px-2.5 py-1.5 text-left text-[13px] hover:bg-[var(--bg-hover)] focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)] focus-visible:outline-none"
                        >
                            <Plus className="size-3.5 shrink-0 text-[var(--text-muted)]" />
                            <span className="min-w-0 flex-1 truncate">{choice.label}</span>
                            {choice.internalOnly && (
                                <span className="shrink-0 text-xs text-[var(--text-muted)]">
                                    {t('views.forms.channelInternal')}
                                </span>
                            )}
                        </button>
                    ))}
                </div>
            </div>
        );

    const paneClass = 'mt-0 min-h-0 flex-1 bg-[var(--bg-surface)] data-[state=inactive]:hidden';

    return (
        <>
            <Dialog open onOpenChange={(open) => !open && requestClose()}>
                <DialogContent
                    className="flex h-[90dvh] max-w-5xl flex-col overflow-clip p-0"
                    data-testid="form-builder-dialog"
                >
                    <Tabs
                        value={tab}
                        onValueChange={(value) => setTab(value as BuilderTab)}
                        className="flex min-h-0 flex-1 flex-col"
                    >
                        <div className="flex shrink-0 flex-wrap items-center gap-x-4 gap-y-2 border-b border-[var(--border-default)] py-3 pr-14 pl-5">
                            <DialogTitle className="min-w-0 flex-1 truncate text-base max-sm:basis-full">
                                {t(form ? 'views.forms.editForm' : 'views.forms.newForm')}
                            </DialogTitle>
                            <DialogDescription className="sr-only">{t('views.forms.emptyDesc')}</DialogDescription>
                            <TabsList className="p-0.5">
                                {(['questions', 'settings', 'preview'] as const).map((key) => (
                                    <TabsTrigger
                                        key={key}
                                        value={key}
                                        className="py-1"
                                        data-testid={`form-builder-tab-${key}`}
                                    >
                                        {t(`views.forms.tabs.${key}`)}
                                    </TabsTrigger>
                                ))}
                            </TabsList>
                        </div>

                        <TabsContent value="questions" className={paneClass}>
                            <div className="flex h-full min-h-0 flex-col md:flex-row">
                                <div
                                    className="min-h-0 flex-1 overflow-y-auto overscroll-contain p-5 scrollbar-thin"
                                    onDragOver={(event) => allowDrop(event, fields.length)}
                                    onDrop={(event) => handleDrop(event, fields.length)}
                                >
                                    <div className="mx-auto max-w-2xl space-y-3">
                                        <div className="space-y-3 rounded-lg border border-[var(--border-default)] bg-[var(--bg-elevated)] p-4">
                                            <div className="space-y-1">
                                                <Label htmlFor="form-builder-title">{t('views.forms.formTitle')}</Label>
                                                <Input
                                                    id="form-builder-title"
                                                    value={draft.title}
                                                    maxLength={255}
                                                    autoFocus={!form}
                                                    onChange={(e) => set({ title: e.target.value })}
                                                    data-testid="form-builder-title-input"
                                                />
                                                {errors.title && (
                                                    <p className="text-xs text-[var(--danger-fg)]">{errors.title}</p>
                                                )}
                                            </div>
                                            <div className="space-y-1">
                                                <Label htmlFor="form-builder-desc">
                                                    {t('views.forms.description')}
                                                </Label>
                                                <Textarea
                                                    id="form-builder-desc"
                                                    rows={2}
                                                    maxLength={2000}
                                                    value={draft.description}
                                                    placeholder={t('views.forms.descriptionPlaceholder')}
                                                    onChange={(e) => set({ description: e.target.value })}
                                                    data-testid="form-builder-description-input"
                                                />
                                            </div>
                                        </div>

                                        {errors.fields_config && (
                                            <p role="alert" className="text-xs text-[var(--danger-fg)]">
                                                {errors.fields_config}
                                            </p>
                                        )}

                                        {fields.map((field, index) => (
                                            <FormFieldCard
                                                key={field.field_key}
                                                field={field}
                                                fields={fields}
                                                index={index}
                                                fieldName={fieldName(field)}
                                                unavailable={
                                                    field.source === 'custom' &&
                                                    !applicableCustomFields.some(
                                                        (item) => `cf_${item.id}` === field.field_key,
                                                    )
                                                }
                                                error={errors[`field:${field.field_key}`]}
                                                expanded={openField === field.field_key}
                                                dropTarget={dropIndex === index}
                                                metadata={metadata}
                                                onToggle={() =>
                                                    setOpenField(openField === field.field_key ? null : field.field_key)
                                                }
                                                onChange={(patch) => updateField(field.field_key, patch)}
                                                onMove={(delta) => moveField(field.field_key, index + delta)}
                                                onRemove={() => removeField(field.field_key)}
                                                onDragStart={(event) => {
                                                    event.dataTransfer.setData('text/plain', field.field_key);
                                                    event.dataTransfer.effectAllowed = 'move';
                                                    setDragKey(field.field_key);
                                                }}
                                                onDragEnd={() => {
                                                    setDragKey(null);
                                                    setDropIndex(null);
                                                }}
                                                onDragOver={(event) => allowDrop(event, index)}
                                                onDrop={(event) => handleDrop(event, index)}
                                            />
                                        ))}
                                    </div>
                                </div>

                                <aside className="order-first max-h-40 shrink-0 space-y-4 overflow-y-auto overscroll-contain border-b border-[var(--border-default)] bg-[var(--bg-elevated)] p-4 scrollbar-thin md:order-none md:max-h-none md:w-64 md:border-b-0 md:border-l">
                                    <div>
                                        <h3 className="text-sm font-semibold">{t('views.forms.addQuestion')}</h3>
                                        <p className="text-xs text-[var(--text-muted)]">
                                            {t(
                                                standardChoices.length + customChoices.length > 0
                                                    ? 'views.forms.addQuestionHint'
                                                    : 'views.forms.allFieldsUsed',
                                            )}
                                        </p>
                                    </div>
                                    {palette(t('views.forms.standardFields'), standardChoices)}
                                    {palette(t('views.forms.customFields'), customChoices)}
                                </aside>
                            </div>
                        </TabsContent>

                        <TabsContent
                            value="settings"
                            className={`${paneClass} overflow-y-auto overscroll-contain p-5 scrollbar-thin`}
                        >
                            <div className="mx-auto max-w-2xl space-y-5">
                                <SettingsCard title={t('views.forms.whoCanSend')}>
                                    <SettingRow
                                        title={t('views.forms.accepting')}
                                        description={t('views.forms.acceptingDesc')}
                                    >
                                        <Switch
                                            aria-label={t('views.forms.accepting')}
                                            checked={draft.isActive}
                                            onCheckedChange={(isActive) => set({ isActive })}
                                        />
                                    </SettingRow>
                                    <SettingRow
                                        title={t('views.forms.internalLink')}
                                        description={t('views.forms.internalLinkDesc')}
                                    >
                                        <Switch
                                            aria-label={t('views.forms.internalLink')}
                                            checked={draft.internalEnabled}
                                            onCheckedChange={(internalEnabled) => set({ internalEnabled })}
                                        />
                                    </SettingRow>
                                    <SettingRow
                                        title={t('views.forms.publicLink')}
                                        description={t('views.forms.publicLinkDesc')}
                                    >
                                        <Switch
                                            aria-label={t('views.forms.publicLink')}
                                            checked={draft.publicEnabled}
                                            onCheckedChange={(publicEnabled) => set({ publicEnabled })}
                                            data-testid="form-builder-public-switch"
                                        />
                                    </SettingRow>
                                    {draft.publicEnabled && (
                                        <>
                                            <SettingRow
                                                title={t('views.forms.emailDomains')}
                                                description={t('views.forms.emailDomainsDesc')}
                                                error={errors.allowed_email_domains}
                                            >
                                                <Input
                                                    aria-label={t('views.forms.emailDomains')}
                                                    value={draft.emailDomains}
                                                    placeholder="example.com"
                                                    onChange={(e) => set({ emailDomains: e.target.value })}
                                                    className="h-8 w-60 text-[13px]"
                                                />
                                            </SettingRow>
                                            <SettingRow
                                                title={t('views.forms.defaultReporter')}
                                                description={t('views.forms.defaultReporterDesc')}
                                                error={errors.default_reporter_id}
                                            >
                                                <Select
                                                    value={draft.defaultReporterId}
                                                    onValueChange={(defaultReporterId) => set({ defaultReporterId })}
                                                >
                                                    <SelectTrigger
                                                        className="h-8 w-60 text-[13px]"
                                                        aria-label={t('views.forms.defaultReporter')}
                                                    >
                                                        <SelectValue />
                                                    </SelectTrigger>
                                                    <SelectContent>
                                                        <SelectItem value={NO_REPORTER}>
                                                            {t('views.forms.reporterAuto')}
                                                        </SelectItem>
                                                        {metadata.users.map((user) => (
                                                            <SelectItem key={user.id} value={String(user.id)}>
                                                                {user.name}
                                                            </SelectItem>
                                                        ))}
                                                    </SelectContent>
                                                </Select>
                                            </SettingRow>
                                        </>
                                    )}
                                </SettingsCard>

                                <SettingsCard title={t('views.forms.createdWork')}>
                                    <SettingRow title={t('views.forms.issueType')} error={errors.issue_type_id}>
                                        <Select
                                            value={draft.issueTypeId}
                                            onValueChange={(issueTypeId) => set({ issueTypeId })}
                                        >
                                            <SelectTrigger
                                                className="h-8 w-60 text-[13px]"
                                                aria-label={t('views.forms.issueType')}
                                                data-testid="form-builder-issue-type"
                                            >
                                                <SelectValue placeholder={t('common.selectPlaceholder')} />
                                            </SelectTrigger>
                                            <SelectContent>
                                                {validIssueTypes.map((type) => (
                                                    <SelectItem key={type.id} value={String(type.id)}>
                                                        <span className="inline-flex items-center gap-2">
                                                            <IssueTypeIcon
                                                                slug={type.slug}
                                                                icon={type.icon}
                                                                color={type.color}
                                                                size={14}
                                                            />
                                                            {type.name}
                                                        </span>
                                                    </SelectItem>
                                                ))}
                                            </SelectContent>
                                        </Select>
                                    </SettingRow>
                                    <SettingRow
                                        title={t('views.forms.destination')}
                                        description={t(
                                            draft.routeToInbox
                                                ? 'views.forms.destinationInboxDesc'
                                                : 'views.forms.destinationBacklogDesc',
                                        )}
                                    >
                                        <Select
                                            value={draft.routeToInbox ? 'inbox' : 'backlog'}
                                            onValueChange={(value) => set({ routeToInbox: value === 'inbox' })}
                                        >
                                            <SelectTrigger
                                                className="h-8 w-60 text-[13px]"
                                                aria-label={t('views.forms.destination')}
                                            >
                                                <SelectValue />
                                            </SelectTrigger>
                                            <SelectContent>
                                                <SelectItem value="backlog">
                                                    {t('views.forms.routedBacklog')}
                                                </SelectItem>
                                                <SelectItem value="inbox">{t('views.forms.routedInbox')}</SelectItem>
                                            </SelectContent>
                                        </Select>
                                    </SettingRow>
                                </SettingsCard>

                                <SettingsCard title={t('views.forms.whenSending')}>
                                    <SettingRow
                                        title={t('views.forms.allowAttachments')}
                                        description={t('views.forms.allowAttachmentsDesc')}
                                    >
                                        <Switch
                                            aria-label={t('views.forms.allowAttachments')}
                                            checked={draft.allowAttachments}
                                            onCheckedChange={(allowAttachments) => set({ allowAttachments })}
                                        />
                                    </SettingRow>
                                    <SettingRow
                                        stacked
                                        title={t('views.forms.confirmationMessage')}
                                        description={t('views.forms.confirmationMessageDesc')}
                                        error={errors.confirmation_message}
                                    >
                                        <Textarea
                                            aria-label={t('views.forms.confirmationMessage')}
                                            rows={2}
                                            maxLength={2000}
                                            value={draft.confirmationMessage}
                                            placeholder={t('views.forms.submittedPublicDesc')}
                                            onChange={(e) => set({ confirmationMessage: e.target.value })}
                                        />
                                    </SettingRow>
                                </SettingsCard>
                            </div>
                        </TabsContent>

                        <TabsContent
                            value="preview"
                            className={`${paneClass} overflow-y-auto overscroll-contain p-5 scrollbar-thin`}
                        >
                            <div className="mx-auto max-w-2xl space-y-3">
                                {channels.length > 1 && (
                                    <Tabs
                                        value={channel}
                                        onValueChange={(value) => setPreviewChannel(value as 'internal' | 'public')}
                                    >
                                        <TabsList className="p-0.5">
                                            <TabsTrigger value="internal" className="py-1">
                                                {t('views.forms.channelInternal')}
                                            </TabsTrigger>
                                            <TabsTrigger value="public" className="py-1">
                                                {t('views.forms.channelPublic')}
                                            </TabsTrigger>
                                        </TabsList>
                                    </Tabs>
                                )}
                                {issueType && tab === 'preview' && (
                                    <div className="rounded-xl border border-[var(--border-default)] bg-[var(--bg-elevated)] p-6">
                                        <FormRenderer
                                            key={channel}
                                            formTitle={draft.title || t('projectUi.blank')}
                                            formDescription={draft.description}
                                            allowAttachments={draft.allowAttachments}
                                            confirmationMessage={draft.confirmationMessage}
                                            fieldsConfig={fields}
                                            projectInfo={project}
                                            issueType={issueType}
                                            channel={channel}
                                            submitUrl=""
                                            metadata={{ ...metadata, customFields: applicableCustomFields }}
                                            previewMode
                                        />
                                    </div>
                                )}
                            </div>
                        </TabsContent>
                    </Tabs>

                    <div className="flex shrink-0 justify-end gap-2 border-t border-[var(--border-default)] px-5 py-3">
                        <Button type="button" variant="ghost" size="sm" onClick={requestClose}>
                            {t('common.cancel')}
                        </Button>
                        <Button
                            type="button"
                            size="sm"
                            disabled={submitting || !dirty}
                            onClick={save}
                            data-testid="form-builder-submit"
                        >
                            {t(submitting ? 'common.saving' : form ? 'common.save' : 'views.forms.newForm')}
                        </Button>
                    </div>
                </DialogContent>
            </Dialog>

            <ConfirmDialog
                open={confirmClose}
                onOpenChange={setConfirmClose}
                title={t('views.forms.discardTitle')}
                description={t('views.forms.discardDesc')}
                confirmLabel={t('views.forms.discard')}
                cancelLabel={t('views.forms.keepEditing')}
                destructive
                onConfirm={onClose}
            />
        </>
    );
}
