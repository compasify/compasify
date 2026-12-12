import { ArrowDown, ArrowUp, Plus, Trash2 } from 'lucide-react';
import { useEffect, useMemo, useState } from 'react';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Switch } from '@/components/ui/switch';
import { useTranslation } from '@/i18n';
import { CONDITIONAL_TONE_CLASSES } from '@/lib/views/conditionalFormatting';
import { cn } from '@/lib/utils';
import type { CustomFieldDto } from '@/types/search';
import type {
    ConditionalFormattingRule,
    ConditionalOperator,
    ConditionalTone,
    FormulaColumnConfig,
    RollupColumnConfig,
} from '@/types/views';

const OPERATORS_WITHOUT_VALUE: ConditionalOperator[] = ['is_empty', 'is_not_empty', 'is_overdue'];

export function TableFormattingModal({
    open,
    onOpenChange,
    rules,
    customFields,
    formulaColumns,
    rollupColumns,
    onSave,
}: {
    open: boolean;
    onOpenChange: (open: boolean) => void;
    rules: ConditionalFormattingRule[];
    customFields: CustomFieldDto[];
    formulaColumns: FormulaColumnConfig[];
    rollupColumns: RollupColumnConfig[];
    onSave: (nextRules: ConditionalFormattingRule[]) => void;
}) {
    const { t } = useTranslation();
    const [draftRules, setDraftRules] = useState<ConditionalFormattingRule[]>(rules);

    useEffect(() => {
        if (open) {
            setDraftRules([...rules].sort((a, b) => a.priority - b.priority));
        }
    }, [open, rules]);

    const fieldOptions = useMemo(() => {
        const list = [
            { value: 'status', label: t('views.table.columnsStatus') },
            { value: 'priority', label: t('views.table.columnsPriority') },
            { value: 'issue_type', label: t('views.table.columnsType') },
            { value: 'assignee', label: t('views.table.columnsAssignee') },
            { value: 'story_points', label: t('views.table.columnsPoints') },
            { value: 'due_date', label: t('views.table.columnsDueDate') },
            { value: 'start_date', label: t('views.table.columnsStartDate') },
            { value: 'time_spent_minutes', label: t('views.table.columnsTimeSpent') },
            { value: 'summary', label: t('views.table.columnsSummary') },
            { value: 'labels', label: t('views.table.columnsLabels') },
        ];
        for (const cf of customFields) {
            list.push({ value: `cf_${cf.id}`, label: cf.name });
        }
        for (const fc of formulaColumns) {
            list.push({ value: `formula:${fc.key}`, label: fc.name });
        }
        for (const rc of rollupColumns) {
            list.push({ value: `rollup:${rc.key}`, label: rc.name });
        }
        return list;
    }, [customFields, formulaColumns, rollupColumns, t]);

    const operatorOptions: { value: ConditionalOperator; label: string }[] = [
        { value: 'eq', label: t('views.table.opEq') },
        { value: 'neq', label: t('views.table.opNeq') },
        { value: 'contains', label: t('views.table.opContains') },
        { value: 'gt', label: t('views.table.opGt') },
        { value: 'gte', label: t('views.table.opGte') },
        { value: 'lt', label: t('views.table.opLt') },
        { value: 'lte', label: t('views.table.opLte') },
        { value: 'between', label: t('views.table.opBetween') },
        { value: 'is_empty', label: t('views.table.opIsEmpty') },
        { value: 'is_not_empty', label: t('views.table.opIsNotEmpty') },
        { value: 'is_overdue', label: t('views.table.opIsOverdue') },
    ];

    const toneOptions: { value: ConditionalTone; label: string }[] = [
        { value: 'danger', label: t('views.table.toneDanger') },
        { value: 'warning', label: t('views.table.toneWarning') },
        { value: 'success', label: t('views.table.toneSuccess') },
        { value: 'info', label: t('views.table.toneInfo') },
        { value: 'purple', label: t('views.table.tonePurple') },
        { value: 'neutral', label: t('views.table.toneNeutral') },
    ];

    const addRule = () => {
        setDraftRules((prev) => [
            ...prev,
            {
                id: `rule_${Date.now()}_${prev.length}`,
                enabled: true,
                priority: prev.length + 1,
                field: 'due_date',
                operator: 'is_overdue',
                value: '',
                value_to: '',
                target: 'row',
                tone: 'danger',
            },
        ]);
    };

    const updateRule = (id: string, patch: Partial<ConditionalFormattingRule>) => {
        setDraftRules((prev) => prev.map((r) => (r.id === id ? { ...r, ...patch } : r)));
    };

    const moveRule = (idx: number, dir: -1 | 1) => {
        const target = idx + dir;
        if (target < 0 || target >= draftRules.length) return;
        const copy = [...draftRules];
        const [item] = copy.splice(idx, 1);
        copy.splice(target, 0, item);
        setDraftRules(copy.map((r, i) => ({ ...r, priority: i + 1 })));
    };

    const handleSave = () => {
        const normalized = draftRules.map((r, idx) => ({
            ...r,
            priority: idx + 1,
        }));
        onSave(normalized);
        onOpenChange(false);
    };

    return (
        <Dialog open={open} onOpenChange={onOpenChange}>
            <DialogContent className="max-w-2xl" data-testid="table-formatting-modal">
                <DialogHeader>
                    <DialogTitle>{t('views.table.conditionalFormatting')}</DialogTitle>
                </DialogHeader>

                <div className="max-h-[60vh] space-y-3 overflow-y-auto pr-1">
                    {draftRules.map((rule, idx) => {
                        const needsValue = !OPERATORS_WITHOUT_VALUE.includes(rule.operator);
                        const needsSecondValue = rule.operator === 'between';

                        return (
                            <div
                                key={rule.id}
                                className="space-y-2.5 rounded-lg border border-[var(--border-default)] bg-[var(--bg-surface)] p-3"
                            >
                                <div className="flex items-center justify-between gap-2">
                                    <div className="flex items-center gap-2">
                                        <Switch
                                            checked={rule.enabled}
                                            onCheckedChange={(checked) => updateRule(rule.id, { enabled: checked })}
                                        />
                                        <span
                                            className={cn(
                                                'rounded px-2 py-0.5 text-[11px] font-medium',
                                                CONDITIONAL_TONE_CLASSES[rule.tone],
                                            )}
                                        >
                                            #{idx + 1}
                                        </span>
                                    </div>
                                    <div className="flex items-center gap-1">
                                        <Button
                                            type="button"
                                            variant="ghost"
                                            size="sm"
                                            className="h-7 w-7 p-0"
                                            disabled={idx === 0}
                                            onClick={() => moveRule(idx, -1)}
                                        >
                                            <ArrowUp className="h-3.5 w-3.5" />
                                        </Button>
                                        <Button
                                            type="button"
                                            variant="ghost"
                                            size="sm"
                                            className="h-7 w-7 p-0"
                                            disabled={idx === draftRules.length - 1}
                                            onClick={() => moveRule(idx, 1)}
                                        >
                                            <ArrowDown className="h-3.5 w-3.5" />
                                        </Button>
                                        <Button
                                            type="button"
                                            variant="ghost"
                                            size="sm"
                                            className="h-7 w-7 p-0 text-[var(--danger-fg)]"
                                            onClick={() =>
                                                setDraftRules((prev) => prev.filter((r) => r.id !== rule.id))
                                            }
                                        >
                                            <Trash2 className="h-3.5 w-3.5" />
                                        </Button>
                                    </div>
                                </div>

                                <div className="grid grid-cols-1 gap-2 sm:grid-cols-4">
                                    <div className="space-y-1">
                                        <Label className="text-[11px]">{t('views.table.ruleField')}</Label>
                                        <Select
                                            value={rule.field}
                                            onValueChange={(v) => updateRule(rule.id, { field: v })}
                                        >
                                            <SelectTrigger className="h-8 text-xs">
                                                <SelectValue />
                                            </SelectTrigger>
                                            <SelectContent>
                                                {fieldOptions.map((opt) => (
                                                    <SelectItem key={opt.value} value={opt.value}>
                                                        {opt.label}
                                                    </SelectItem>
                                                ))}
                                            </SelectContent>
                                        </Select>
                                    </div>

                                    <div className="space-y-1">
                                        <Label className="text-[11px]">{t('views.table.ruleOperator')}</Label>
                                        <Select
                                            value={rule.operator}
                                            onValueChange={(v) =>
                                                updateRule(rule.id, { operator: v as ConditionalOperator })
                                            }
                                        >
                                            <SelectTrigger className="h-8 text-xs">
                                                <SelectValue />
                                            </SelectTrigger>
                                            <SelectContent>
                                                {operatorOptions.map((opt) => (
                                                    <SelectItem key={opt.value} value={opt.value}>
                                                        {opt.label}
                                                    </SelectItem>
                                                ))}
                                            </SelectContent>
                                        </Select>
                                    </div>

                                    <div className="space-y-1">
                                        <Label className="text-[11px]">{t('views.table.ruleTarget')}</Label>
                                        <Select
                                            value={rule.target}
                                            onValueChange={(v) => updateRule(rule.id, { target: v as 'row' | 'cell' })}
                                        >
                                            <SelectTrigger className="h-8 text-xs">
                                                <SelectValue />
                                            </SelectTrigger>
                                            <SelectContent>
                                                <SelectItem value="row">{t('views.table.targetRow')}</SelectItem>
                                                <SelectItem value="cell">{t('views.table.targetCell')}</SelectItem>
                                            </SelectContent>
                                        </Select>
                                    </div>

                                    <div className="space-y-1">
                                        <Label className="text-[11px]">{t('views.table.ruleTone')}</Label>
                                        <Select
                                            value={rule.tone}
                                            onValueChange={(v) => updateRule(rule.id, { tone: v as ConditionalTone })}
                                        >
                                            <SelectTrigger className="h-8 text-xs">
                                                <SelectValue />
                                            </SelectTrigger>
                                            <SelectContent>
                                                {toneOptions.map((opt) => (
                                                    <SelectItem key={opt.value} value={opt.value}>
                                                        {opt.label}
                                                    </SelectItem>
                                                ))}
                                            </SelectContent>
                                        </Select>
                                    </div>
                                </div>

                                {needsValue && (
                                    <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
                                        <div className="space-y-1">
                                            <Label className="text-[11px]">{t('views.table.ruleValue')}</Label>
                                            <Input
                                                value={rule.value ?? ''}
                                                onChange={(e) => updateRule(rule.id, { value: e.target.value })}
                                                className="h-8 text-xs"
                                            />
                                        </div>
                                        {needsSecondValue && (
                                            <div className="space-y-1">
                                                <Label className="text-[11px]">{t('views.table.ruleValueTo')}</Label>
                                                <Input
                                                    value={rule.value_to ?? ''}
                                                    onChange={(e) => updateRule(rule.id, { value_to: e.target.value })}
                                                    className="h-8 text-xs"
                                                />
                                            </div>
                                        )}
                                    </div>
                                )}
                            </div>
                        );
                    })}

                    <Button type="button" variant="outline" size="sm" onClick={addRule}>
                        <Plus className="h-3.5 w-3.5" />
                        <span>{t('views.table.addRule')}</span>
                    </Button>
                </div>

                <div className="flex justify-end gap-2 pt-2">
                    <Button type="button" variant="ghost" onClick={() => onOpenChange(false)}>
                        {t('common.cancel')}
                    </Button>
                    <Button type="button" onClick={handleSave}>
                        {t('common.save')}
                    </Button>
                </div>
            </DialogContent>
        </Dialog>
    );
}
