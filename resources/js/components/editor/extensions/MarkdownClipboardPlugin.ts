import { Plugin, PluginKey } from '@tiptap/pm/state';
import { Extension } from '@tiptap/react';
import { tipTapSliceToMarkdown } from '@/lib/markdownAst';

const markdownClipboardKey = new PluginKey('docMarkdownClipboard');

export const MarkdownClipboardPlugin = Extension.create({
    name: 'markdownClipboard',

    addProseMirrorPlugins() {
        return [
            new Plugin({
                key: markdownClipboardKey,
                props: {
                    handleDOMEvents: {
                        copy: (view, event) => {
                            const { selection } = view.state;
                            if (selection.empty || !event.clipboardData) return false;

                            const slice = selection.content();
                            const isPartialCodeBlock =
                                slice.content.childCount === 1 &&
                                slice.content.firstChild?.type.name === 'codeBlock' &&
                                slice.openStart > 0 &&
                                slice.openEnd > 0;

                            const markdown = isPartialCodeBlock
                                ? slice.content.textBetween(0, slice.content.size, '\n')
                                : tipTapSliceToMarkdown(slice);

                            if (!markdown) return false;

                            const { dom } = view.serializeForClipboard(slice);
                            event.clipboardData.setData('text/html', dom.innerHTML);
                            event.clipboardData.setData('text/plain', markdown);
                            event.preventDefault();
                            return true;
                        },
                    },
                },
            }),
        ];
    },
});
