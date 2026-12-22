import { Link } from '@inertiajs/react';
import type { Editor } from '@tiptap/react';
import {
    AlignLeft,
    ChevronDown,
    Languages,
    Loader2,
    MessageSquareText,
    Mic,
    MicOff,
    Minus,
    Sparkles,
    SpellCheck2,
    WandSparkles,
} from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import { toast } from 'sonner';
import {
    createSuggestionId,
    extractSuggestionsFromDoc,
    SUGGESTING_INTERNAL_META,
} from '@/components/editor/extensions/SuggestionMarks';
import { Button } from '@/components/ui/button';
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuSeparator,
    DropdownMenuSub,
    DropdownMenuSubContent,
    DropdownMenuSubTrigger,
    DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import { type TranslationKey, useTranslation } from '@/i18n';
import { suggestRewrite } from '@/lib/aiSuggestion';
import { buildJsonHeaders } from '@/lib/http';
import { markdownToTipTap, tipTapSliceToMarkdown, tipTapToMarkdown } from '@/lib/markdownAst';

type TipTapDoc = ReturnType<typeof markdownToTipTap>;

export type AiRewriteAction =
    | 'improve_formatting'
    | 'fix_spelling'
    | 'change_tone'
    | 'make_shorter'
    | 'make_longer'
    | 'translate';

export type AiRewriteTone = 'professional' | 'casual' | 'straightforward' | 'confident' | 'friendly';
export type AiRewriteLanguage = 'vi' | 'en' | 'ja' | 'ko' | 'zh' | 'fr' | 'de' | 'es';

const TONE_OPTIONS: Array<{ value: AiRewriteTone; labelKey: TranslationKey }> = [
    { value: 'professional', labelKey: 'ui.editorAiToneProfessional' },
    { value: 'straightforward', labelKey: 'ui.editorAiToneStraightforward' },
    { value: 'friendly', labelKey: 'ui.editorAiToneFriendly' },
    { value: 'confident', labelKey: 'ui.editorAiToneConfident' },
    { value: 'casual', labelKey: 'ui.editorAiToneCasual' },
];

const LANGUAGE_OPTIONS: Array<{ value: AiRewriteLanguage; label: string }> = [
    { value: 'vi', label: 'Tiếng Việt' },
    { value: 'en', label: 'English' },
    { value: 'ja', label: '日本語' },
    { value: 'ko', label: '한국어' },
    { value: 'zh', label: '中文' },
    { value: 'fr', label: 'Français' },
    { value: 'de', label: 'Deutsch' },
    { value: 'es', label: 'Español' },
];

interface SpeechRecognitionAlternativeLike {
    transcript: string;
}
interface SpeechRecognitionResultLike {
    isFinal: boolean;
    0: SpeechRecognitionAlternativeLike;
}
interface SpeechRecognitionEventLike {
    resultIndex: number;
    results: ArrayLike<SpeechRecognitionResultLike>;
}
interface SpeechRecognitionErrorEventLike {
    error?: string;
}
interface SpeechRecognitionLike {
    continuous: boolean;
    interimResults: boolean;
    lang: string;
    onresult: ((event: SpeechRecognitionEventLike) => void) | null;
    onerror: ((event: SpeechRecognitionErrorEventLike) => void) | null;
    onend: (() => void) | null;
    start: () => void;
    stop: () => void;
}
type SpeechRecognitionCtor = new () => SpeechRecognitionLike;

export function getSpeechRecognitionCtor(): SpeechRecognitionCtor | null {
    if (typeof window === 'undefined') return null;
    const win = window as unknown as {
        SpeechRecognition?: SpeechRecognitionCtor;
        webkitSpeechRecognition?: SpeechRecognitionCtor;
    };
    return win.SpeechRecognition ?? win.webkitSpeechRecognition ?? null;
}

