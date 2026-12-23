import { ImagePlus, Loader2, Sparkles, X } from 'lucide-react';
import { useRef, useState } from 'react';
import { toast } from 'sonner';
import { Button } from '@/components/ui/button';
import { Label } from '@/components/ui/label';
import { Textarea } from '@/components/ui/textarea';
import { useTranslation } from '@/i18n';
import { apiRequest } from '@/lib/http';
import { readPictureForAi } from './pictureForAi';

export interface SuggestedIssue {
    summary: string;
    description_markdown: string;
    issue_type_id: number | null;
    priority_id: number | null;
    labels: string[];
}

/** Lets someone paste a log or a screenshot and have AI fill in the create form. */
export function IssueAiDraft({
    projectId,
    onDraft,
}: {
    projectId: string;
    /** Fills in the form and returns how to put back what was there. */
    onDraft: (issue: SuggestedIssue) => () => void;
}) {
    const { t } = useTranslation();
    const fileInput = useRef<HTMLInputElement>(null);
    const [isOpen, setIsOpen] = useState(false);
    const [text, setText] = useState('');
    const [picture, setPicture] = useState<string | null>(null);
    const [isWorking, setIsWorking] = useState(false);
    const [error, setError] = useState<string | null>(null);

    const addPicture = async (file: File) => {
        setError(null);
        const read = await readPictureForAi(file);
        if (read) setPicture(read);
        else setError(t('globalCreate.aiDraft.imageFailed'));
    };

    const submit = async () => {
        setIsWorking(true);
        setError(null);
        const result = await apiRequest<SuggestedIssue>(`/projects/${projectId}/ai/issue-draft`, {
            method: 'POST',
            body: { text: text.trim() || null, image: picture },
            fallbackError: t('globalCreate.aiDraft.failed'),
        });
        setIsWorking(false);
        if (!result.ok || !result.data) {
            setError(result.status === 422 && result.error ? result.error : t('globalCreate.aiDraft.failed'));
            return;
        }
        const undo = onDraft(result.data);
        setIsOpen(false);
        toast.success(t('globalCreate.aiDraft.done'), {
            action: {
                label: t('globalCreate.aiDraft.undo'),
                onClick: () => {
                    undo();
                    setIsOpen(true);
                },
            },
        });
    };

    if (!isOpen) {
        return (
            <Button
                type="button"
                variant="outline"
                size="sm"
                className="gap-1.5"
                onClick={() => setIsOpen(true)}
                data-testid="ai-draft-open"
            >
                <Sparkles className="h-3.5 w-3.5 text-[var(--accent-fg)]" />
                {t('globalCreate.aiDraft.open')}
            </Button>
        );
    }

    return (
        <section
            aria-labelledby="ai-draft-title"
            className="space-y-2 rounded-md border border-[var(--border-default)] bg-[var(--bg-surface)] p-3"
        >
            <div className="flex items-start justify-between gap-2">
                <div className="space-y-0.5">
                    <h3 id="ai-draft-title" className="flex items-center gap-1.5 text-sm font-medium">
                        <Sparkles className="h-3.5 w-3.5 text-[var(--accent-fg)]" />
                        {t('globalCreate.aiDraft.open')}
                    </h3>
                    <p className="text-xs text-[var(--text-muted)]">{t('globalCreate.aiDraft.hint')}</p>
                </div>
                <Button
                    type="button"
                    variant="ghost"
                    size="icon"
                    className="h-7 w-7 shrink-0"
                    onClick={() => setIsOpen(false)}
                    aria-label={t('common.close')}
                >
                    <X className="h-3.5 w-3.5" />
                </Button>
            </div>

            <Label htmlFor="ai-draft-text" className="sr-only">
                {t('globalCreate.aiDraft.textLabel')}
            </Label>
            <Textarea
                id="ai-draft-text"
                data-testid="ai-draft-text"
                autoFocus
                rows={5}
                value={text}
                disabled={isWorking}
                onChange={(e) => setText(e.target.value)}
                onPaste={(e) => {
                    const file = Array.from(e.clipboardData.files).find((f) => f.type.startsWith('image/'));
                    if (!file) return;
                    e.preventDefault();
                    void addPicture(file);
                }}
                placeholder={t('globalCreate.aiDraft.placeholder')}
                className="max-h-60 text-xs"
            />

            {picture && (
                <div className="flex items-start gap-2">
                    <img
                        src={picture}
                        alt={t('globalCreate.aiDraft.imageAlt')}
                        className="max-h-28 rounded border border-[var(--border-default)]"
                    />
                    <Button
                        type="button"
                        variant="ghost"
                        size="sm"
                        disabled={isWorking}
                        onClick={() => setPicture(null)}
                    >
                        {t('globalCreate.aiDraft.removeImage')}
                    </Button>
                </div>
            )}

            {error && (
                <p role="alert" className="text-xs text-[var(--danger-fg)]">
                    {error}
                </p>
            )}

            <div className="flex flex-wrap justify-between gap-2">
                <input
                    ref={fileInput}
                    type="file"
                    accept="image/png,image/jpeg,image/webp"
                    className="hidden"
                    onChange={(e) => {
                        const file = e.target.files?.[0];
                        e.target.value = '';
                        if (file) void addPicture(file);
                    }}
                />
                <Button
                    type="button"
                    variant="ghost"
                    size="sm"
                    className="gap-1.5"
                    disabled={isWorking}
                    onClick={() => fileInput.current?.click()}
                >
                    <ImagePlus className="h-3.5 w-3.5" />
                    {t('globalCreate.aiDraft.addImage')}
                </Button>
                <Button
                    type="button"
                    size="sm"
                    className="gap-1.5"
                    disabled={isWorking || (!text.trim() && !picture)}
                    onClick={() => void submit()}
                    data-testid="ai-draft-submit"
                >
                    {isWorking && <Loader2 className="h-3.5 w-3.5 animate-spin" />}
                    {isWorking ? t('globalCreate.aiDraft.working') : t('globalCreate.aiDraft.submit')}
                </Button>
            </div>
        </section>
    );
}
