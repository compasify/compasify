import { ImageIcon, Smile, X } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import { Button } from '@/components/ui/button';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { useTranslation } from '@/i18n';

const EMOJI_CHOICES = [
    '📄',
    '📘',
    '📗',
    '📕',
    '📙',
    '📓',
    '📝',
    '📌',
    '📎',
    '📊',
    '📈',
    '🗂️',
    '🗒️',
    '📋',
    '🧭',
    '🧪',
    '🧩',
    '🛠️',
    '⚙️',
    '🔧',
    '🚀',
    '🎯',
    '🏁',
    '🧠',
    '💡',
    '🔥',
    '⭐',
    '✅',
    '⚠️',
    '🚨',
    '🐞',
    '🔒',
    '🌐',
    '🏗️',
    '🎨',
    '📣',
    '🤝',
    '👥',
    '🗓️',
    '🧾',
];

const COVER_COLORS = [
    '#0C66E4',
    '#1F845A',
    '#E2B203',
    '#C9372C',
    '#6E5DC6',
    '#2898BD',
    '#AE4787',
    '#626F86',
    '#CCE0FF',
    '#BAF3DB',
    '#F8E6A0',
    '#FFD5D2',
    '#DFD8FD',
    '#C6EDFB',
    '#FDD0EC',
    '#DCDFE4',
];