/** Asks AI to rewrite the selection, or the whole document, and puts the result in the editor. */
export async function applyAiRewrite({
    editor,
    t,
    action,
    tone,
    language,
    changes,
    contextTitle,
    projectId,
    spaceId,
    suggestAs,
}: {
    editor: Editor;
    t: ReturnType<typeof useTranslation>['t'];
    action: AiRewriteAction | 'reflect_changes';
    tone?: AiRewriteTone;
    language?: AiRewriteLanguage;
    /** What happened since the text was written, for `reflect_changes`. */
    changes?: string;
    contextTitle?: string;
    projectId?: number;
    spaceId?: number;
    suggestAs?: { id: number; name: string } | null;
}): Promise<'applied' | 'failed' | 'unavailable'> {
    const { from, to } = editor.state.selection;
    // Catching up with finished work always reads the whole page.
    const empty = editor.state.selection.empty || action === 'reflect_changes';
    const previousDoc = editor.getJSON() as TipTapDoc;
    const sourceMarkdown = empty
        ? tipTapToMarkdown(previousDoc, { clean: true }).trim()
        : tipTapSliceToMarkdown(editor.state.selection.content()).trim();

    // Rewriting on top of undecided suggestions would feed AI both versions and stack new ones on them.
    if (extractSuggestionsFromDoc(previousDoc).length > 0) {
        toast.info(t('ui.editorAiPending'));
        return 'failed';
    }

    if (!sourceMarkdown) {
        toast.error(t('ui.editorAiEmpty'));
        return 'failed';
    }

    try {
        const res = await fetch('/docs/ai/rewrite', {
            method: 'POST',
            headers: buildJsonHeaders(),
            body: JSON.stringify({
                text: sourceMarkdown,
                action,
                tone,
                language,
                changes,
                context_title: contextTitle,
                project_id: projectId,
                space_id: spaceId,
            }),
        });
        const body = (await res.json().catch(() => ({}))) as { markdown?: string; message?: string };
        if (res.status === 503) {
            toast.error(body.message || t('ui.editorAiNotConfigured'));
            return 'unavailable';
        }
        if (!res.ok || !body.markdown?.trim()) {
            toast.error(body.message || t('ui.editorAiFailed'));
            return 'failed';
        }

        const parsed = markdownToTipTap(body.markdown);
        const blocks = Array.isArray(parsed.content) && parsed.content.length > 0 ? parsed.content : [];
        if (blocks.length === 0) {
            toast.error(t('ui.editorAiFailed'));
            return 'failed';
        }

        const singlePara = blocks.length === 1 && blocks[0]?.type === 'paragraph' ? blocks[0].content : null;
        const replacement: object[] = singlePara && singlePara.length > 0 ? singlePara : blocks;

        if (suggestAs && editor.schema.marks.suggestionInsert) {
            // Build what a direct replacement would give, then keep both versions as tracked changes.
            const current = editor.getJSON() as TipTapDoc;
            const target = empty
                ? parsed
                : (editor.state.tr
                      .replaceWith(
                          from,
                          to,
                          replacement.map((node) => editor.schema.nodeFromJSON(node)),
                      )
                      .doc.toJSON() as TipTapDoc);
            const proposed = suggestRewrite(
                current,
                target,
                {
                    author_id: suggestAs.id,
                    author_name: t('ui.editorAiAuthor', { name: suggestAs.name }),
                    created_at: new Date().toISOString(),
                },
                createSuggestionId,
            );
            if (extractSuggestionsFromDoc(proposed).length === 0) {
                toast.info(t('ui.editorAiNoChanges'));
                return 'applied';
            }
            editor.chain().setMeta(SUGGESTING_INTERNAL_META, true).setContent(proposed, { emitUpdate: true }).run();
            toast.success(t('ui.editorAiSuggested'));
            return 'applied';
        }

        if (empty) {
            editor.chain().focus().setContent(parsed, { emitUpdate: true }).run();
        } else {
            editor.chain().focus().insertContentAt({ from, to }, replacement).run();
        }

        toast.success(t('ui.editorAiApplied'), {
            action: {
                label: t('ui.editorAiUndo'),
                onClick: () => {
                    if (!editor.isDestroyed) {
                        editor.chain().focus().setContent(previousDoc, { emitUpdate: true }).run();
                    }
                },
            },
        });
        return 'applied';
    } catch {
        toast.error(t('ui.editorAiFailed'));
        return 'failed';
    }
}

