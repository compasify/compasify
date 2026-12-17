import { router } from '@inertiajs/react';
import { BellOff, Terminal } from 'lucide-react';
import { useEffect, useState } from 'react';
import { Button } from '@/components/ui/button';
import {
    Dialog,
    DialogContent,
    DialogDescription,
    DialogHeader,
    DialogTitle,
} from '@/components/ui/dialog';
import { Label } from '@/components/ui/label';
import { Switch } from '@/components/ui/switch';
import { Textarea } from '@/components/ui/textarea';
import { useTranslation } from '@/i18n';
import { buildJsonHeaders } from '@/lib/http';

const QUICK_HINTS = [
    '/assign @me',
    '/status In Progress',
    '/priority High',
    '/spend 1h 30m',
    '/due +3d',
    '/label env::prod',
    '/hold Waiting on vendor',
];

export function CommandWindowModal({
    issueId,
    issueKey,
    open,
    onOpenChange,
    onApplied,
}: {
    issueId: number;
    issueKey: string;
    open: boolean;
    onOpenChange: (open: boolean) => void;
    onApplied?: (applied: string[]) => void;
}) {
    const { t } = useTranslation();
    const [command, setCommand] = useState('');
    const [silent, setSilent] = useState(false);
    const [submitting, setSubmitting] = useState(false);
    const [feedback, setFeedback] = useState<string[] | null>(null);
    const [error, setError] = useState<string | null>(null);

    useEffect(() => {
        const onKeyDown = (e: KeyboardEvent) => {
            if (e.ctrlKey && e.altKey && (e.key === 'j' || e.key === 'J')) {
                e.preventDefault();
                onOpenChange(!open);
            }
        };
        window.addEventListener('keydown', onKeyDown);
        return () => window.removeEventListener('keydown', onKeyDown);
    }, [open, onOpenChange]);

    const handleSubmit = async () => {
        const trimmed = command.trim();
        if (!trimmed || submitting) return;
        setSubmitting(true);
        setError(null);
        setFeedback(null);
        try {
            const res = await fetch(`/issues/${issueId}/commands`, {
                method: 'POST',
                headers: buildJsonHeaders(),
                body: JSON.stringify({ command: trimmed, silent }),
            });
            const data = (await res.json().catch(() => ({}))) as { applied?: string[]; error?: string };
            if (!res.ok) {
                setError(data.error ?? t('powerUx.commandFailed'));
                return;
            }
            const applied = data.applied ?? [];
            setFeedback(applied);
            setCommand('');
            onApplied?.(applied);
            router.reload({ preserveUrl: true });
            if (applied.length > 0) {
                onOpenChange(false);
            }
        } catch {
            setError(t('powerUx.commandFailed'));
        } finally {
            setSubmitting(false);
        }
    };

    return (
        <Dialog open={open} onOpenChange={onOpenChange}>
            <DialogContent className="max-w-lg" data-testid="command-window-dialog">
                <DialogHeader>
                    <DialogTitle className="flex items-center gap-2 text-base">
                        <Terminal className="h-4 w-4 text-[var(--accent-primary)]" />
                        <span>
                            {t('powerUx.commandWindowTitle')} · {issueKey}
                        </span>
                    </DialogTitle>
                    <DialogDescription>{t('powerUx.commandWindowDesc')}</DialogDescription>
                </DialogHeader>

                <div className="space-y-3">
                    <Textarea
                        value={command}
                        onChange={(e) => setCommand(e.target.value)}
                        onKeyDown={(e) => {
                            if ((e.metaKey || e.ctrlKey) && e.key === 'Enter') {
                                e.preventDefault();
                                void handleSubmit();
                            }
                        }}
                        rows={4}
                        placeholder={QUICK_HINTS.slice(0, 3).join('\n')}
                        className="font-mono text-xs"
                        data-testid="command-window-input"
                        autoFocus
                    />

                    <div className="flex flex-wrap gap-1.5">
                        {QUICK_HINTS.map((hint) => (
                            <button
                                key={hint}
                                type="button"
                                onClick={() => setCommand((prev) => (prev ? `${prev}\n${hint}` : hint))}
                                className="rounded border border-[var(--border-subtle)] bg-[var(--bg-subtle)] px-2 py-0.5 font-mono text-[11px] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] cursor-pointer"
                            >
                                {hint}
                            </button>
                        ))}
                    </div>

                    <div className="flex items-center justify-between rounded-md border border-[var(--border-subtle)] px-3 py-2">
                        <div className="flex items-center gap-2">
                            <BellOff className="h-3.5 w-3.5 text-[var(--text-muted)]" />
                            <Label htmlFor="command-silent" className="text-xs font-medium cursor-pointer">
                                {t('powerUx.silentMode')}
                            </Label>
                        </div>
                        <Switch
                            id="command-silent"
                            checked={silent}
                            onCheckedChange={setSilent}
                            data-testid="command-window-silent"
                        />
                    </div>

                    {error && <p className="text-xs text-[var(--danger-fg)]">{error}</p>}
                    {feedback && feedback.length > 0 && (
                        <ul className="space-y-1 rounded bg-[var(--bg-subtle)] p-2 text-xs text-emerald-600">
                            {feedback.map((line, i) => (
                                <li key={i}>• {line}</li>
                            ))}
                        </ul>
                    )}
                </div>

                <div className="flex justify-end gap-2 pt-2">
                    <Button type="button" variant="outline" size="sm" onClick={() => onOpenChange(false)}>
                        {t('common.cancel')}
                    </Button>
                    <Button
                        type="button"
                        size="sm"
                        disabled={submitting || !command.trim()}
                        onClick={() => void handleSubmit()}
                        data-testid="command-window-submit"
                    >
                        {t('powerUx.applyCommand')}
                    </Button>
                </div>
            </DialogContent>
        </Dialog>
    );
}
