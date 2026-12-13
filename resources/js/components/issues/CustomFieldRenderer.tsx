import { useState } from 'react';
import { Combobox } from '@/components/ui/combobox';
import { Input } from '@/components/ui/input';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { useTranslation } from '@/i18n';
import { en } from '@/i18n/en';
import type { UserSummary } from '@/types/auth';
import type { CustomFieldDto } from '@/types/search';

function primitiveStr(v: unknown): string {
    if (typeof v === 'string') return v;
    if (typeof v === 'number' || typeof v === 'boolean') return String(v);
    return '';
}

export function formatCustomFieldDisplay(
    field: CustomFieldDto,
    value: unknown,
    users: UserSummary[] = [],
    boolLabels?: { yes: string; no: string },
): string {
    if (value === null || value === undefined || value === '') return '—';
    if (field.field_type === 'user_picker') {
        const uid = Number(value);
        const u = users.find((x) => x.id === uid);
        return u ? u.name : `#${uid}`;
    }
    if (field.field_type === 'multi_user_picker' && Array.isArray(value)) {
        if (value.length === 0) return '—';
        return value
            .map((id) => {
                const uid = Number(id);
                const u = users.find((x) => x.id === uid);
                return u ? u.name : `#${uid}`;
            })
            .join(', ');
    }
    if (Array.isArray(value)) {
        return value.length > 0 ? value.join(', ') : '—';
    }
    if (typeof value === 'boolean') {
        if (boolLabels) return value ? boolLabels.yes : boolLabels.no;
        return value ? en.ui.yes : en.ui.no;
    }
    return primitiveStr(value) || '—';
}

interface CustomFieldInputProps {
    field: Pick<CustomFieldDto, 'id' | 'name' | 'field_type' | 'description' | 'options'>;
    value: unknown;
    onChange: (next: unknown) => void;
    users?: (Pick<UserSummary, 'id' | 'name'> & Partial<Pick<UserSummary, 'email'>>)[];
    disabled?: boolean;
}

