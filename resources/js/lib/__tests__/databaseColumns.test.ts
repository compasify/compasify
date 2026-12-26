import { describe, expect, it } from 'vite-plus/test';
import type { DatabaseColumnDef } from '@/components/docs/InlineDatabaseView';
import { en } from '@/i18n/en';
import { vi } from '@/i18n/vi';
import { moveColumn, newColumnId, optionChanges, renameColumn } from '../databaseColumns';
import { DATABASE_TEMPLATES } from '../databaseTemplates';

const columns: DatabaseColumnDef[] = [
    { id: 'price', name: 'Đơn giá', type: 'number' },
    { id: 'count', name: 'Số lượng', type: 'number' },
    { id: 'total', name: 'Tổng', type: 'formula', expression: '{đơn giá} * {Số lượng}' },
];

describe('data table columns', () => {
    it('keeps formulas working when a column they name is renamed', () => {
        expect(renameColumn(columns, 'price', 'Giá')[2].expression).toBe('{Giá} * {Số lượng}');
        expect(renameColumn(columns, 'price', 'Giá')[0].name).toBe('Giá');
    });

    it('moves a column one step and stops at the edges', () => {
        expect(moveColumn(columns, 'count', -1).map((c) => c.id)).toEqual(['count', 'price', 'total']);
        expect(moveColumn(columns, 'total', 1)).toBe(columns);
    });

    it('tells renamed options from new and removed ones', () => {
        expect(
            optionChanges([
                { was: 'Todo', name: 'Cần làm ' },
                { was: 'Done', name: 'Done' },
                { was: null, name: 'Hoãn' },
                { was: null, name: ' ' },
            ]),
        ).toEqual({ options: ['Cần làm', 'Done', 'Hoãn'], renames: { Todo: 'Cần làm' } });
    });

    it('makes an id the server accepts from a Vietnamese name', () => {
        expect(newColumnId('Đơn giá')).toMatch(/^don_gia_[a-z0-9]+$/);
    });

    it('names every template column, option and view in both languages', () => {
        for (const { templates } of [en.docs.database, vi.docs.database]) {
            for (const template of DATABASE_TEMPLATES) {
                expect(templates).toHaveProperty(template.key);
                for (const column of template.columns) {
                    expect(templates.columns).toHaveProperty(column.id);
                    for (const option of column.options ?? []) expect(templates.options).toHaveProperty(option);
                }
                if (template.views.length > 0) expect(templates.views).toHaveProperty(template.key);
            }
        }
    });
});
