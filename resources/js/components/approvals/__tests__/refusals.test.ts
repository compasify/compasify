import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vite-plus/test';
import { REFUSALS, refusalText } from '@/components/approvals/refusals';
import { vi } from '@/i18n/vi';

const t = ((key: string, params?: Record<string, string>) => {
    const text = (vi.approvalRefusal as Record<string, string>)[key.replace('approvalRefusal.', '')];
    return text.replace('{number}', params?.number ?? '');
}) as unknown as Parameters<typeof refusalText>[1];

describe('refusals from the server', () => {
    it('are shown in the language of the reader', () => {
        expect(refusalText('Nobody the flow names can approve step 3. Choose who approves it.', t)).toContain('bước 3');
        expect(refusalText('Someone other than the sender must approve this step.', t)).toContain(
            'không phải người gửi',
        );
        expect(refusalText('Something new.', t)).toBe('Something new.');
    });

    it('are known by the exact words the server uses', () => {
        const server = [
            'crates/compasify-approvals/src/engine.rs',
            'crates/compasify-approvals/src/resolver.rs',
            'crates/compasify-approvals/src/flows.rs',
            'crates/compasify-docs/src/services/docs_publishing.rs',
            'crates/compasify-docs/src/services/docs_approvals.rs',
            'crates/compasify-docs/src/http/handlers/page_approvals.rs',
            'crates/compasify-work/src/support/approval_adapter.rs',
        ]
            .map((file) => readFileSync(file, 'utf8'))
            .join('\n');
        for (const refusal of Object.keys(REFUSALS)) expect(server).toContain(`"${refusal}"`);
    });
});
