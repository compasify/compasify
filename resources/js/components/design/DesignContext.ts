import { createContext, useContext } from 'react';
import type { DesignEngine } from '@/lib/design/engine';
import type { DesignStore } from '@/lib/design/useDesign';
import type { DesignBrand, DesignElement, DesignPage, NewElement } from '@/types/design';

export type DesignTool = 'select' | 'draw';

export interface Pen {
    color: string;
    width: number;
}

/** A text being edited, and the part of it that is selected. */
export interface TextEditing {
    id: string;
    start: number;
    end: number;
}

export interface DesignEditorState {
    engine: DesignEngine;
    /** Changes when everything has to be drawn again. */
    generation: number;
    store: DesignStore;
    /** The pages are the slides of a presentation, edited one at a time. */
    isSlides: boolean;
    pageId: number;
    brand: DesignBrand;
    reloadBrand: () => Promise<void>;
    /** The page of the design that new elements go to. */
    sheet: DesignPage;
    sheetSize: { w: number; h: number };
    goToSheet: (id: string) => void;
    selection: string[];
    select: (ids: string[]) => void;
    selected: DesignElement[];
    update: (ids: string[], set: Record<string, unknown>) => void;
    /** Puts elements in the middle of the page in view, or with their centre at a point. */
    insert: (elements: NewElement[], at?: { x: number; y: number }) => string[];
    /** Uploads pictures and places them, or puts the first into the element `replace`. */
    addImages: (files: File[], where?: { at?: { x: number; y: number }; replace?: string }) => Promise<void>;
    tool: DesignTool;
    setTool: (tool: DesignTool) => void;
    pen: Pen;
    setPen: (pen: Pen) => void;
    text: TextEditing | null;
    setText: (text: TextEditing | null) => void;
    /** The photo whose visible part is being chosen. */
    cropping: string | null;
    setCropping: (id: string | null) => void;
    zoom: number;
}

export const DesignContext = createContext<DesignEditorState | null>(null);

export function useDesignEditor(): DesignEditorState {
    const state = useContext(DesignContext);
    if (!state) throw new Error('useDesignEditor needs a DesignEditor around it.');
    return state;
}
