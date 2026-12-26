import { ArrowDown, ArrowUp, ChevronDown, GripVertical, Trash2 } from 'lucide-react';
import { useEffect, useRef, type DragEvent, type ReactNode } from 'react';
import { CustomFieldInput } from '@/components/issues/CustomFieldRenderer';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Checkbox } from '@/components/ui/checkbox';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Textarea } from '@/components/ui/textarea';
import { useTranslation } from '@/i18n';
import { cn } from '@/lib/utils';
import type { ComponentDto, LabelDto, PriorityDto, VersionDto } from '@/types/issue';
import type { CustomFieldDto } from '@/types/search';
import type { FormFieldConfig, FormPerson } from '@/types/views';
import { CONDITION_SOURCE_KEYS } from './formDraft';
import { formDate, isPeopleField } from './formFields';

export interface FormMetadata {
    priorities: PriorityDto[];
    users: FormPerson[];
    labels: LabelDto[];
    components: ComponentDto[];
    versions: VersionDto[];
    customFields: CustomFieldDto[];
}

const NONE = '__none__';

export function findCustomField(customFields: CustomFieldDto[], field: FormFieldConfig) {
    if (field.source !== 'custom') return undefined;
    return customFields.find((item) => item.id === field.custom_field_id || `cf_${item.id}` === field.field_key);
}

function PickOne({
    value,
    options,
    placeholder,
    label,
    onChange,
}: {
    value: string;
    options: { value: string; label: string }[];
    placeholder: string;
    label: string;
    onChange: (value: string) => void;
}) {
    return (
        <Select value={value || NONE} onValueChange={(next) => onChange(next === NONE ? '' : next)}>
            <SelectTrigger className="h-8 text-[13px]" aria-label={label}>
                <SelectValue />
            </SelectTrigger>
            <SelectContent>
                <SelectItem value={NONE}>{placeholder}</SelectItem>
                {options.map((option) => (
                    <SelectItem key={option.value} value={option.value}>
                        {option.label}
                    </SelectItem>
                ))}
            </SelectContent>
        </Select>
    );
}

function PickMany<T extends string | number>({
    selected,
    options,
    onChange,
}: {
    selected: T[];
    options: { value: T; label: string }[];
    onChange: (next: T[]) => void;
}) {
    const { t } = useTranslation();
    if (options.length === 0) return <p className="text-xs text-[var(--text-muted)]">{t('common.none')}</p>;
    return (
        <div className="flex flex-wrap gap-1.5">
            {options.map(({ value, label }) => {
                const active = selected.includes(value);
                return (
                    <button
                        key={value}
                        type="button"
                        aria-pressed={active}
                        onClick={() =>
                            onChange(active ? selected.filter((item) => item !== value) : [...selected, value])
                        }
                        className={cn(
                            'cursor-pointer rounded border px-2 py-1 text-xs transition-colors hover:bg-[var(--bg-hover)]',
                            active
                                ? 'border-[var(--accent-primary)] bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                : 'border-[var(--border-default)] text-[var(--text-secondary)]',
                        )}
                    >
                        {label}
                    </button>
                );
            })}
        </div>
    );
}

