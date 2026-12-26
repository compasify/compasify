import { createContext, useContext } from 'react';
import type { DocIssuePreview } from '@/types/docs';

export type DocEditorContextValue = {
    pageId: number | null;
    spaceId?: number | null;
    spaceKey?: string | null;
    issuePreviews: Record<string, DocIssuePreview>;
    pageUrlFor: (pageId: number) => string;
};

export const DocEditorContext = createContext<DocEditorContextValue>({
    pageId: null,
    spaceId: null,
    spaceKey: null,
    issuePreviews: {},
    pageUrlFor: (pageId) => `/docs/${pageId}`,
});

export function useDocEditorContext(): DocEditorContextValue {
    return useContext(DocEditorContext);
}

/** Whether AI is set up here; an editor that is not told otherwise follows it. */
export const AiEnabledContext = createContext(true);

/**
 * Whether the page is being edited. Blocks are not redrawn when an open page switches from viewing to
 * editing, so one that looks different in each reads it from here. Null outside a page editor.
 */
export const EditableContext = createContext<boolean | null>(null);