export function EditorAiMenu({
    editor,
    aiEnabled = true,
    projectId,
    spaceId,
    contextTitle,
    label,
    compact = false,
    suggestAs,
}: {
    editor: Editor;
    aiEnabled?: boolean;
    projectId?: number;
    spaceId?: number;
    contextTitle?: string;
    label?: string;
    compact?: boolean;
    /** When given, AI changes arrive as suggestions this person can accept or reject. */
    suggestAs?: { id: number; name: string } | null;
}) {
    const { t } = useTranslation();
    const [busy, setBusy] = useState(false);
    const [disabledByServer, setDisabledByServer] = useState(!aiEnabled);

    useEffect(() => {
        setDisabledByServer(!aiEnabled);
    }, [aiEnabled]);

    const effectiveDisabled = busy || disabledByServer;
    const triggerLabel = label ?? t('ui.editorAiImprove');

    const runRewrite = async (
        action: AiRewriteAction,
        opts?: { tone?: AiRewriteTone; language?: AiRewriteLanguage },
    ) => {
        if (effectiveDisabled) return;
        setBusy(true);
        const outcome = await applyAiRewrite({
            editor,
            t,
            action,
            tone: opts?.tone,
            language: opts?.language,
            contextTitle,
            projectId,
            spaceId,
            suggestAs,
        });
        if (outcome === 'unavailable') setDisabledByServer(true);
        setBusy(false);
    };

    return (
        <DropdownMenu>
            <DropdownMenuTrigger asChild>
                <Button
                    type="button"
                    variant="ghost"
                    size={compact ? 'icon' : 'sm'}
                    disabled={busy}
                    title={triggerLabel}
                    aria-label={triggerLabel}
                    data-testid="editor-ai-improve-btn"
                    className={
                        compact
                            ? 'h-7 w-7 text-[var(--accent-fg)]'
                            : 'h-7 gap-1 px-2 text-xs font-medium text-[var(--accent-fg)]'
                    }
                >
                    {busy ? <Loader2 className="size-3.5 animate-spin" /> : <WandSparkles className="size-3.5" />}
                    {!compact && <span className="hidden sm:inline">{triggerLabel}</span>}
                    {!compact && <ChevronDown className="size-3 opacity-70" />}
                </Button>
            </DropdownMenuTrigger>
            <DropdownMenuContent align="start" className="w-56 text-xs" data-testid="editor-ai-improve-menu">
                {disabledByServer && (
                    <>
                        <div className="space-y-1 px-2 py-1.5 text-[11px] text-[var(--text-muted)]">
                            <p>{t('ui.editorAiNotConfigured')}</p>
                            <Link
                                href="/organizations/settings#ai-settings"
                                data-testid="editor-ai-open-settings-link"
                                className="inline-block font-medium text-[var(--accent-fg)] hover:underline"
                            >
                                {t('ui.editorAiOpenSettings')}
                            </Link>
                        </div>
                        <DropdownMenuSeparator />
                    </>
                )}
                <DropdownMenuItem
                    disabled={effectiveDisabled}
                    onSelect={() => void runRewrite('improve_formatting')}
                    data-testid="editor-ai-improve-formatting"
                >
                    <Sparkles className="size-3.5 text-[var(--text-muted)]" />
                    {t('ui.editorAiImproveFormatting')}
                </DropdownMenuItem>
                <DropdownMenuItem
                    disabled={effectiveDisabled}
                    onSelect={() => void runRewrite('fix_spelling')}
                    data-testid="editor-ai-fix-spelling"
                >
                    <SpellCheck2 className="size-3.5 text-[var(--text-muted)]" />
                    {t('ui.editorAiFixSpelling')}
                </DropdownMenuItem>
                <DropdownMenuSub>
                    <DropdownMenuSubTrigger disabled={effectiveDisabled}>
                        <MessageSquareText className="size-3.5 text-[var(--text-muted)]" />
                        {t('ui.editorAiChangeTone')}
                    </DropdownMenuSubTrigger>
                    <DropdownMenuSubContent className="w-44 text-xs">
                        {TONE_OPTIONS.map((opt) => (
                            <DropdownMenuItem
                                key={opt.value}
                                disabled={effectiveDisabled}
                                onSelect={() => void runRewrite('change_tone', { tone: opt.value })}
                            >
                                {t(opt.labelKey)}
                            </DropdownMenuItem>
                        ))}
                    </DropdownMenuSubContent>
                </DropdownMenuSub>
                <DropdownMenuItem
                    disabled={effectiveDisabled}
                    onSelect={() => void runRewrite('make_shorter')}
                    data-testid="editor-ai-make-shorter"
                >
                    <Minus className="size-3.5 text-[var(--text-muted)]" />
                    {t('ui.editorAiMakeShorter')}
                </DropdownMenuItem>
                <DropdownMenuItem
                    disabled={effectiveDisabled}
                    onSelect={() => void runRewrite('make_longer')}
                    data-testid="editor-ai-make-longer"
                >
                    <AlignLeft className="size-3.5 text-[var(--text-muted)]" />
                    {t('ui.editorAiMakeLonger')}
                </DropdownMenuItem>
                <DropdownMenuSub>
                    <DropdownMenuSubTrigger disabled={effectiveDisabled}>
                        <Languages className="size-3.5 text-[var(--text-muted)]" />
                        {t('ui.editorAiTranslate')}
                    </DropdownMenuSubTrigger>
                    <DropdownMenuSubContent className="w-44 text-xs">
                        {LANGUAGE_OPTIONS.map((opt) => (
                            <DropdownMenuItem
                                key={opt.value}
                                disabled={effectiveDisabled}
                                onSelect={() => void runRewrite('translate', { language: opt.value })}
                            >
                                {opt.label}
                            </DropdownMenuItem>
                        ))}
                    </DropdownMenuSubContent>
                </DropdownMenuSub>
            </DropdownMenuContent>
        </DropdownMenu>
    );
}

