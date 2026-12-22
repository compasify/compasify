import { Square, Volume2 } from 'lucide-react';
import { useEffect, useState } from 'react';
import { Button } from '@/components/ui/button';
import { useTranslation } from '@/i18n';

/** Vietnamese is told apart by its own letters, so the right voice reads the text. */
export function speechLanguage(text: string): string {
    return /[ăâđêôơưàảãáạằẳẵắặầẩẫấậèẻẽéẹềểễếệìỉĩíịòỏõóọồổỗốộờởỡớợùủũúụừửữứựỳỷỹýỵ]/i.test(text) ? 'vi-VN' : 'en-US';
}

/** Reads text with the browser's own voice; hidden where the browser cannot speak. */
export function ReadAloudButton({ text }: { text: string }) {
    const { t } = useTranslation();
    const [speaking, setSpeaking] = useState(false);
    const supported = typeof window !== 'undefined' && 'speechSynthesis' in window;

    // Stop when the text changes or the panel closes.
    useEffect(() => {
        if (!supported) return;
        return () => {
            window.speechSynthesis.cancel();
            setSpeaking(false);
        };
    }, [supported, text]);

    if (!supported || !text.trim()) return null;

    const toggle = () => {
        window.speechSynthesis.cancel();
        if (speaking) {
            setSpeaking(false);
            return;
        }
        const utterance = new SpeechSynthesisUtterance(text);
        utterance.lang = speechLanguage(text);
        utterance.onend = utterance.onerror = () => setSpeaking(false);
        window.speechSynthesis.speak(utterance);
        setSpeaking(true);
    };

    return (
        <Button type="button" variant="outline" size="sm" className="h-7 gap-1 px-2 text-xs" onClick={toggle}>
            {speaking ? <Square className="size-3.5" /> : <Volume2 className="size-3.5" />}
            {speaking ? t('docs.ai.stopReading') : t('docs.ai.readAloud')}
        </Button>
    );
}
