import {
    mergeAttributes,
    Node,
    NodeViewContent,
    type NodeViewProps,
    NodeViewWrapper,
    ReactNodeViewRenderer,
} from '@tiptap/react';
import { ChevronRight } from 'lucide-react';
import { useTranslation } from '@/i18n';

function ToggleBlockView({ node, updateAttributes, editor }: NodeViewProps) {
    const { t } = useTranslation();
    const open = Boolean(node.attrs.open);
    const title = typeof node.attrs.title === 'string' ? node.attrs.title : '';

    return (
        <NodeViewWrapper className="doc-toggle" data-open={open ? 'true' : 'false'} data-testid="doc-toggle">
            <div contentEditable={false} className="doc-toggle-header">
                <button
                    type="button"
                    aria-expanded={open}
                    aria-label={open ? t('docs.editor.collapse') : t('docs.editor.expand')}
                    onClick={() => updateAttributes({ open: !open })}
                    className="flex h-6 w-6 shrink-0 cursor-pointer items-center justify-center rounded text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]"
                >
                    <ChevronRight className={`h-4 w-4 transition-transform ${open ? 'rotate-90' : ''}`} />
                </button>
                {editor.isEditable ? (
                    <input
                        value={title}
                        onChange={(e) => updateAttributes({ title: e.target.value })}
                        placeholder={t('docs.editor.toggleTitlePlaceholder')}
                        className="min-w-0 flex-1 bg-transparent text-sm font-semibold text-[var(--text-primary)] outline-none placeholder:text-[var(--text-muted)]"
                    />
                ) : (
                    <span className="min-w-0 flex-1 text-sm font-semibold text-[var(--text-primary)]">
                        {title || t('docs.editor.toggleTitlePlaceholder')}
                    </span>
                )}
            </div>
            <NodeViewContent className={open ? 'doc-toggle-body' : 'doc-toggle-body hidden'} />
        </NodeViewWrapper>
    );
}

export const ToggleBlockNode = Node.create({
    name: 'toggleBlock',
    group: 'block',
    content: 'block+',
    defining: true,
    draggable: true,
    addAttributes() {
        return {
            title: {
                default: '',
                parseHTML: (element) => element.getAttribute('data-toggle-title') ?? '',
                renderHTML: (attributes) => ({ 'data-toggle-title': attributes.title }),
            },
            open: {
                default: true,
                parseHTML: (element) => element.getAttribute('data-open') !== 'false',
                renderHTML: (attributes) => ({ 'data-open': attributes.open ? 'true' : 'false' }),
            },
        };
    },
    parseHTML() {
        return [{ tag: 'div[data-toggle-block]' }];
    },
    renderHTML({ HTMLAttributes }) {
        return ['div', mergeAttributes({ 'data-toggle-block': 'true', class: 'doc-toggle' }, HTMLAttributes), 0];
    },
    addNodeView() {
        return ReactNodeViewRenderer(ToggleBlockView);
    },
});
