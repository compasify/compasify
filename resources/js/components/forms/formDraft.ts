import { ArrowRightLeft, Bug, File, ListChecks, TriangleAlert, Zap, type LucideIcon } from 'lucide-react';
import type { TranslationKey } from '@/i18n';
import type { IssueTypeDto } from '@/types/issue';
import type { FormFieldConfig, ProjectFormDto } from '@/types/views';

type Translate = (key: TranslationKey, params?: Record<string, string | number>) => string;

export interface StandardFieldOption {
    key: string;
    label: string;
    internalOnly?: boolean;
}

export function getStandardFieldOptions(t: Translate): StandardFieldOption[] {
    return [
        { key: 'summary', label: t('globalCreate.summaryLabel') },
        { key: 'description', label: t('issues.description') },
        { key: 'priority_id', label: t('issues.priority') },
        { key: 'assignee_id', label: t('issues.assignee'), internalOnly: true },
        { key: 'start_date', label: t('issues.startDate') },
        { key: 'due_date', label: t('issues.dueDate') },
        { key: 'story_points', label: t('issues.storyPoints') },
        { key: 'labels', label: t('issues.labels') },
        { key: 'component_ids', label: t('issues.components') },
        { key: 'fix_version_ids', label: t('issues.fixVersions') },
        { key: 'reporter_name', label: t('views.forms.senderName') },
        { key: 'reporter_email', label: t('views.forms.senderEmail') },
    ];
}

/** Standard fields whose answer can decide whether another field is shown. */
export const CONDITION_SOURCE_KEYS = [
    'summary',
    'description',
    'priority_id',
    'start_date',
    'due_date',
    'story_points',
    'labels',
    'reporter_name',
    'reporter_email',
];

export const FORM_TEMPLATES = {
    feature: { icon: Zap, type: 'story', fields: ['labels', 'due_date'] },
    bug: { icon: Bug, type: 'bug', fields: ['component_ids', 'fix_version_ids'] },
    incident: { icon: TriangleAlert, type: 'incident', fields: ['start_date', 'component_ids'] },
    review: { icon: ListChecks, type: 'task', fields: ['due_date', 'labels'] },
    change: { icon: ArrowRightLeft, type: 'task', fields: ['start_date', 'due_date', 'component_ids'] },
} as const satisfies Record<string, { icon: LucideIcon; type: string; fields: readonly string[] }>;

export type FormTemplateKey = keyof typeof FORM_TEMPLATES;
export type FormPreset = FormTemplateKey | 'blank';
export const FORM_TEMPLATE_KEYS = Object.keys(FORM_TEMPLATES) as FormTemplateKey[];
export const BlankFormIcon = File;

export interface FormDraft {
    title: string;
    description: string;
    issueTypeId: string;
    defaultReporterId: string;
    confirmationMessage: string;
    allowAttachments: boolean;
    internalEnabled: boolean;
    publicEnabled: boolean;
    routeToInbox: boolean;
    isActive: boolean;
    emailDomains: string;
    fields: FormFieldConfig[];
}

export const NO_REPORTER = '__none__';

export function reindexFields(items: FormFieldConfig[]): FormFieldConfig[] {
    return items.map((item, idx) => ({ ...item, order: idx }));
}

export function standardField({ key, label }: StandardFieldOption): FormFieldConfig {
    return {
        id: `std_${key}`,
        source: 'standard',
        field_key: key,
        custom_field_id: null,
        label,
        help_text: null,
        required: key === 'summary',
        hidden: false,
        default_value: null,
        order: 0,
    };
}

export function parseEmailDomains(text: string): string[] {
    const domains = text.split(/[\s,;]+/).map((item) => item.replace(/^.*@/, '').toLowerCase());
    return [...new Set(domains.filter(Boolean))];
}

export function draftFromForm(form: ProjectFormDto): FormDraft {
    return {
        title: form.title,
        description: form.description ?? '',
        issueTypeId: String(form.issue_type_id),
        defaultReporterId: form.default_reporter_id ? String(form.default_reporter_id) : NO_REPORTER,
        confirmationMessage: form.confirmation_message ?? '',
        allowAttachments: form.allow_attachments,
        internalEnabled: form.internal_enabled,
        publicEnabled: form.public_enabled,
        routeToInbox: form.route_to_inbox,
        isActive: form.is_active,
        emailDomains: (form.allowed_email_domains ?? []).join(', '),
        fields: reindexFields([...(form.fields_config ?? [])].sort((a, b) => a.order - b.order)),
    };
}

export function draftFromPreset(preset: FormPreset, issueTypes: IssueTypeDto[], t: Translate): FormDraft {
    const template = preset === 'blank' ? null : FORM_TEMPLATES[preset];
    const issueType =
        issueTypes.find((type) => type.slug === template?.type) ??
        issueTypes.find((type) => type.slug === 'task') ??
        issueTypes[0];
    const options = getStandardFieldOptions(t);
    const hint = preset === 'blank' ? '' : t(`projectUi.${preset}Hint`);
    const keys = ['summary', 'description', 'priority_id', ...(template?.fields ?? [])];
    const fields = keys.flatMap((key) => {
        const option = options.find((item) => item.key === key);
        if (!option) return [];
        const field = standardField(option);
        return key === 'description' && hint ? { ...field, required: true, help_text: hint } : field;
    });
    return {
        title: preset === 'blank' ? '' : t(`projectUi.${preset}`),
        description: '',
        issueTypeId: String(issueType?.id ?? ''),
        defaultReporterId: NO_REPORTER,
        confirmationMessage: '',
        allowAttachments: true,
        internalEnabled: true,
        publicEnabled: false,
        routeToInbox: false,
        isActive: true,
        emailDomains: '',
        fields: reindexFields(fields),
    };
}
