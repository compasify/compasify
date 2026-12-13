import { describe, expect, it } from 'vite-plus/test';
import { standaloneProjectFields } from '../projectFields';

describe('standalone project gallery', () => {
    it('omits both scheme keys even if defaults or stale selections are populated', () => {
        expect(standaloneProjectFields('3', '7', false, '11', '12')).toEqual({ lead_id: 3, category_id: 7 });
    });

    it('lets scheme managers choose overrides', () => {
        expect(standaloneProjectFields('3', 'none', true, '11', '12')).toEqual({
            lead_id: 3,
            category_id: null,
            permission_scheme_id: 11,
            notification_scheme_id: 12,
        });
    });
});
