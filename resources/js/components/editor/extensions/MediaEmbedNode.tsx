import { mergeAttributes, Node, type NodeViewProps, NodeViewWrapper, ReactNodeViewRenderer } from '@tiptap/react';
import { Download, Paperclip } from 'lucide-react';
import { useTranslation } from '@/i18n';

export function MediaEmbedBlock({ src, kind, filename }: { src: string; kind: string; filename: string }) {
    const { t } = useTranslation();
    if (!src) return null;
    if (kind === 'video') {
        return (
            <figure className="doc-media" data-testid="media-embed-video">
                <video src={src} controls preload="metadata" className="max-h-[480px] w-full rounded-md bg-black" />
                {filename && <figcaption className="mt-1 text-xs text-[var(--text-muted)]">{filename}</figcaption>}
            </figure>
        );
    }
    const downloadHref = src.includes('?') ? `${src}&download=1` : `${src}?download=1`;
    return (
        <div className="doc-media-file" data-testid="media-embed-file">
            <Paperclip className="h-4 w-4 shrink-0 text-[var(--text-muted)]" />
            <a href={src} target="_blank" rel="noreferrer" className="min-w-0 flex-1 truncate text-sm font-medium">
                {filename || src}
            </a>
            <a
                href={downloadHref}
                className="inline-flex items-center gap-1 rounded px-1.5 py-0.5 text-xs text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]"
            >
                <Download className="h-3.5 w-3.5" />
                {t('docs.assets.download')}
            </a>
        </div>
    );
}

function MediaEmbedView({ node }: NodeViewProps) {
    return (
        <NodeViewWrapper contentEditable={false}>
            <MediaEmbedBlock
                src={String(node.attrs.src ?? '')}
                kind={String(node.attrs.kind ?? 'file')}
                filename={String(node.attrs.filename ?? '')}
            />
        </NodeViewWrapper>
    );
}

export const MediaEmbedNode = Node.create({
    name: 'mediaEmbed',
    group: 'block',
    atom: true,
    selectable: true,
    draggable: true,
    addAttributes() {
        return {
            src: { default: '' },
            kind: { default: 'file' },
            filename: { default: '' },
            asset_id: { default: null },
        };
    },
    parseHTML() {
        return [{ tag: 'div[data-media-embed]' }];
    },
    renderHTML({ HTMLAttributes }) {
        return ['div', mergeAttributes({ 'data-media-embed': 'true' }, HTMLAttributes)];
    },
    addNodeView() {
        return ReactNodeViewRenderer(MediaEmbedView);
    },
});
