import { Link } from '@inertiajs/react';
import { mergeAttributes, Node, type NodeViewProps, NodeViewWrapper, ReactNodeViewRenderer } from '@tiptap/react';
import { FileText } from 'lucide-react';
import { PageLinkPreviewPopover } from '@/components/docs/PageLinkPreviewPopover';
import { useTranslation } from '@/i18n';
import { parseInternalDocPageId } from '@/lib/docsPreviewCache';
import { useDocEditorContext } from './DocEditorContext';

export function PageEmbedCard({ href, title, pageId }: { href: string; title: string; pageId?: number | null }) {
    const { t } = useTranslation();
    const resolvedPageId = pageId && pageId > 0 ? pageId : parseInternalDocPageId(href);
    return (
        <PageLinkPreviewPopover pageId={resolvedPageId}>
            <Link href={href} className="doc-page-embed" data-testid="page-embed">
                <FileText className="h-4 w-4 shrink-0 text-[var(--accent-fg)]" />
                <span className="truncate font-medium">{title || t('docs.untitled')}</span>
            </Link>
        </PageLinkPreviewPopover>
    );
}

function PageEmbedView({ node }: NodeViewProps) {
    const { pageUrlFor } = useDocEditorContext();
    const rawPageId = Number(node.attrs.page_id);
    const pageId = Number.isFinite(rawPageId) && rawPageId > 0 ? rawPageId : null;
    return (
        <NodeViewWrapper as="span" className="not-prose inline-flex max-w-full align-middle" contentEditable={false}>
            <PageEmbedCard
                href={pageId ? pageUrlFor(pageId) : '#'}
                title={String(node.attrs.title ?? '')}
                pageId={pageId}
            />
        </NodeViewWrapper>
    );
}

export const PageEmbedNode = Node.create({
    name: 'pageEmbed',
    group: 'inline',
    inline: true,
    atom: true,
    selectable: true,
    draggable: true,
    addAttributes() {
        return {
            page_id: {
                default: null,
                parseHTML: (element) => Number(element.getAttribute('data-page-id')) || null,
                renderHTML: (attributes) => ({ 'data-page-id': attributes.page_id }),
            },
            title: {
                default: '',
                parseHTML: (element) => element.getAttribute('data-page-title') ?? '',
                renderHTML: (attributes) => ({ 'data-page-title': attributes.title }),
            },
        };
    },
    parseHTML() {
        return [{ tag: 'span[data-page-embed]' }, { tag: 'div[data-page-embed]' }];
    },
    renderHTML({ HTMLAttributes, node }) {
        return ['span', mergeAttributes({ 'data-page-embed': 'true' }, HTMLAttributes), String(node.attrs.title ?? '')];
    },
    renderText({ node }) {
        return String(node.attrs.title ?? '');
    },
    addNodeView() {
        return ReactNodeViewRenderer(PageEmbedView);
    },
});
