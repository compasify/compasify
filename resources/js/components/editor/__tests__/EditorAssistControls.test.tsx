import type { Editor } from '@tiptap/react';
import type { ReactNode } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it, vi } from 'vite-plus/test';
import { EditorAiMenu } from '../EditorAssistControls';

vi.mock('@inertiajs/react', () => ({
    Link: ({
        href,
        children,
        className,
        ...rest
    }: {
        href: string;
        children: ReactNode;
        className?: string;
        [key: string]: unknown;
    }) => (
        <a href={href} className={className} {...rest}>
            {children}
        </a>
    ),
}));

vi.mock('@/components/ui/dropdown-menu', () => ({
    DropdownMenu: ({ children }: { children: ReactNode }) => <div>{children}</div>,
    DropdownMenuTrigger: ({ children }: { children: ReactNode }) => <div>{children}</div>,
    DropdownMenuContent: ({ children }: { children: ReactNode }) => <div>{children}</div>,
    DropdownMenuItem: ({ children }: { children: ReactNode }) => <div>{children}</div>,
    DropdownMenuSeparator: () => <hr />,
    DropdownMenuSub: ({ children }: { children: ReactNode }) => <div>{children}</div>,
    DropdownMenuSubTrigger: ({ children }: { children: ReactNode }) => <div>{children}</div>,
    DropdownMenuSubContent: ({ children }: { children: ReactNode }) => <div>{children}</div>,
}));

vi.mock('@/i18n', () => ({
    useTranslation: () => ({ locale: 'en', t: (key: string) => key }),
}));

const fakeEditor = {} as Editor;

describe('EditorAiMenu', () => {
    it('links to the Inertia organization settings AI section when AI is disabled', () => {
        const html = renderToStaticMarkup(<EditorAiMenu editor={fakeEditor} aiEnabled={false} />);

        expect(html).toContain('data-testid="editor-ai-open-settings-link"');
        expect(html).toContain('href="/organizations/settings#ai-settings"');
        expect(html).not.toContain('href="/organizations/settings/ai"');
    });

    it('hides the open settings link when AI is enabled', () => {
        const html = renderToStaticMarkup(<EditorAiMenu editor={fakeEditor} aiEnabled={true} />);

        expect(html).not.toContain('data-testid="editor-ai-open-settings-link"');
    });
});
