import { describe, expect, it } from 'vite-plus/test';
import { actionItems, withIssueKeys } from '../meetingNotes';

const NOTES = `## Quyết định
- Phát hành thứ Sáu

## Việc cần làm
- [ ] An: viết ghi chú phát hành
- [x] Bình: chốt phạm vi
* [ ] Chi: kiểm thử `;

describe('meeting notes', () => {
    it('lists the open tasks and writes issue keys back onto their lines', () => {
        const items = actionItems(NOTES);
        expect(items.map((item) => item.text)).toEqual(['An: viết ghi chú phát hành', 'Chi: kiểm thử']);

        const linked = withIssueKeys(NOTES, new Map([[items[1].line, 'PROJ-9']]));
        expect(linked.split('\n').at(-1)).toBe('* [ ] Chi: kiểm thử (PROJ-9)');
        expect(linked).toContain('- [ ] An: viết ghi chú phát hành\n');
    });
});
