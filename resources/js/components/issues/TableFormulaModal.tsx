import { Trash2 } from 'lucide-react';
import { useEffect, useMemo, useState } from 'react';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Textarea } from '@/components/ui/textarea';
import { useTranslation } from '@/i18n';
import { validateFormulaExpression } from '@/lib/views/formulaEngine';
import type { CustomFieldDto } from '@/types/search';
import type {
    FormulaColumnConfig,
    FormulaFormat,
    RollupAggregation,
    RollupColumnConfig,
    RollupScope,
} from '@/types/views';

function slugifyKey(raw: string): string {
    return raw
        .toLowerCase()
        .replace(/[^a-z0-9_]+/g, '_')
        .replace(/^_+|_+$/g, '')
        .slice(0, 48);
}

const FORMULA_FORMATS: FormulaFormat[] = ['number', 'percent', 'currency', 'text', 'boolean', 'date'];

export function TableFormulaModal({
    open,
    onOpenChange,
    initial,
    customFields,
    rollupColumns,
    onSave,
    onDelete,
}: {
    open: boolean;
    onOpenChange: (open: boolean) => void;
    initial: FormulaColumnConfig | null;
    customFields: CustomFieldDto[];
    rollupColumns: RollupColumnConfig[];
    onSave: (col: FormulaColumnConfig) => void;
    onDelete?: (id: string) => void;
}) {
    const { t } = useTranslation();
    const [name, setName] = useState('');
    const [key, setKey] = useState('');
    const [keyTouched, setKeyTouched] = useState(false);
    const [expression, setExpression] = useState('');
    const [format, setFormat] = useState<FormulaFormat>('number');

    useEffect(() => {
        if (open) {
            setName(initial?.name ?? '');
            setKey(initial?.key ?? '');
            setKeyTouched(Boolean(initial));
            setExpression(initial?.expression ?? '{story_points} * 2');
            setFormat(initial?.format ?? 'number');
        }
    }, [open, initial]);

    const validation = useMemo(() => validateFormulaExpression(expression), [expression]);

    const quickFieldChips = useMemo(() => {
        const base = [
            '{story_points}',
            '{time_spent_minutes}',
            '{original_estimate_minutes}',
            '{remaining_estimate_minutes}',
            '{due_date}',
            '{start_date}',
            '{status}',
            '{priority_rank}',
        ];
        for (const cf of customFields.slice(0, 4)) {
            base.push(`{cf_${cf.id}}`);
        }
        for (const ru of rollupColumns.slice(0, 3)) {
            base.push(`{rollup.${ru.key}}`);
        }
        return base;
    }, [customFields, rollupColumns]);

    const handleSubmit = (e: React.FormEvent) => {
        e.preventDefault();
        const trimmedName = name.trim();
        const resolvedKey = slugifyKey(key || trimmedName);
        if (!trimmedName || !resolvedKey || !validation.valid) return;

        onSave({
            id: initial?.id ?? `f_${Date.now()}`,
            key: resolvedKey,
            name: trimmedName,
            expression: expression.trim(),
            format,
        });
        onOpenChange(false);
    };

    return (
        <Dialog open={open} onOpenChange={onOpenChange}>
            <DialogContent className="max-w-lg" data-testid="table-formula-modal">
                <DialogHeader>
                    <DialogTitle>
                        {initial ? t('views.table.editFormulaColumn') : t('views.table.addFormulaColumn')}
                    </DialogTitle>
                </DialogHeader>
                <form onSubmit={handleSubmit} className="space-y-4">
                    <div className="grid grid-cols-2 gap-3">
                        <div className="space-y-1">
                            <Label htmlFor="formula-name">{t('views.table.formulaName')}</Label>
                            <Input
                                id="formula-name"
                                value={name}
                                onChange={(e) => {
                                    const next = e.target.value;
                                    setName(next);
                                    if (!keyTouched) {
                                        setKey(slugifyKey(next));
                                    }
                                }}
                                required
                                maxLength={120}
                            />
                        </div>
                        <div className="space-y-1">
                            <Label htmlFor="formula-key">{t('views.table.formulaKey')}</Label>
                            <Input
                                id="formula-key"
                                value={key}
                                onChange={(e) => {
                                    setKeyTouched(true);
                                    setKey(slugifyKey(e.target.value));
                                }}
                                required
                                maxLength={64}
                                className="font-mono text-xs"
                            />
                        </div>
                    </div>

                    <div className="space-y-1.5">
                        <Label htmlFor="formula-expr">{t('views.table.formulaExpression')}</Label>
                        <Textarea
                            id="formula-expr"
                            rows={3}
                            value={expression}
                            onChange={(e) => setExpression(e.target.value)}
                            maxLength={500}
                            className="font-mono text-xs"
                            required
                        />
                        <p className="text-[11px] text-[var(--text-muted)]">{t('views.table.formulaHelp')}</p>
                        {!validation.valid && (
                            <p className="text-xs text-[var(--danger-fg)]">
                                {validation.error ?? t('views.table.formulaInvalid')}
                            </p>
                        )}
                        <div className="flex flex-wrap gap-1 pt-1">
                            {quickFieldChips.map((chip) => (
                                <button
                                    key={chip}
                                    type="button"
                                    onClick={() =>
                                        setExpression(
                                            (prev) => `${prev}${prev.endsWith(' ') || prev === '' ? '' : ' '}${chip}`,
                                        )
                                    }
                                    className="rounded border border-[var(--border-subtle)] bg-[var(--bg-subtle)] px-1.5 py-0.5 font-mono text-[10px] text-[var(--text-secondary)] hover:border-[var(--accent-fg)]"
                                >
                                    {chip}
                                </button>
                            ))}
                        </div>
                    </div>

                    <div className="space-y-1">
                        <Label>{t('views.table.formulaFormat')}</Label>
                        <Select value={format} onValueChange={(v) => setFormat(v as FormulaFormat)}>
                            <SelectTrigger>
                                <SelectValue />
                            </SelectTrigger>
                            <SelectContent>
                                {FORMULA_FORMATS.map((fmt) => (
                                    <SelectItem key={fmt} value={fmt}>
                                        {fmt}
                                    </SelectItem>
                                ))}
                            </SelectContent>
                        </Select>
                    </div>

                    <div className="flex items-center justify-between gap-2 pt-2">
                        <div>
                            {initial && onDelete && (
                                <Button
                                    type="button"
                                    variant="destructive"
                                    size="sm"
                                    onClick={() => {
                                        onDelete(initial.id);
                                        onOpenChange(false);
                                    }}
                                >
                                    <Trash2 className="h-3.5 w-3.5" />
                                    <span>{t('common.delete')}</span>
                                </Button>
                            )}
                        </div>
                        <div className="flex gap-2">
                            <Button type="button" variant="ghost" onClick={() => onOpenChange(false)}>
                                {t('common.cancel')}
                            </Button>
                            <Button type="submit" disabled={!validation.valid || !name.trim()}>
                                {t('common.save')}
                            </Button>
                        </div>
                    </div>
                </form>
            </DialogContent>
        </Dialog>
    );
}

