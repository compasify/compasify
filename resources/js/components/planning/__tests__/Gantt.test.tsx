import type { ReactNode } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { expect, it, vi } from 'vite-plus/test';
import { TooltipProvider } from '@/components/ui/tooltip';
import { outline } from '@/lib/views/scheduling';
import { Gantt } from '../Gantt';

vi.mock('@inertiajs/react', () => ({
    Link: ({ href, children }: { href: string; children: ReactNode }) => <a href={href}>{children}</a>,
}));
vi.mock('@/i18n', () => ({ useTranslation: () => ({ locale: 'en', t: (key: string) => key }) }));

it('renders the signed lag on the Gantt dependency, never on an edge with a hidden endpoint', () => {
    const rows = outline(
        [1, 2].map((id) => ({
            id,
            project: 1,
            key: `EDGE-${id}`,
            rank: String(id),
            summary: 'Fixture',
            parent: null,
            epic: false,
            member: null,
            team: null,
            teamName: null,
            releases: [],
            priority: 1,
            minutes: 480,
            points: null,
            sprint: null,
            done: false,
            edit: false,
            link: false,
            start: '2026-10-16',
            end: '2026-10-16',
        })),
    );
    const html = renderToStaticMarkup(
        <TooltipProvider>
            <Gantt
                rows={rows}
                today="2026-10-16"
                scale="day"
                columns={[]}
                daysOff={[]}
                links={[
                    { id: 1, from: 1, to: 2, kind: 'precedes', delayDays: 2 },
                    { id: 2, from: 1, to: 3, kind: 'precedes', delayDays: -9 },
                ]}
                critical={new Set()}
                baseline={new Map()}
                canExplain={false}
                saving={false}
                onChange={vi.fn()}
                onLink={vi.fn()}
                onExplain={vi.fn()}
            />
        </TooltipProvider>,
    );
    expect(html).toContain('>+2d</text>');
    expect(html).not.toContain('-9d');
});
