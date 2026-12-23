import type { ReactNode } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it, vi } from 'vite-plus/test';
import PublicDocsShow from '@/pages/Docs/PublicShow';

vi.mock('@inertiajs/react', () => ({
    Head: () => null,
    Link: ({ href, children }: { href: string; children: ReactNode }) => <a href={href}>{children}</a>,
    router: { visit: vi.fn() },
}));

vi.mock('@/i18n', () => ({
    useTranslation: () => ({ locale: 'en', t: (key: string) => key }),
}));

vi.mock('@/components/docs/PublicDocRenderer', () => ({
    PublicDocRenderer: () => <div data-testid="public-doc" />,
}));

describe('a public link to a page without an approved version', () => {
    it('says that nothing is published yet', () => {
        const html = renderToStaticMarkup(
            <PublicDocsShow publicDoc={{ requiresPassword: false, notPublished: true, token: 'abc' }} />,
        );
        expect(html).toContain('data-testid="public-not-published"');
        expect(html).toContain('docs.publicReader.notPublishedTitle');
        expect(html).not.toContain('public-password-gate');
        expect(html).not.toContain('public-doc-reader');
    });

    it('asks for the password first', () => {
        const html = renderToStaticMarkup(<PublicDocsShow publicDoc={{ requiresPassword: true, token: 'abc' }} />);
        expect(html).toContain('data-testid="public-password-gate"');
        expect(html).not.toContain('public-not-published');
    });
});