export function EditorVoiceButton({ editor }: { editor: Editor }) {
    const { t, locale } = useTranslation();
    const [supported, setSupported] = useState(false);
    const [listening, setListening] = useState(false);
    const recognitionRef = useRef<SpeechRecognitionLike | null>(null);

    useEffect(() => {
        setSupported(getSpeechRecognitionCtor() !== null);
        return () => {
            try {
                recognitionRef.current?.stop();
            } catch {
                // Ignore stop errors on unmount
            }
            recognitionRef.current = null;
        };
    }, []);

    const toggle = () => {
        if (listening) {
            try {
                recognitionRef.current?.stop();
            } catch {
                // Ignore stop errors
            }
            recognitionRef.current = null;
            setListening(false);
            return;
        }

        const Ctor = getSpeechRecognitionCtor();
        if (!Ctor) {
            toast.error(t('ui.editorVoiceUnsupported'));
            return;
        }

        try {
            const recognition = new Ctor();
            recognition.continuous = true;
            recognition.interimResults = true;
            recognition.lang = locale === 'vi' ? 'vi-VN' : 'en-US';
            recognition.onresult = (event) => {
                if (editor.isDestroyed) return;
                let finalChunk = '';
                for (let i = event.resultIndex; i < event.results.length; i++) {
                    const res = event.results[i];
                    if (res?.isFinal && res[0]?.transcript) {
                        finalChunk += res[0].transcript;
                    }
                }
                const trimmed = finalChunk.trim();
                if (!trimmed) return;
                const { from } = editor.state.selection;
                const charBefore = from > 1 ? editor.state.doc.textBetween(from - 1, from, '\n', '\n') : '';
                const needsSpace = charBefore.length > 0 && !/\s/.test(charBefore);
                editor
                    .chain()
                    .focus()
                    .insertContent(needsSpace ? ` ${trimmed}` : trimmed)
                    .run();
            };
            recognition.onerror = (event) => {
                if (event.error === 'not-allowed' || event.error === 'service-not-allowed') {
                    toast.error(t('ui.editorVoiceDenied'));
                } else if (event.error && event.error !== 'no-speech' && event.error !== 'aborted') {
                    toast.error(t('ui.editorVoiceFailed'));
                }
                setListening(false);
                recognitionRef.current = null;
            };
            recognition.onend = () => {
                setListening(false);
                recognitionRef.current = null;
            };
            recognitionRef.current = recognition;
            recognition.start();
            setListening(true);
        } catch {
            setListening(false);
            recognitionRef.current = null;
            toast.error(t('ui.editorVoiceFailed'));
        }
    };

    const label = !supported
        ? t('ui.editorVoiceUnsupported')
        : listening
          ? t('ui.editorVoiceStop')
          : t('ui.editorVoiceStart');

    return (
        <Button
            type="button"
            variant="ghost"
            size="icon"
            disabled={!supported}
            aria-pressed={listening}
            aria-label={label}
            title={label}
            data-testid="editor-voice-btn"
            onClick={toggle}
            className={
                listening
                    ? 'h-7 w-7 animate-pulse bg-[var(--danger-bg)] text-[var(--danger-fg)]'
                    : 'h-7 w-7 text-[var(--text-secondary)]'
            }
        >
            {listening ? <MicOff className="h-3.5 w-3.5" /> : <Mic className="h-3.5 w-3.5" />}
        </Button>
    );
}
