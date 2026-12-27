import { mergeAttributes, Node, type NodeViewProps, NodeViewWrapper, ReactNodeViewRenderer } from '@tiptap/react';
import { Trash2, Upload } from 'lucide-react';
import { useRef } from 'react';
import { toast } from 'sonner';
import { DrawioCard } from '@/components/docs/DrawioDiagram';
import { Button } from '@/components/ui/button';
import { useTranslation } from '@/i18n';
import { cleanDrawioTitle, DRAWIO_ACCEPT, drawioTitleFromFilename, readDrawioFile } from '@/lib/drawio';

function DrawioBlockView({ node, updateAttributes, editor, deleteNode }: NodeViewProps) {
    const { t } = useTranslation();
    const inputRef = useRef<HTMLInputElement>(null);
    const xml = String(node.attrs.xml ?? '');

    const loadFile = async (file: File | undefined) => {
        if (!file) return;
        const result = await readDrawioFile(file);
        if ('error' in result) {
            toast.error(t(result.error === 'tooLarge' ? 'docs.editor.drawioTooLarge' : 'docs.editor.drawioInvalid'));
            return;
        }
        updateAttributes({ xml: result.xml, title: drawioTitleFromFilename(file.name) });
    };

    return (
        <NodeViewWrapper className="my-3" contentEditable={false}>
            <DrawioCard
                xml={xml}
                title={String(node.attrs.title ?? '')}
                actions={
                    editor.isEditable && (
                        <>
                            <input
                                ref={inputRef}
                                type="file"
                                accept={DRAWIO_ACCEPT}
                                className="hidden"
                                data-testid="drawio-file-input"
                                onChange={(e) => {
                                    void loadFile(e.target.files?.[0]);
                                    e.target.value = '';
                                }}
                            />
                            <Button
                                type="button"
                                variant="ghost"
                                size="sm"
                                className="h-6 gap-1 px-2 text-[11px]"
                                onClick={() => inputRef.current?.click()}
                            >
                                <Upload className="h-3 w-3" />
                                {xml ? t('docs.editor.drawioReplace') : t('docs.editor.drawioChoose')}
                            </Button>
                            <Button
                                type="button"
                                variant="ghost"
                                size="icon"
                                className="h-6 w-6 text-[var(--text-muted)] hover:text-[var(--danger-fg)]"
                                onClick={deleteNode}
                                aria-label={t('docs.editor.blockMenu.deleteBlock')}
                            >
                                <Trash2 className="h-3 w-3" />
                            </Button>
                        </>
                    )
                }
            />
        </NodeViewWrapper>
    );
}

export const DrawioBlockNode = Node.create({
    name: 'drawioBlock',
    group: 'block',
    atom: true,
    selectable: true,
    draggable: true,

    addAttributes() {
        return {
            title: {
                default: '',
                parseHTML: (element) => cleanDrawioTitle(element.getAttribute('data-title')),
                renderHTML: (attributes) => ({ 'data-title': attributes.title }),
            },
            xml: {
                default: '',
                parseHTML: (element) => element.textContent ?? '',
                renderHTML: () => ({}),
            },
        };
    },

    parseHTML() {
        return [{ tag: 'pre[data-drawio]', priority: 60 }];
    },

    renderHTML({ HTMLAttributes, node }) {
        return [
            'pre',
            mergeAttributes({ 'data-drawio': 'true', class: 'drawio-block' }, HTMLAttributes),
            ['code', {}, String(node.attrs.xml ?? '')],
        ];
    },

    renderText({ node }) {
        return String(node.attrs.title ?? '');
    },

    addNodeView() {
        return ReactNodeViewRenderer(DrawioBlockView);
    },
});
