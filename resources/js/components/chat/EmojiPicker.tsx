import type { ReactNode } from 'react';
import { useState } from 'react';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { useTranslation } from '@/i18n';

const EMOJI = [
    '👍 👎 👏 🙌 🙏 💪 👌 🤝 ✌️ 🤞 👋 ✋ 👀 🫡 🤔 💯',
    '😀 😄 😁 😅 😂 🤣 😊 😉 😍 😘 😎 🥳 🤩 🙂 🙃 😇',
    '😐 😬 😴 😮 😱 😢 😭 😤 😡 🤯 😵 🤒 🥲 😓 😔 🤷',
    '❤️ 🧡 💛 💚 💙 💜 🖤 💔 🎉 🎊 🎁 🏆 🥇 🔥 ✨ ⭐',
    '✅ ❌ ⚠️ ❗ ❓ ⏳ ⏰ 📌 📎 📅 📈 📉 💡 🔒 🔑 🔗',
    '🚀 🐛 🛠️ 💻 📱 📦 📝 💰 ☕ 🍵 🍜 🍰 🍻 🌧️ ☀️ 🌈',
].flatMap((line) => line.split(' '));

export function EmojiPicker({ children, onPick }: { children: ReactNode; onPick: (emoji: string) => void }) {
    const { t } = useTranslation();
    const [open, setOpen] = useState(false);
    return (
        <Popover open={open} onOpenChange={setOpen}>
            <PopoverTrigger asChild>{children}</PopoverTrigger>
            <PopoverContent className="w-auto p-2" aria-label={t('chat.emoji')} data-testid="chat-emoji-picker">
                <div className="grid max-h-60 grid-cols-8 gap-0.5 overflow-y-auto">
                    {EMOJI.map((emoji) => (
                        <button
                            key={emoji}
                            type="button"
                            className="flex size-9 cursor-pointer items-center justify-center rounded-md text-lg hover:bg-[var(--bg-hover)] focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)] focus-visible:outline-none"
                            onClick={() => {
                                setOpen(false);
                                onPick(emoji);
                            }}
                        >
                            {emoji}
                        </button>
                    ))}
                </div>
            </PopoverContent>
        </Popover>
    );
}
