import { Link } from '@inertiajs/react';
import { Lock } from 'lucide-react';
import { useEffect, useState } from 'react';
import { IssuePicker, PersonLabel, PersonPicker } from '@/components/docs/DatabasePickers';
import { Badge } from '@/components/ui/badge';
import { Checkbox } from '@/components/ui/checkbox';
import { Input } from '@/components/ui/input';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { useTranslation } from '@/i18n';
import type { UserSummary } from '@/types/auth';
import type { DocIssuePreview } from '@/types/docs';
import type { DatabaseColumnDef, DatabaseRelation } from './InlineDatabaseView';

const NONE_VALUE = '__none__';

export function formatCellString(v: unknown): string {
    if (typeof v === 'string') return v;
    if (typeof v === 'number' || typeof v === 'boolean') return String(v);
    return '';
}

export function relationTitles(relation: DatabaseRelation | undefined, value: unknown): string[] {
    if (!Array.isArray(value)) return [];
    return value.flatMap((id) => relation?.rows.find((row) => row.id === id)?.title ?? []);
}

export function DatabaseCellEditor({
    col,
    value,
    canEdit,
    issuePreviews,
    personUsers,
    relation,
    autoFocus = false,
    onChange,
}: {
    col: DatabaseColumnDef;
    value: unknown;
    canEdit: boolean;
    issuePreviews: Record<string, DocIssuePreview>;
    personUsers: Record<string, UserSummary>;
    relation?: DatabaseRelation;
    autoFocus?: boolean;
    onChange: (next: unknown) => void;
}) {
    const { t } = useTranslation();
    const [draft, setDraft] = useState<string>(() => formatCellString(value));

    useEffect(() => {
        setDraft(formatCellString(value));
    }, [value]);

    if (col.type === 'relation') {
        const ids = Array.isArray(value) ? (value as number[]) : [];
        const titles = relationTitles(relation, ids).join(', ');
        if (!canEdit) return <span>{titles}</span>;
        return (
            <Popover>
                <PopoverTrigger asChild>
                    <button
                        type="button"
                        className="min-h-6 w-full cursor-pointer truncate text-left"
                        aria-label={col.name}
                    >
                        {titles || <span className="text-[var(--text-muted)]">—</span>}
                    </button>
                </PopoverTrigger>
                <PopoverContent align="start" className="max-h-64 w-64 space-y-1 overflow-y-auto p-2">
                    {(relation?.rows ?? []).map((row) => (
                        <label key={row.id} className="flex cursor-pointer items-center gap-2 text-xs">
                            <Checkbox
                                checked={ids.includes(row.id)}
                                onCheckedChange={(on) => {
                                    const next = on ? [...ids, row.id] : ids.filter((id) => id !== row.id);
                                    onChange(next.length > 0 ? next : null);
                                }}
                            />
                            <span className="truncate">{row.title}</span>
                        </label>
                    ))}
                </PopoverContent>
            </Popover>
        );
    }

    if (col.type === 'rollup' || col.type === 'formula') {
        const shown = typeof value === 'number' ? Math.round(value * 100) / 100 : value;
        return (
            <span className="text-[var(--text-secondary)]">
                {typeof shown === 'string' || typeof shown === 'number' || typeof shown === 'boolean'
                    ? String(shown)
                    : ''}
            </span>
        );
    }

    if (col.type === 'checkbox') {
        const checked = Boolean(value);
        return (
            <div className="flex justify-center">
                <Checkbox
                    checked={checked}
                    disabled={!canEdit}
                    onCheckedChange={(next) => onChange(Boolean(next))}
                    aria-label={col.name}
                />
            </div>
        );
    }

    if (col.type === 'select' || col.type === 'status') {
        const current = typeof value === 'string' ? value : '';
        const listed = col.options ?? [];
        // An option taken off the list stays on the rows that use it.
        const options = current && !listed.includes(current) ? [...listed, current] : listed;
        if (!canEdit || options.length === 0) {
            return current ? (
                <Badge variant={col.type === 'status' ? 'primary' : 'default'} className="text-[11px]">
                    {current}
                </Badge>
            ) : (
                <span className="text-[var(--text-muted)]">—</span>
            );
        }
        return (
            <Select value={current || NONE_VALUE} onValueChange={(val) => onChange(val === NONE_VALUE ? null : val)}>
                <SelectTrigger className="h-7 border-transparent bg-transparent shadow-none px-1.5 text-xs hover:border-[var(--border-subtle)]">
                    <SelectValue placeholder="—" />
                </SelectTrigger>
                <SelectContent>
                    <SelectItem value={NONE_VALUE} className="text-xs">
                        —
                    </SelectItem>
                    {options.map((opt) => (
                        <SelectItem key={opt} value={opt} className="text-xs">
                            {opt}
                        </SelectItem>
                    ))}
                </SelectContent>
            </Select>
        );
    }

    if (col.type === 'issue_link') {
        const key = typeof value === 'string' ? value.trim().toUpperCase() : '';
        const preview = key ? issuePreviews[key] : undefined;
        const chip = !key ? null : preview?.restricted ? (
            <span
                data-restricted="true"
                className="inline-flex min-w-0 items-center gap-1 rounded bg-[var(--bg-subtle)] px-1.5 py-0.5 font-mono text-[11px] text-[var(--text-muted)]"
            >
                <Lock className="h-2.5 w-2.5" />[{key}] ({t('docs.issueEmbed.restricted')})
            </span>
        ) : (
            <Link
                href={preview?.url ?? `/browse/${key}`}
                className="inline-flex min-w-0 items-center gap-1 rounded bg-[var(--accent-subtle)] px-1.5 py-0.5 text-[11px] text-[var(--accent-fg)] hover:underline"
            >
                <span className="font-mono font-semibold">{key}</span>
                <span className="truncate text-[var(--text-primary)]">{preview?.summary}</span>
            </Link>
        );
        if (!canEdit) return chip ?? <span className="text-[var(--text-muted)]">—</span>;
        return (
            <div className="flex min-w-0 items-center gap-1">
                {chip}
                <IssuePicker label={col.name} value={key || null} onPick={onChange} />
            </div>
        );
    }

    if (col.type === 'person') {
        const uid = Number(value) || 0;
        const user = personUsers[String(uid)];
        const shown = user ? (
            <PersonLabel name={user.name} avatarUrl={user.avatar_url} />
        ) : uid > 0 ? (
            <span className="text-[var(--text-muted)]">{t('docs.database.formerMember')}</span>
        ) : null;
        if (!canEdit) return shown ?? <span className="text-[var(--text-muted)]">—</span>;
        return (
            <PersonPicker label={col.name} value={uid || null} onPick={onChange}>
                {shown}
            </PersonPicker>
        );
    }

    if (!canEdit) {
        return <span className="text-[var(--text-primary)]">{draft || '—'}</span>;
    }

    return (
        <Input
            type={col.type === 'number' ? 'number' : col.type === 'date' ? 'date' : 'text'}
            autoFocus={autoFocus}
            aria-label={col.name}
            title={draft}
            onKeyDown={(e) => {
                if (e.key === 'Enter' && !e.nativeEvent.isComposing) e.currentTarget.blur();
            }}
            value={draft}
            onChange={(e) => setDraft(e.target.value)}
            onBlur={() => {
                const prev = formatCellString(value);
                if (draft !== prev) {
                    if (col.type === 'number') {
                        const n = Number(draft);
                        onChange(draft.trim() === '' ? null : Number.isFinite(n) ? n : prev);
                    } else {
                        onChange(draft.trim() || null);
                    }
                }
            }}
            className="h-7 border-transparent bg-transparent shadow-none px-1.5 text-xs hover:border-[var(--border-subtle)] focus:border-[var(--accent-primary)] focus:bg-[var(--bg-canvas)]"
        />
    );
}
