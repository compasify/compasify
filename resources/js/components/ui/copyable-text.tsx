import { Check, Copy } from 'lucide-react';
import { useEffect, useState } from 'react';
import { toast } from 'sonner';
import { Button } from '@/components/ui/button';
import { useTranslation } from '@/i18n';
import { cn } from '@/lib/utils';

/** A read-only value or snippet with its copy button inside the frame. */
export function CopyableText({
    text,
    label,
    className,
    'data-testid': testId,
}: {
    text: string;
    label?: string;
    className?: string;
    'data-testid'?: string;
}) {
    const { t } = useTranslation();
    const [copied, setCopied] = useState(false);

    useEffect(() => {
        if (!copied) return;
        const timer = setTimeout(() => setCopied(false), 1500);
        return () => clearTimeout(timer);
    }, [copied]);

    const copy = async () => {
        try {
            await navigator.clipboard.writeText(text);
            setCopied(true);
        } catch {
            toast.error(t('common.copyFailed'));
        }
    };

    const action = copied ? t('common.copied') : t('common.copy');

    return (
        <div className="relative min-w-0">
            <pre
                className={cn(
                    'rounded-md border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-3 pr-12 font-mono text-xs whitespace-pre-wrap break-all text-[var(--text-primary)]',
                    className,
                )}
                data-testid={testId}
            >
                {text}
            </pre>
            <Button
                type="button"
                size="icon"
                variant="ghost"
                className="absolute top-1.5 right-1.5 h-7 w-7"
                title={action}
                aria-label={label ? `${action}: ${label}` : action}
                onClick={() => void copy()}
            >
                {copied ? (
                    <Check className="h-3.5 w-3.5 text-[var(--status-done-fg)]" />
                ) : (
                    <Copy className="h-3.5 w-3.5" />
                )}
            </Button>
        </div>
    );
}
