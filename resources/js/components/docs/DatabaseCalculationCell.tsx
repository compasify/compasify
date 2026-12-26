import { ChevronDown } from 'lucide-react';
import type { DatabaseColumnDef, DatabaseColumnType } from '@/components/docs/InlineDatabaseView';
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuRadioGroup,
    DropdownMenuRadioItem,
    DropdownMenuSeparator,
    DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import { useTranslation } from '@/i18n';
import { calculate, calculationsFor, type DatabaseCalculation } from '@/lib/databaseCalculations';

/** The figures a column can show, as menu items. */
export function CalculationChoices({
    type,
    chosen,
    onChange,
}: {
    type: DatabaseColumnType;
    chosen: DatabaseCalculation | undefined;
    onChange: (next: DatabaseCalculation | null) => void;
}) {
    const { t } = useTranslation();
    const choices = calculationsFor(type);
    const kind = chosen && choices.includes(chosen) ? chosen : null;
    return (
        <>
            <DropdownMenuRadioGroup value={kind ?? ''} onValueChange={(next) => onChange(next as DatabaseCalculation)}>
                {choices.map((choice) => (
                    <DropdownMenuRadioItem key={choice} value={choice} className="text-xs">
                        {t(`docs.database.calc_${choice}`)}
                    </DropdownMenuRadioItem>
                ))}
            </DropdownMenuRadioGroup>
            {kind && (
                <>
                    <DropdownMenuSeparator />
                    <DropdownMenuItem className="text-xs" onSelect={() => onChange(null)}>
                        {t('docs.database.calculateNone')}
                    </DropdownMenuItem>
                </>
            )}
        </>
    );
}

/** The figure under one column of a data table, and the menu that picks what it is. */
export function DatabaseCalculationCell({
    column,
    values,
    chosen,
    canEdit,
    onChange,
}: {
    column: DatabaseColumnDef;
    values: unknown[];
    chosen: DatabaseCalculation | undefined;
    canEdit: boolean;
    onChange: (next: DatabaseCalculation | null) => void;
}) {
    const { t, locale } = useTranslation();
    const choices = calculationsFor(column.type);
    const kind = chosen && choices.includes(chosen) ? chosen : null;
    const figure = kind && (
        <>
            <span className="truncate text-[var(--text-muted)]">{t(`docs.database.calc_${kind}`)}</span>
            <span className="font-semibold text-[var(--text-primary)] tabular-nums">
                {calculate(kind, values, locale) ?? '—'}
            </span>
        </>
    );
    if (!canEdit) return <span className="flex h-8 items-center gap-1.5 px-1.5">{figure}</span>;

    return (
        <DropdownMenu>
            <DropdownMenuTrigger
                className="flex h-8 w-full min-w-0 cursor-pointer items-center gap-1.5 rounded px-1.5 text-left text-xs hover:bg-[var(--bg-hover)] focus-visible:ring-2 focus-visible:ring-[var(--accent-primary)] focus-visible:outline-none"
                aria-label={t('docs.database.calculateColumn', { name: column.name })}
            >
                {figure ?? <span className="text-[var(--text-muted)]">{t('docs.database.calculate')}</span>}
                <ChevronDown className="h-3 w-3 shrink-0 text-[var(--text-muted)]" />
            </DropdownMenuTrigger>
            <DropdownMenuContent align="start" className="w-52">
                <CalculationChoices type={column.type} chosen={chosen} onChange={onChange} />
            </DropdownMenuContent>
        </DropdownMenu>
    );
}