function DefaultValueInput({
    field,
    custom,
    metadata,
    onChange,
}: {
    field: FormFieldConfig;
    custom?: CustomFieldDto;
    metadata: FormMetadata;
    onChange: (value: unknown) => void;
}) {
    const { t } = useTranslation();
    const value = field.default_value;
    const label = t('views.forms.defaultValue');
    const text = typeof value === 'string' || typeof value === 'number' ? String(value) : '';

    if (custom) {
        return <CustomFieldInput field={custom} value={value ?? null} onChange={onChange} users={metadata.users} />;
    }

    const byId = (items: { id: number; name: string }[]) =>
        items.map((item) => ({ value: String(item.id), label: item.name }));
    const ids = Array.isArray(value) ? value.map(Number) : [];

    switch (field.field_key) {
        case 'priority_id':
        case 'assignee_id':
            return (
                <PickOne
                    label={label}
                    value={text}
                    options={byId(field.field_key === 'priority_id' ? metadata.priorities : metadata.users)}
                    placeholder={t('common.none')}
                    onChange={(next) => onChange(next ? Number(next) : null)}
                />
            );
        case 'component_ids':
        case 'fix_version_ids':
            return (
                <PickMany
                    selected={ids}
                    options={(field.field_key === 'component_ids' ? metadata.components : metadata.versions).map(
                        (item) => ({ value: item.id, label: item.name }),
                    )}
                    onChange={onChange}
                />
            );
        case 'labels': {
            const selected = Array.isArray(value) ? value.map(String) : [];
            if (metadata.labels.length > 0) {
                return (
                    <PickMany
                        selected={selected}
                        options={metadata.labels.map((item) => ({ value: item.name, label: item.name }))}
                        onChange={onChange}
                    />
                );
            }
            return (
                <Input
                    aria-label={label}
                    defaultValue={selected.join(', ')}
                    onChange={(e) =>
                        onChange(
                            e.target.value
                                .split(',')
                                .map((item) => item.trim())
                                .filter(Boolean),
                        )
                    }
                    placeholder={t('globalCreate.labelsPlaceholder')}
                    className="h-8 text-[13px]"
                />
            );
        }
        case 'description':
            return (
                <Textarea
                    aria-label={label}
                    rows={2}
                    value={text}
                    onChange={(e) => onChange(e.target.value || null)}
                    className="text-[13px]"
                />
            );
        case 'start_date':
        case 'due_date':
            return (
                <Input
                    aria-label={label}
                    type="date"
                    value={formDate(value)}
                    onChange={(e) => onChange(e.target.value || null)}
                    className="h-8 text-[13px]"
                />
            );
        case 'story_points':
            return (
                <Input
                    aria-label={label}
                    type="number"
                    min={0}
                    step="0.5"
                    value={text}
                    onChange={(e) => onChange(e.target.value === '' ? null : Number(e.target.value))}
                    className="h-8 text-[13px]"
                />
            );
        default:
            return (
                <Input
                    aria-label={label}
                    value={text}
                    onChange={(e) => onChange(e.target.value || null)}
                    className="h-8 text-[13px]"
                />
            );
    }
}

function EditorRow({ label, children }: { label: string; children: ReactNode }) {
    return (
        <div className="space-y-1">
            <Label className="text-xs">{label}</Label>
            {children}
        </div>
    );
}