export function PageBannerTitle({
    title,
    iconEmoji,
    coverColor,
    editable,
    onTitleChange,
    onIconChange,
    onCoverChange,
}: {
    title: string;
    iconEmoji: string | null;
    coverColor: string | null;
    editable: boolean;
    onTitleChange: (title: string) => void;
    onIconChange: (emoji: string | null) => void;
    onCoverChange: (color: string | null) => void;
}) {
    const { t } = useTranslation();
    const textareaRef = useRef<HTMLTextAreaElement>(null);
    const [emojiOpen, setEmojiOpen] = useState(false);
    const [coverOpen, setCoverOpen] = useState(false);

    useEffect(() => {
        const el = textareaRef.current;
        if (!el) return;
        el.style.height = 'auto';
        el.style.height = `${el.scrollHeight}px`;
    }, [title]);

    const emojiPicker = (
        <PopoverContent align="start" className="w-72 p-2">
            <div className="grid grid-cols-8 gap-1">
                {EMOJI_CHOICES.map((emoji) => (
                    <button
                        key={emoji}
                        type="button"
                        onClick={() => {
                            onIconChange(emoji);
                            setEmojiOpen(false);
                        }}
                        className="flex h-8 w-8 cursor-pointer items-center justify-center rounded text-lg hover:bg-[var(--bg-hover)]"
                    >
                        {emoji}
                    </button>
                ))}
            </div>
            {iconEmoji && (
                <Button
                    type="button"
                    variant="ghost"
                    size="sm"
                    className="mt-2 w-full"
                    onClick={() => {
                        onIconChange(null);
                        setEmojiOpen(false);
                    }}
                >
                    <X className="h-3.5 w-3.5" />
                    {t('docs.banner.removeIcon')}
                </Button>
            )}
        </PopoverContent>
    );

    return (
        <div className="group/banner" data-testid="page-banner">
            {coverColor ? (
                <div
                    className="relative -mx-4 mb-2 h-32 sm:-mx-8 sm:h-40 print:hidden"
                    style={{ backgroundColor: coverColor }}
                    data-testid="page-cover"
                >
                    {editable && (
                        <div className="absolute bottom-2 right-3 flex gap-1 opacity-0 transition-opacity group-hover/banner:opacity-100">
                            <Popover open={coverOpen} onOpenChange={setCoverOpen}>
                                <PopoverTrigger asChild>
                                    <Button type="button" size="sm" variant="secondary" className="h-7 text-xs">
                                        {t('docs.banner.changeCover')}
                                    </Button>
                                </PopoverTrigger>
                                <CoverPicker
                                    onPick={(c) => {
                                        onCoverChange(c);
                                        setCoverOpen(false);
                                    }}
                                />
                            </Popover>
                            <Button
                                type="button"
                                size="sm"
                                variant="secondary"
                                className="h-7 text-xs"
                                onClick={() => onCoverChange(null)}
                            >
                                {t('docs.banner.removeCover')}
                            </Button>
                        </div>
                    )}
                </div>
            ) : (
                <div className="h-8" />
            )}

            <div className={coverColor && iconEmoji ? '-mt-10' : ''}>
                {iconEmoji &&
                    (editable ? (
                        <Popover open={emojiOpen} onOpenChange={setEmojiOpen}>
                            <PopoverTrigger asChild>
                                <button
                                    type="button"
                                    aria-label={t('docs.banner.changeIcon')}
                                    data-testid="page-icon-button"
                                    className="relative cursor-pointer rounded-lg p-1 text-5xl leading-none hover:bg-[var(--bg-hover)]"
                                >
                                    {iconEmoji}
                                </button>
                            </PopoverTrigger>
                            {emojiPicker}
                        </Popover>
                    ) : (
                        <span className="relative p-1 text-5xl leading-none">{iconEmoji}</span>
                    ))}

                {editable && (
                    <div className="mt-2 flex h-7 gap-1 opacity-0 transition-opacity group-hover/banner:opacity-100 focus-within:opacity-100 print:hidden">
                        {!iconEmoji && (
                            <Popover open={emojiOpen} onOpenChange={setEmojiOpen}>
                                <PopoverTrigger asChild>
                                    <Button
                                        type="button"
                                        variant="ghost"
                                        size="sm"
                                        className="h-7 text-xs"
                                        data-testid="page-add-icon"
                                    >
                                        <Smile className="h-3.5 w-3.5" />
                                        {t('docs.banner.addIcon')}
                                    </Button>
                                </PopoverTrigger>
                                {emojiPicker}
                            </Popover>
                        )}
                        {!coverColor && (
                            <Popover open={coverOpen} onOpenChange={setCoverOpen}>
                                <PopoverTrigger asChild>
                                    <Button
                                        type="button"
                                        variant="ghost"
                                        size="sm"
                                        className="h-7 text-xs"
                                        data-testid="page-add-cover"
                                    >
                                        <ImageIcon className="h-3.5 w-3.5" />
                                        {t('docs.banner.addCover')}
                                    </Button>
                                </PopoverTrigger>
                                <CoverPicker
                                    onPick={(c) => {
                                        onCoverChange(c);
                                        setCoverOpen(false);
                                    }}
                                />
                            </Popover>
                        )}
                    </div>
                )}

                <textarea
                    ref={textareaRef}
                    value={title}
                    rows={1}
                    readOnly={!editable}
                    onChange={(e) => onTitleChange(e.target.value.replace(/\n/g, ' '))}
                    onKeyDown={(e) => {
                        if (e.key === 'Enter') {
                            e.preventDefault();
                            const editorEl = document.querySelector<HTMLElement>('[data-testid="doc-editor-content"]');
                            editorEl?.focus();
                        }
                    }}
                    placeholder={t('docs.untitled')}
                    aria-label={t('docs.banner.titleLabel')}
                    data-testid="page-title-input"
                    maxLength={500}
                    className="mt-1 w-full resize-none overflow-hidden bg-transparent text-3xl font-bold leading-tight text-[var(--text-primary)] outline-none placeholder:text-[var(--text-muted)] sm:text-4xl"
                />
            </div>
        </div>
    );
}

function CoverPicker({ onPick }: { onPick: (color: string) => void }) {
    const { t } = useTranslation();
    return (
        <PopoverContent align="start" className="w-64 p-3">
            <p className="mb-2 text-xs font-semibold text-[var(--text-secondary)]">{t('docs.banner.coverColor')}</p>
            <div className="grid grid-cols-8 gap-1.5">
                {COVER_COLORS.map((color) => (
                    <button
                        key={color}
                        type="button"
                        aria-label={color}
                        onClick={() => onPick(color)}
                        className="h-6 w-6 cursor-pointer rounded-md border border-[var(--border-subtle)] hover:scale-110"
                        style={{ backgroundColor: color }}
                    />
                ))}
            </div>
        </PopoverContent>
    );
}
