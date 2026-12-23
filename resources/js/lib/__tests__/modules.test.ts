import { describe, expect, it } from 'vitest';
import { isModuleEnabled } from '@/lib/modules';

describe('isModuleEnabled', () => {
    it('hides optional modules until they are turned on', () => {
        expect(isModuleEnabled(undefined, '/crm')).toBe(false);
        expect(isModuleEnabled(['goals'], '/projects/4/governance')).toBe(false);
        expect(isModuleEnabled(['goals'], '/projects/4/goals')).toBe(true);
        expect(isModuleEnabled(['resources'], 'capacity')).toBe(true);
    });

    it('always offers issues, documents and timesheets', () => {
        for (const address of ['/issues', '/docs', '/timesheets', 'board', '/organizations/workflows?project_id=4']) {
            expect(isModuleEnabled([], address)).toBe(true);
        }
    });
});