export function TableRollupModal({
    open,
    onOpenChange,
    initial,
    customFields,
    onSave,
    onDelete,
}: {
    open: boolean;
    onOpenChange: (open: boolean) => void;
    initial: RollupColumnConfig | null;
    customFields: CustomFieldDto[];
    onSave: (col: RollupColumnConfig) => void;
    onDelete?: (id: string) => void;
}) {
    const { t } = useTranslation();
    const [name, setName] = useState('');
    const [key, setKey] = useState('');
    const [keyTouched, setKeyTouched] = useState(false);
    const [sourceField, setSourceField] = useState('story_points');
    const [aggregation, setAggregation] = useState<RollupAggregation>('sum');
    const [scope, setScope] = useState<RollupScope>('direct');

    useEffect(() => {
        if (open) {
            setName(initial?.name ?? '');
            setKey(initial?.key ?? '');
            setKeyTouched(Boolean(initial));
            setSourceField(initial?.source_field ?? 'story_points');
            setAggregation(initial?.aggregation ?? 'sum');
            setScope(initial?.scope ?? 'direct');
        }
    }, [open, initial]);

    const sourceOptions = useMemo(() => {
        const base = [
            { value: 'story_points', label: t('views.table.columnsPoints') },
            { value: 'time_spent_minutes', label: t('views.table.columnsTimeSpent') },
            { value: 'original_estimate_minutes', label: t('views.table.columnsOriginalEstimate') },
            { value: 'remaining_estimate_minutes', label: t('views.table.columnsRemainingEstimate') },
            { value: 'due_date', label: t('views.table.columnsDueDate') },
            { value: 'start_date', label: t('views.table.columnsStartDate') },
            { value: 'status', label: t('views.table.columnsStatus') },
        ];
        for (const cf of customFields) {
            if (cf.field_type === 'number' || cf.field_type === 'date' || cf.field_type === 'datetime') {
                base.push({ value: `cf_${cf.id}`, label: cf.name });
            }
        }
        return base;
    }, [customFields, t]);

    const handleSubmit = (e: React.FormEvent) => {
        e.preventDefault();
        const trimmedName = name.trim();
        const resolvedKey = slugifyKey(key || trimmedName);
        if (!trimmedName || !resolvedKey) return;

        onSave({
            id: initial?.id ?? `r_${Date.now()}`,
            key: resolvedKey,
            name: trimmedName,
            source_field: sourceField,
            aggregation,
            scope,
            format:
                aggregation === 'percent_done'
                    ? 'percent'
                    : sourceField === 'due_date' || sourceField === 'start_date'
                      ? 'date'
                      : 'number',
        });
        onOpenChange(false);
    };

    return (
        <Dialog open={open} onOpenChange={onOpenChange}>
            <DialogContent className="max-w-md" data-testid="table-rollup-modal">
                <DialogHeader>
                    <DialogTitle>
                        {initial ? t('views.table.editRollupColumn') : t('views.table.addRollupColumn')}
                    </DialogTitle>
                </DialogHeader>
                <form onSubmit={handleSubmit} className="space-y-4">
                    <div className="grid grid-cols-2 gap-3">
                        <div className="space-y-1">
                            <Label htmlFor="rollup-name">{t('views.table.rollupName')}</Label>
                            <Input
                                id="rollup-name"
                                value={name}
                                onChange={(e) => {
                                    const next = e.target.value;
                                    setName(next);
                                    if (!keyTouched) {
                                        setKey(slugifyKey(next));
                                    }
                                }}
                                required
                                maxLength={120}
                            />
                        </div>
                        <div className="space-y-1">
                            <Label htmlFor="rollup-key">{t('views.table.formulaKey')}</Label>
                            <Input
                                id="rollup-key"
                                value={key}
                                onChange={(e) => {
                                    setKeyTouched(true);
                                    setKey(slugifyKey(e.target.value));
                                }}
                                required
                                maxLength={64}
                                className="font-mono text-xs"
                            />
                        </div>
                    </div>

                    <div className="space-y-1">
                        <Label>{t('views.table.rollupSourceField')}</Label>
                        <Select value={sourceField} onValueChange={setSourceField}>
                            <SelectTrigger>
                                <SelectValue />
                            </SelectTrigger>
                            <SelectContent>
                                {sourceOptions.map((opt) => (
                                    <SelectItem key={opt.value} value={opt.value}>
                                        {opt.label}
                                    </SelectItem>
                                ))}
                            </SelectContent>
                        </Select>
                    </div>

                    <div className="grid grid-cols-2 gap-3">
                        <div className="space-y-1">
                            <Label>{t('views.table.rollupAggregation')}</Label>
                            <Select value={aggregation} onValueChange={(v) => setAggregation(v as RollupAggregation)}>
                                <SelectTrigger>
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    <SelectItem value="sum">{t('views.table.aggSum')}</SelectItem>
                                    <SelectItem value="avg">{t('views.table.aggAvg')}</SelectItem>
                                    <SelectItem value="min">{t('views.table.aggMin')}</SelectItem>
                                    <SelectItem value="max">{t('views.table.aggMax')}</SelectItem>
                                    <SelectItem value="count">{t('views.table.aggCount')}</SelectItem>
                                    <SelectItem value="percent_done">{t('views.table.aggPercentDone')}</SelectItem>
                                </SelectContent>
                            </Select>
                        </div>
                        <div className="space-y-1">
                            <Label>{t('views.table.rollupScope')}</Label>
                            <Select value={scope} onValueChange={(v) => setScope(v as RollupScope)}>
                                <SelectTrigger>
                                    <SelectValue />
                                </SelectTrigger>
                                <SelectContent>
                                    <SelectItem value="direct">{t('views.table.rollupDirect')}</SelectItem>
                                    <SelectItem value="subtree">{t('views.table.rollupSubtree')}</SelectItem>
                                </SelectContent>
                            </Select>
                        </div>
                    </div>

                    <div className="flex items-center justify-between gap-2 pt-2">
                        <div>
                            {initial && onDelete && (
                                <Button
                                    type="button"
                                    variant="destructive"
                                    size="sm"
                                    onClick={() => {
                                        onDelete(initial.id);
                                        onOpenChange(false);
                                    }}
                                >
                                    <Trash2 className="h-3.5 w-3.5" />
                                    <span>{t('common.delete')}</span>
                                </Button>
                            )}
                        </div>
                        <div className="flex gap-2">
                            <Button type="button" variant="ghost" onClick={() => onOpenChange(false)}>
                                {t('common.cancel')}
                            </Button>
                            <Button type="submit" disabled={!name.trim()}>
                                {t('common.save')}
                            </Button>
                        </div>
                    </div>
                </form>
            </DialogContent>
        </Dialog>
    );
}
