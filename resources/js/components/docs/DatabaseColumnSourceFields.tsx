import { useEffect, useState } from 'react';
import { Input } from '@/components/ui/input';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { useTranslation } from '@/i18n';
import { docsRequest } from '@/lib/docsApi';
import type { DatabaseColumnDef, DatabaseColumnType, DatabaseRelation } from './InlineDatabaseView';

export type ColumnSource = Pick<
    DatabaseColumnDef,
    'database_id' | 'relation_column_id' | 'target_column_id' | 'aggregate' | 'expression'
>;

const AGGREGATES = ['count', 'sum', 'avg', 'min', 'max', 'list'] as const;

/** Whether the new column has everything it needs to be added. */
export function columnSourceReady(type: DatabaseColumnType, source: ColumnSource): boolean {
    if (type === 'relation') return Boolean(source.database_id);
    if (type === 'rollup') {
        return Boolean(source.relation_column_id && source.aggregate && source.target_column_id);
    }
    if (type === 'formula') return Boolean(source.expression?.trim());
    return true;
}

function ColumnOption({
    value,
    onChange,
    options,
    label,
}: {
    value: string;
    onChange: (value: string) => void;
    options: { value: string; label: string }[];
    label: string;
}) {
    return (
        <Select value={value} onValueChange={onChange}>
            <SelectTrigger className="h-7 text-xs" aria-label={label}>
                <SelectValue placeholder={label} />
            </SelectTrigger>
            <SelectContent>
                {options.map((option) => (
                    <SelectItem key={option.value} value={option.value} className="text-xs">
                        {option.label}
                    </SelectItem>
                ))}
            </SelectContent>
        </Select>
    );
}

/** The extra settings of a relation, rollup or formula column. */
export function DatabaseColumnSourceFields({
    type,
    source,
    onChange,
    projectKey,
    databaseId,
    columns,
    relations,
}: {
    type: DatabaseColumnType;
    source: ColumnSource;
    onChange: (source: ColumnSource) => void;
    projectKey: string;
    databaseId: number;
    columns: DatabaseColumnDef[];
    relations: Record<string, DatabaseRelation>;
}) {
    const { t } = useTranslation();
    const [databases, setDatabases] = useState<{ id: number; title: string }[]>([]);

    useEffect(() => {
        if (type !== 'relation') return;
        void docsRequest<{ databases: { id: number; title: string }[] }>(
            'GET',
            `/docs/projects/${encodeURIComponent(projectKey)}/databases`,
        ).then((res) => setDatabases(res.data?.databases ?? []));
    }, [type, projectKey]);

    if (type === 'relation') {
        return (
            <ColumnOption
                label={t('docs.database.relatedDatabase')}
                value={source.database_id ? String(source.database_id) : ''}
                onChange={(id) => onChange({ database_id: Number(id) })}
                options={databases.map((d) => ({
                    value: String(d.id),
                    label: d.id === databaseId ? `${d.title} (${t('docs.database.thisDatabase')})` : d.title,
                }))}
            />
        );
    }
    if (type === 'rollup') {
        const linked = columns.filter((c) => c.type === 'relation');
        if (linked.length === 0) {
            return <p className="text-[11px] text-[var(--text-muted)]">{t('docs.database.needsRelation')}</p>;
        }
        const targets = relations[source.relation_column_id ?? '']?.columns ?? [];
        return (
            <>
                <ColumnOption
                    label={t('docs.database.relationColumn')}
                    value={source.relation_column_id ?? ''}
                    onChange={(id) => onChange({ ...source, relation_column_id: id, target_column_id: '' })}
                    options={linked.map((c) => ({ value: c.id, label: c.name }))}
                />
                <ColumnOption
                    label={t('docs.database.targetColumn')}
                    value={source.target_column_id ?? ''}
                    onChange={(id) => onChange({ ...source, target_column_id: id })}
                    options={targets.map((c) => ({ value: c.id, label: c.name }))}
                />
                <ColumnOption
                    label={t('docs.database.aggregate')}
                    value={source.aggregate ?? ''}
                    onChange={(aggregate) => onChange({ ...source, aggregate })}
                    options={AGGREGATES.map((a) => ({ value: a, label: t(`docs.database.aggregate_${a}`) }))}
                />
            </>
        );
    }
    if (type === 'formula') {
        return (
            <div className="space-y-1">
                <Input
                    value={source.expression ?? ''}
                    onChange={(e) => onChange({ expression: e.target.value })}
                    placeholder={`{${columns[0]?.name ?? 'A'}} * 2`}
                    aria-label={t('docs.database.type_formula')}
                    className="h-7 font-mono text-xs"
                />
                <p className="text-[11px] text-[var(--text-muted)]">{t('docs.database.formulaHint')}</p>
            </div>
        );
    }
    return null;
}