export function FormFieldCard({
    field,
    fields,
    index,
    fieldName,
    unavailable,
    error,
    expanded,
    dropTarget,
    metadata,
    onToggle,
    onChange,
    onMove,
    onRemove,
    onDragStart,
    onDragEnd,
    onDragOver,
    onDrop,
}: {
    field: FormFieldConfig;
    fields: FormFieldConfig[];
    index: number;
    /** Name of the issue field behind this question, which may be asked under another label. */
    fieldName: string;
    unavailable: boolean;
    error?: string;
    expanded: boolean;
    dropTarget: boolean;
    metadata: FormMetadata;
    onToggle: () => void;
    onChange: (patch: Partial<FormFieldConfig>) => void;
    onMove: (delta: -1 | 1) => void;
    onRemove: () => void;
    onDragStart: (event: DragEvent) => void;
    onDragEnd: () => void;
    onDragOver: (event: DragEvent) => void;
    onDrop: (event: DragEvent) => void;
}) {
    const { t } = useTranslation();
    const root = useRef<HTMLDivElement>(null);
    const custom = findCustomField(metadata.customFields, field);
    const isSummary = field.field_key === 'summary';
    const condition = field.show_when;
    const internalOnly = field.field_key === 'assignee_id' || (custom && isPeopleField(custom.field_type));
    const usedAsCondition = fields.some((item) => item.show_when?.field_key === field.field_key);
    const candidates = fields.filter((item) => {
        if (item === field || item.hidden || item.show_when) return false;
        if (item.source !== 'custom') return CONDITION_SOURCE_KEYS.includes(item.field_key);
        const source = findCustomField(metadata.customFields, item);
        return !source || !isPeopleField(source.field_type);
    });
    const required = isSummary || field.required;

    useEffect(() => {
        if (expanded) root.current?.scrollIntoView({ block: 'nearest' });
    }, [expanded]);

    const conditionInput = () => {
        if (!condition) return null;
        const source = metadata.customFields.find((item) => `cf_${item.id}` === condition.field_key);
        const setEquals = (equals: string) => onChange({ show_when: { ...condition, equals } });
        const options =
            condition.field_key === 'priority_id'
                ? metadata.priorities.map((item) => ({ value: String(item.id), label: item.name }))
                : source?.field_type === 'checkbox'
                  ? [
                        { value: 'true', label: t('ui.yes') },
                        { value: 'false', label: t('ui.no') },
                    ]
                  : (source?.options ?? []).map((item) => ({ value: item, label: item }));
        return (
            <EditorRow label={t('views.forms.conditionEquals')}>
                {options.length > 0 ? (
                    <PickOne
                        label={t('views.forms.conditionEquals')}
                        value={condition.equals}
                        options={options}
                        placeholder={t('common.select')}
                        onChange={setEquals}
                    />
                ) : (
                    <Input
                        aria-label={t('views.forms.conditionEquals')}
                        maxLength={500}
                        className="h-8 text-[13px]"
                        value={condition.equals}
                        type={condition.field_key.endsWith('_date') || source?.field_type === 'date' ? 'date' : 'text'}
                        onChange={(e) => setEquals(e.target.value)}
                    />
                )}
            </EditorRow>
        );
    };

    return (
        <div
            ref={root}
            onDragOver={onDragOver}
            onDrop={onDrop}
            className={cn(
                'rounded-lg border bg-[var(--bg-elevated)] transition-colors',
                error
                    ? 'border-[var(--danger-fg)]'
                    : dropTarget || expanded
                      ? 'border-[var(--accent-primary)]'
                      : 'border-[var(--border-default)] hover:bg-[var(--bg-hover)]',
            )}
            data-testid={`form-builder-field-${field.field_key}`}
        >
            <div className="flex items-center gap-1 pr-2 pl-1">
                <span
                    draggable
                    onDragStart={onDragStart}
                    onDragEnd={onDragEnd}
                    className="cursor-grab p-1 text-[var(--text-muted)]"
                    aria-hidden
                >
                    <GripVertical className="size-4" />
                </span>
                <button
                    type="button"
                    aria-expanded={expanded}
                    onClick={onToggle}
                    className="flex min-w-0 flex-1 cursor-pointer items-center gap-2 rounded py-2.5 text-left focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)] focus-visible:outline-none"
                >
                    <span className="min-w-0 flex-1">
                        <span className="block truncate text-sm font-medium">
                            {field.label || fieldName}
                            {required && <span className="ml-0.5 text-[var(--danger-fg)]">*</span>}
                        </span>
                        {field.label !== fieldName && (
                            <span className="block truncate text-xs text-[var(--text-muted)]">
                                {t('views.forms.savedTo', { name: fieldName })}
                            </span>
                        )}
                    </span>
                    {unavailable && <Badge variant="warning">{t('views.forms.fieldUnavailable')}</Badge>}
                    {internalOnly && <Badge>{t('views.forms.internalOnly')}</Badge>}
                    {field.hidden && <Badge>{t('views.forms.hiddenBadge')}</Badge>}
                    {condition && <Badge>{t('views.forms.conditionalBadge')}</Badge>}
                    <ChevronDown
                        className={cn('size-4 shrink-0 text-[var(--text-muted)]', expanded && 'rotate-180')}
                        aria-hidden
                    />
                </button>
            </div>

            {error && <p className="px-3 pb-2 text-xs text-[var(--danger-fg)]">{error}</p>}

            {expanded && (
                <div className="space-y-3 border-t border-[var(--border-subtle)] p-3">
                    <div className="grid gap-3 sm:grid-cols-2">
                        <EditorRow label={t('views.forms.fieldLabel')}>
                            <Input
                                aria-label={t('views.forms.fieldLabel')}
                                value={field.label}
                                onChange={(e) => onChange({ label: e.target.value })}
                                className="h-8 text-[13px]"
                            />
                        </EditorRow>
                        <EditorRow label={t('views.forms.helpText')}>
                            <Input
                                aria-label={t('views.forms.helpText')}
                                value={field.help_text ?? ''}
                                onChange={(e) => onChange({ help_text: e.target.value || null })}
                                className="h-8 text-[13px]"
                            />
                        </EditorRow>
                    </div>
                    <EditorRow label={t('views.forms.defaultValue')}>
                        <DefaultValueInput
                            field={field}
                            custom={custom}
                            metadata={metadata}
                            onChange={(default_value) => onChange({ default_value })}
                        />
                    </EditorRow>
                    {!field.hidden && !usedAsCondition && !isSummary && candidates.length > 0 && (
                        <div className="grid gap-3 sm:grid-cols-2">
                            <EditorRow label={t('views.forms.showWhen')}>
                                <PickOne
                                    label={t('views.forms.showWhen')}
                                    value={condition?.field_key ?? ''}
                                    options={candidates.map((item) => ({ value: item.field_key, label: item.label }))}
                                    placeholder={t('views.forms.alwaysVisible')}
                                    onChange={(field_key) =>
                                        onChange({ show_when: field_key ? { field_key, equals: '' } : null })
                                    }
                                />
                            </EditorRow>
                            {conditionInput()}
                        </div>
                    )}
                    <div className="flex flex-wrap items-center gap-x-4 gap-y-2">
                        <label className="inline-flex cursor-pointer items-center gap-2 text-[13px]">
                            <Checkbox
                                checked={required}
                                disabled={isSummary}
                                onCheckedChange={(checked) => onChange({ required: Boolean(checked) })}
                            />
                            {t('views.forms.required')}
                        </label>
                        <label className="inline-flex cursor-pointer items-center gap-2 text-[13px]">
                            <Checkbox
                                checked={field.hidden}
                                disabled={usedAsCondition || Boolean(condition)}
                                onCheckedChange={(checked) => onChange({ hidden: Boolean(checked) })}
                            />
                            {t('views.forms.hidden')}
                        </label>
                        <div className="ml-auto flex items-center gap-0.5">
                            <Button
                                type="button"
                                size="icon"
                                variant="ghost"
                                className="size-8"
                                disabled={index === 0}
                                onClick={() => onMove(-1)}
                                title={t('ui.moveUp')}
                                aria-label={t('ui.moveUp')}
                            >
                                <ArrowUp className="size-4" />
                            </Button>
                            <Button
                                type="button"
                                size="icon"
                                variant="ghost"
                                className="size-8"
                                disabled={index === fields.length - 1}
                                onClick={() => onMove(1)}
                                title={t('ui.moveDown')}
                                aria-label={t('ui.moveDown')}
                            >
                                <ArrowDown className="size-4" />
                            </Button>
                            {!isSummary && (
                                <Button
                                    type="button"
                                    size="icon"
                                    variant="ghost"
                                    className="size-8 hover:text-[var(--danger-fg)]"
                                    onClick={onRemove}
                                    title={t('common.remove')}
                                    aria-label={t('common.remove')}
                                >
                                    <Trash2 className="size-4" />
                                </Button>
                            )}
                        </div>
                    </div>
                </div>
            )}
        </div>
    );
}
