import {
    mergeAttributes,
    Node,
    NodeViewContent,
    type NodeViewProps,
    NodeViewWrapper,
    ReactNodeViewRenderer,
} from '@tiptap/react';
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuLabel,
    DropdownMenuSeparator,
    DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import { useTranslation } from '@/i18n';

export const CALLOUT_TONES = ['info', 'warning', 'success', 'danger', 'neutral'] as const;
export type CalloutTone = (typeof CALLOUT_TONES)[number];

export const CALLOUT_DEFAULT_ICONS: Record<CalloutTone, string> = {
    info: '💡',
    warning: '⚠️',
    success: '✅',
    danger: '🚨',
    neutral: '📝',
};

const CALLOUT_ICON_CHOICES = ['💡', 'ℹ️', '⚠️', '✅', '🚨', '📝', '📌', '🔥', '🚀', '❓'];

export function normalizeTone(raw: unknown): CalloutTone {
    return CALLOUT_TONES.includes(raw as CalloutTone) ? (raw as CalloutTone) : 'info';
}

function CalloutView({ node, updateAttributes, editor }: NodeViewProps) {
    const { t } = useTranslation();
    const tone = normalizeTone(node.attrs.tone);
    const icon = typeof node.attrs.icon === 'string' && node.attrs.icon ? node.attrs.icon : CALLOUT_DEFAULT_ICONS[tone];

    return (
        <NodeViewWrapper
            className={`doc-callout doc-callout-${tone}`}
            data-callout-tone={tone}
            data-testid="doc-callout"
        >
            <div contentEditable={false} className="doc-callout-icon">
                {editor.isEditable ? (
                    <DropdownMenu>
                        <DropdownMenuTrigger asChild>
                            <button
                                type="button"
                                aria-label={t('docs.editor.calloutStyle')}
                                className="flex h-7 w-7 cursor-pointer items-center justify-center rounded-md text-base hover:bg-black/5 dark:hover:bg-white/10"
                            >
                                {icon}
                            </button>
                        </DropdownMenuTrigger>
                        <DropdownMenuContent align="start" className="w-52">
                            <DropdownMenuLabel>{t('docs.editor.calloutTone')}</DropdownMenuLabel>
                            {CALLOUT_TONES.map((option) => (
                                <DropdownMenuItem
                                    key={option}
                                    onSelect={() =>
                                        updateAttributes({ tone: option, icon: CALLOUT_DEFAULT_ICONS[option] })
                                    }
                                >
                                    <span className={`doc-callout-swatch doc-callout-${option}`} />
                                    <span>{t(`docs.editor.tone.${option}`)}</span>
                                </DropdownMenuItem>
                            ))}
                            <DropdownMenuSeparator />
                            <DropdownMenuLabel>{t('docs.editor.calloutIcon')}</DropdownMenuLabel>
                            <div className="grid grid-cols-5 gap-1 px-1.5 pb-1.5">
                                {CALLOUT_ICON_CHOICES.map((choice) => (
                                    <DropdownMenuItem
                                        key={choice}
                                        className="justify-center px-0 text-base"
                                        onSelect={() => updateAttributes({ icon: choice })}
                                    >
                                        {choice}
                                    </DropdownMenuItem>
                                ))}
                            </div>
                        </DropdownMenuContent>
                    </DropdownMenu>
                ) : (
                    <span className="flex h-7 w-7 items-center justify-center text-base">{icon}</span>
                )}
            </div>
            <NodeViewContent className="doc-callout-body" />
        </NodeViewWrapper>
    );
}

export const CalloutNode = Node.create({
    name: 'callout',
    group: 'block',
    content: 'block+',
    defining: true,
    draggable: true,
    addAttributes() {
        return {
            tone: {
                default: 'info',
                parseHTML: (element) => element.getAttribute('data-callout-tone') || 'info',
                renderHTML: (attributes) => ({ 'data-callout-tone': attributes.tone }),
            },
            icon: {
                default: CALLOUT_DEFAULT_ICONS.info,
                parseHTML: (element) => element.getAttribute('data-callout-icon') || CALLOUT_DEFAULT_ICONS.info,
                renderHTML: (attributes) => ({ 'data-callout-icon': attributes.icon }),
            },
        };
    },
    parseHTML() {
        return [{ tag: 'div[data-callout]' }];
    },
    renderHTML({ HTMLAttributes }) {
        return ['div', mergeAttributes({ 'data-callout': 'true', class: 'doc-callout' }, HTMLAttributes), 0];
    },
    addNodeView() {
        return ReactNodeViewRenderer(CalloutView);
    },
});
