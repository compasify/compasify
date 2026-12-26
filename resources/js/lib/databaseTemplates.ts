import type { DatabaseColumnType, DatabaseViewLayout } from '@/components/docs/InlineDatabaseView';

interface TemplateColumn {
    id: string;
    type: DatabaseColumnType;
    /** Keys under `docs.database.templates.options`. */
    options?: string[];
}

export interface DatabaseTemplate {
    key: 'blank' | 'suppliers' | 'assets' | 'decisions' | 'risks';
    columns: TemplateColumn[];
    /** Views added next to the table. */
    views: { layout: DatabaseViewLayout; groupBy: string }[];
}

/** Starting points for an empty table. Column names are under `docs.database.templates.columns`. */
export const DATABASE_TEMPLATES: DatabaseTemplate[] = [
    { key: 'blank', columns: [{ id: 'name', type: 'text' }], views: [] },
    {
        key: 'suppliers',
        columns: [
            { id: 'supplier', type: 'text' },
            { id: 'service', type: 'text' },
            { id: 'owner', type: 'person' },
            { id: 'renewal', type: 'date' },
            { id: 'supplier_state', type: 'status', options: ['trial', 'active', 'ended'] },
            { id: 'note', type: 'text' },
        ],
        views: [{ layout: 'calendar', groupBy: 'renewal' }],
    },
    {
        key: 'assets',
        columns: [
            { id: 'asset', type: 'text' },
            { id: 'asset_kind', type: 'select', options: ['laptop', 'phone', 'license', 'other'] },
            { id: 'holder', type: 'person' },
            { id: 'given_on', type: 'date' },
            { id: 'asset_state', type: 'status', options: ['in_use', 'in_stock', 'broken'] },
            { id: 'note', type: 'text' },
        ],
        views: [{ layout: 'board', groupBy: 'asset_state' }],
    },
    {
        key: 'decisions',
        columns: [
            { id: 'decision', type: 'text' },
            { id: 'decided_by', type: 'person' },
            { id: 'decided_on', type: 'date' },
            { id: 'decision_state', type: 'status', options: ['proposed', 'accepted', 'replaced'] },
            { id: 'reason', type: 'text' },
        ],
        views: [{ layout: 'board', groupBy: 'decision_state' }],
    },
    {
        key: 'risks',
        columns: [
            { id: 'risk', type: 'text' },
            { id: 'likelihood', type: 'select', options: ['low', 'medium', 'high'] },
            { id: 'impact', type: 'select', options: ['low', 'medium', 'high'] },
            { id: 'owner', type: 'person' },
            { id: 'risk_state', type: 'status', options: ['watching', 'handling', 'closed'] },
            { id: 'response', type: 'text' },
        ],
        views: [{ layout: 'board', groupBy: 'risk_state' }],
    },
];
