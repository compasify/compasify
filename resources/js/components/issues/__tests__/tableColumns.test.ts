import { describe, expect, it } from 'vite-plus/test';
import { readColumnLayout } from '../tableColumns';

describe('readColumnLayout', () => {
    it('merges legacy key width and left pin into summary without keeping key', () => {
        const layout = readColumnLayout([
            { key: 'key', visible: true, pinned: 'left', width: 120, order: 0 },
            { key: 'summary', visible: true, pinned: null, width: 300, order: 1 },
            { key: 'status_id', visible: true, pinned: null, width: 140, order: 2 },
        ]);

        expect(layout.order).toEqual(['summary', 'status_id']);
        expect(layout.sizing).toEqual({ summary: 420, status_id: 140 });
        expect(layout.pinning).toEqual({ start: ['summary'], end: [] });
    });

    it('clamps combined legacy key and summary width to 800 and leaves new views unchanged', () => {
        const legacy = readColumnLayout([
            { key: 'key', visible: true, pinned: 'left', width: 250, order: 0 },
            { key: 'summary', visible: true, pinned: 'left', width: 700, order: 1 },
        ]);
        expect(legacy.sizing.summary).toBe(800);
        expect(legacy.pinning.start).toEqual(['summary']);

        const modern = readColumnLayout([
            { key: 'summary', visible: true, pinned: null, width: 520, order: 0 },
            { key: 'priority_id', visible: false, pinned: 'right', width: 110, order: 1 },
        ]);
        expect(modern.order).toEqual(['summary', 'priority_id']);
        expect(modern.sizing).toEqual({ summary: 520, priority_id: 110 });
        expect(modern.pinning).toEqual({ start: [], end: ['priority_id'] });
    });
});
