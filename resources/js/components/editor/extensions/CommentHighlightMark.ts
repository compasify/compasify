import { Mark, mergeAttributes } from '@tiptap/react';

export const CommentHighlightMark = Mark.create({
    name: 'commentHighlight',
    inclusive: false,
    excludes: '',
    addAttributes() {
        return {
            anchorId: {
                default: null,
                parseHTML: (element) => element.getAttribute('data-anchor-id'),
                renderHTML: (attributes) => (attributes.anchorId ? { 'data-anchor-id': attributes.anchorId } : {}),
            },
        };
    },
    parseHTML() {
        return [{ tag: 'span[data-comment-highlight]' }];
    },
    renderHTML({ HTMLAttributes }) {
        return [
            'span',
            mergeAttributes({ 'data-comment-highlight': 'true', class: 'doc-comment-highlight' }, HTMLAttributes),
            0,
        ];
    },
});