export function CustomFieldInput({ field, value, onChange, users = [], disabled = false }: CustomFieldInputProps) {
    const { t } = useTranslation();
    const [labelDraft, setLabelDraft] = useState('');

    switch (field.field_type) {
        case 'short_text':
        case 'url':
            return (
                <Input
                    type={field.field_type === 'url' ? 'url' : 'text'}
                    value={typeof value === 'string' ? value : ''}
                    onChange={(e) => onChange(e.target.value)}
                    placeholder={field.field_type === 'url' ? 'https://...' : (field.description ?? '')}
                    disabled={disabled}
                    className="h-8 text-xs"
                />
            );

        case 'paragraph':
            return (
                <textarea
                    rows={3}
                    value={typeof value === 'string' ? value : ''}
                    onChange={(e) => onChange(e.target.value)}
                    placeholder={field.description ?? ''}
                    disabled={disabled}
                    className="w-full rounded-md border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 py-1.5 text-xs text-[var(--text-primary)] outline-none focus:border-[var(--accent-fg)]"
                />
            );

        case 'number':
            return (
                <Input
                    type="number"
                    step="any"
                    value={primitiveStr(value)}
                    onChange={(e) => onChange(e.target.value === '' ? null : Number(e.target.value))}
                    disabled={disabled}
                    className="h-8 text-xs"
                />
            );

        case 'date':
            return (
                <Input
                    type="date"
                    value={typeof value === 'string' ? value.slice(0, 10) : ''}
                    onChange={(e) => onChange(e.target.value || null)}
                    disabled={disabled}
                    className="h-8 text-xs"
                />
            );

        case 'datetime':
            return (
                <Input
                    type="datetime-local"
                    value={typeof value === 'string' ? value.slice(0, 16) : ''}
                    onChange={(e) => onChange(e.target.value || null)}
                    disabled={disabled}
                    className="h-8 text-xs"
                />
            );

        case 'single_select':
            return (
                <Select
                    disabled={disabled}
                    value={typeof value === 'string' && value !== '' ? value : '__none__'}
                    onValueChange={(val) => onChange(val === '__none__' ? null : val)}
                >
                    <SelectTrigger className="h-8 text-xs">
                        <SelectValue placeholder={t('common.selectPlaceholder')} />
                    </SelectTrigger>
                    <SelectContent>
                        <SelectItem value="__none__">{t('common.none')}</SelectItem>
                        {field.options.map((opt) => (
                            <SelectItem key={opt} value={opt}>
                                {opt}
                            </SelectItem>
                        ))}
                    </SelectContent>
                </Select>
            );

        case 'radio':
            return (
                <div className="flex flex-wrap gap-3">
                    {field.options.map((opt) => (
                        <label
                            key={opt}
                            className="inline-flex items-center gap-1.5 text-xs text-[var(--text-primary)]"
                        >
                            <input
                                type="radio"
                                name={`cf-${field.id}`}
                                checked={value === opt}
                                onChange={() => onChange(opt)}
                                disabled={disabled}
                            />
                            <span>{opt}</span>
                        </label>
                    ))}
                </div>
            );

        case 'multi_select': {
            const arr = Array.isArray(value) ? value.map(String) : [];
            return (
                <div className="flex flex-wrap gap-2">
                    {field.options.map((opt) => {
                        const checked = arr.includes(opt);
                        return (
                            <label
                                key={opt}
                                className={`inline-flex cursor-pointer items-center gap-1.5 rounded-md border px-2 py-1 text-xs ${
                                    checked
                                        ? 'border-[var(--accent-fg)] bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                        : 'border-[var(--border-subtle)] bg-[var(--bg-subtle)] text-[var(--text-secondary)]'
                                }`}
                            >
                                <input
                                    type="checkbox"
                                    checked={checked}
                                    disabled={disabled}
                                    onChange={(e) => {
                                        if (e.target.checked) onChange([...arr, opt]);
                                        else onChange(arr.filter((x) => x !== opt));
                                    }}
                                />
                                <span>{opt}</span>
                            </label>
                        );
                    })}
                </div>
            );
        }

        case 'checkbox': {
            if (field.options.length > 0) {
                const arr = Array.isArray(value) ? value.map(String) : [];
                return (
                    <div className="flex flex-wrap gap-2">
                        {field.options.map((opt) => {
                            const checked = arr.includes(opt);
                            return (
                                <label
                                    key={opt}
                                    className="inline-flex items-center gap-1.5 text-xs text-[var(--text-primary)]"
                                >
                                    <input
                                        type="checkbox"
                                        checked={checked}
                                        disabled={disabled}
                                        onChange={(e) => {
                                            if (e.target.checked) onChange([...arr, opt]);
                                            else onChange(arr.filter((x) => x !== opt));
                                        }}
                                    />
                                    <span>{opt}</span>
                                </label>
                            );
                        })}
                    </div>
                );
            }
            return (
                <label className="inline-flex items-center gap-2 text-xs text-[var(--text-primary)]">
                    <input
                        type="checkbox"
                        checked={Boolean(value)}
                        disabled={disabled}
                        onChange={(e) => onChange(e.target.checked)}
                    />
                    <span>{field.description ?? field.name}</span>
                </label>
            );
        }

        case 'user_picker':
            return (
                <Combobox
                    disabled={disabled}
                    value={primitiveStr(value) || '__none__'}
                    onValueChange={(val) => onChange(val === '__none__' ? null : Number(val))}
                    placeholder={t('ui.selectUser')}
                    searchPlaceholder={t('common.search')}
                    emptyText={t('common.noResults')}
                    className="h-8 text-xs"
                    options={[
                        { value: '__none__', label: t('common.none') },
                        ...users.map((u) => ({
                            value: String(u.id),
                            label: u.email ? `${u.name} (${u.email})` : u.name,
                            keywords: u.email,
                        })),
                    ]}
                />
            );

        case 'multi_user_picker': {
            const selected = Array.isArray(value) ? value.map(Number) : [];
            return (
                <div className="flex max-h-32 flex-wrap gap-1.5 overflow-y-auto rounded-md border border-[var(--border-subtle)] p-2">
                    {users.map((u) => {
                        const checked = selected.includes(u.id);
                        return (
                            <label
                                key={u.id}
                                className={`inline-flex cursor-pointer items-center gap-1 rounded px-2 py-0.5 text-xs ${
                                    checked
                                        ? 'bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                        : 'bg-[var(--bg-subtle)] text-[var(--text-secondary)]'
                                }`}
                            >
                                <input
                                    type="checkbox"
                                    checked={checked}
                                    disabled={disabled}
                                    onChange={(e) => {
                                        if (e.target.checked) onChange([...selected, u.id]);
                                        else onChange(selected.filter((x) => x !== u.id));
                                    }}
                                />
                                <span>{u.name}</span>
                            </label>
                        );
                    })}
                </div>
            );
        }

        case 'labels': {
            const tags = Array.isArray(value) ? value.map(String) : [];
            const addTag = () => {
                const trimmed = labelDraft.trim();
                if (!trimmed) return;
                if (!tags.includes(trimmed)) {
                    onChange([...tags, trimmed]);
                }
                setLabelDraft('');
            };
            return (
                <div className="space-y-1.5">
                    <div className="flex flex-wrap gap-1">
                        {tags.map((tag) => (
                            <span
                                key={tag}
                                className="inline-flex items-center gap-1 rounded bg-[var(--bg-subtle)] px-2 py-0.5 text-xs text-[var(--text-primary)]"
                            >
                                {tag}
                                {!disabled && (
                                    <button
                                        type="button"
                                        onClick={() => onChange(tags.filter((x) => x !== tag))}
                                        className="text-[var(--text-muted)] hover:text-rose-500"
                                    >
                                        ×
                                    </button>
                                )}
                            </span>
                        ))}
                    </div>
                    {!disabled && (
                        <Input
                            value={labelDraft}
                            onChange={(e) => setLabelDraft(e.target.value)}
                            onKeyDown={(e) => {
                                if (e.key === 'Enter' || e.key === ',') {
                                    e.preventDefault();
                                    addTag();
                                }
                            }}
                            onBlur={addTag}
                            placeholder={t('ui.addTagPlaceholder')}
                            className="h-7 text-xs"
                        />
                    )}
                </div>
            );
        }
    }
}
