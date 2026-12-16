import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it, vi } from 'vite-plus/test';
import { en } from '@/i18n/en';
import { vi as viLocale } from '@/i18n/vi';
import { ScheduleExchange } from '../ScheduleExchange';

vi.mock('@/i18n', () => ({ useTranslation: () => ({ locale: 'en', t: (key: string) => key }) }));

describe('ScheduleExchange and planning UI standards', () => {
    const doc = JSON.stringify({ tasks: [{ uid: 1, name: 'OPS-1 · Task' }] });

    it('renders ScheduleExchange summary without raw <select> elements', () => {
        const html = renderToStaticMarkup(
            <ScheduleExchange
                projectId={1}
                scheduleDocument={doc}
                today="2026-03-03"
                canImport={true}
                canAnalyzeCosts={true}
                baselineSlots={[0, 1]}
            />,
        );
        expect(html).toContain('planning.exchange.title');
        expect(html).not.toContain('<select');
    });

    it('enforces zero raw <select>, zero confirm(), and zero inline locale ternaries in owned M10 TSX files', () => {
        const root = process.cwd();
        const exchangeSrc = readFileSync(join(root, 'resources/js/components/planning/ScheduleExchange.tsx'), 'utf8');
        const plansSrc = readFileSync(join(root, 'resources/js/pages/Projects/Plans.tsx'), 'utf8');
        const capacitySrc = readFileSync(join(root, 'resources/js/pages/Projects/Capacity.tsx'), 'utf8');
        const timelineSrc = readFileSync(join(root, 'resources/js/pages/Projects/Timeline.tsx'), 'utf8');

        expect(exchangeSrc).not.toMatch(/<select[\s>]/);
        expect(plansSrc).not.toMatch(/\bconfirm\s*\(/);
        for (const src of [exchangeSrc, plansSrc, capacitySrc, timelineSrc]) {
            expect(src).not.toMatch(/locale\s*===\s*['"]vi['"]\s*\?/);
        }
    });

    it('keeps 100% EN/VI parity for planning and exchange translation keys', () => {
        expect(Object.keys(viLocale.planning).sort()).toEqual(Object.keys(en.planning).sort());
        expect(Object.keys(viLocale.planning.exchange).sort()).toEqual(Object.keys(en.planning.exchange).sort());
    });
});
