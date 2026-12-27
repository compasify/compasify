import { useCanvasInput } from '@open-pencil/vue/canvas';
import { useCanvasDrop } from '@open-pencil/vue/canvas/drop';
import { useCanvas } from '@open-pencil/vue/canvas/surface';
import { useTextEdit } from '@open-pencil/vue/canvas/text-edit';
import { useEditorKeyboard } from '@open-pencil/vue/editor/keyboard';
import { toolCursor } from '@open-pencil/vue/editor/tool-cursor';
import { type ReactNode, useEffect, useRef } from 'react';
import { ref, shallowRef } from 'vue';
import { useTranslation } from '@/i18n';
import { observed, useEngine, useSession } from './engine';

const OPEN_OVERLAY = '[role="dialog"], [role="alertdialog"], [role="menu"], [role="listbox"]';

/** The drawing: one canvas for the design and one above it for selections, guides and input. */
export const InterfaceCanvas = observed(function InterfaceCanvas({
    onReady,
    onFailed,
    children,
}: {
    onReady: () => void;
    onFailed: (reason: unknown) => void;
    children?: ReactNode;
}) {
    const { t } = useTranslation();
    const { editor, state, resized } = useSession();
    const sceneElement = useRef<HTMLCanvasElement>(null);
    const inputElement = useRef<HTMLCanvasElement>(null);
    const { scene, input, hoverCursor, interaction } = useEngine(() => {
        const scene = shallowRef<HTMLCanvasElement | null>(null);
        const input = shallowRef<HTMLCanvasElement | null>(null);
        const hoverCursor = ref<string | null>(null);
        useCanvas(scene, editor, { layer: 'scene', showRulers: false, onReady, onFailed, onViewportResize: resized });
        const hits = useCanvas(input, editor, {
            layer: 'overlays',
            onFailed: () => undefined,
            onViewportResize: resized,
            get showRulers() {
                return state.showRulers;
            },
        });
        const interaction = useCanvasInput(
            input,
            editor,
            hits.hitTestSectionTitle,
            hits.hitTestComponentLabel,
            hits.hitTestFrameTitle,
        );
        useTextEdit(input, editor);
        useCanvasDrop(input, editor);
        useEditorKeyboard({ ignore: () => document.querySelector(OPEN_OVERLAY) !== null });
        return { scene, input, hoverCursor, interaction };
    });

    useEffect(() => {
        scene.value = sceneElement.current;
        input.value = inputElement.current;
        return () => {
            interaction.cleanupInteractions();
            scene.value = null;
            input.value = null;
        };
    }, [scene, input, interaction]);

    const cursor = toolCursor(editor.state.activeTool, interaction.cursorOverride.value ?? hoverCursor.value);
    return (
        <div dir="ltr" className="absolute inset-0 overflow-hidden">
            <canvas ref={sceneElement} aria-hidden className="pointer-events-none absolute inset-0 h-full w-full" />
            <canvas
                ref={inputElement}
                tabIndex={-1}
                aria-label={t('interface.canvas')}
                data-testid="interface-canvas"
                className="absolute inset-0 block h-full w-full touch-none outline-none"
                style={{ cursor }}
            />
            {children}
        </div>
    );
});
