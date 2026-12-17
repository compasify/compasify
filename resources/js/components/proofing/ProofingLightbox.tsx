import { CheckCircle2, GitBranchPlus, MapPin } from 'lucide-react';
import { useState } from 'react';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { useTranslation } from '@/i18n';
import { buildJsonHeaders } from '@/lib/http';

export interface ProofingAnnotation {
    id: number;
    version_number: number;
    x_pct: number;
    y_pct: number;
    page_number: number | null;
    timestamp_ms: number | null;
    body: string;
    status: string;
    converted_issue_id: number | null;
}

export function ProofingLightbox({
    attachmentId,
    assetUrl,
    filename,
    annotations: initialAnnotations,
}: {
    attachmentId: number;
    assetUrl: string;
    filename: string;
    annotations: ProofingAnnotation[];
}) {
    const { t } = useTranslation();
    const [annotations, setAnnotations] = useState<ProofingAnnotation[]>(initialAnnotations);
    const [draftPin, setDraftPin] = useState<{ x: number; y: number } | null>(null);
    const [draftBody, setDraftBody] = useState('');
    const [busy, setBusy] = useState(false);

    const handleCanvasClick = (e: React.MouseEvent<HTMLDivElement>) => {
        const rect = e.currentTarget.getBoundingClientRect();
        const x = Math.round(((e.clientX - rect.left) / rect.width) * 1000) / 10;
        const y = Math.round(((e.clientY - rect.top) / rect.height) * 1000) / 10;
        setDraftPin({ x, y });
    };

    const submitPin = async () => {
        if (!draftPin || !draftBody.trim()) return;
        setBusy(true);
        try {
            const res = await fetch(`/attachments/${attachmentId}/annotations`, {
                method: 'POST',
                headers: buildJsonHeaders(),
                body: JSON.stringify({
                    x_pct: draftPin.x,
                    y_pct: draftPin.y,
                    body: draftBody.trim(),
                }),
            });
            if (res.ok) {
                const data = await res.json();
                setAnnotations((prev) => [...prev, data.annotation]);
                setDraftPin(null);
                setDraftBody('');
            }
        } finally {
            setBusy(false);
        }
    };

    const convertToSubtask = async (annId: number) => {
        setBusy(true);
        try {
            const res = await fetch(`/annotations/${annId}/convert-subtask`, {
                method: 'POST',
                headers: buildJsonHeaders(),
                body: JSON.stringify({}),
            });
            if (res.ok) {
                const data = await res.json();
                setAnnotations((prev) => prev.map((a) => (a.id === annId ? data.annotation : a)));
            }
        } finally {
            setBusy(false);
        }
    };

    const resolvePin = async (annId: number) => {
        setBusy(true);
        try {
            const res = await fetch(`/annotations/${annId}/resolve`, {
                method: 'PATCH',
                headers: buildJsonHeaders(),
                body: JSON.stringify({}),
            });
            if (res.ok) {
                const data = await res.json();
                setAnnotations((prev) => prev.map((a) => (a.id === annId ? data.annotation : a)));
            }
        } finally {
            setBusy(false);
        }
    };

    return (
        <div className="grid gap-4 lg:grid-cols-3">
            <div className="lg:col-span-2 space-y-2">
                <p className="text-xs text-[var(--text-muted)]">{t('proofingHub.clickToPin')}</p>
                <div
                    className="relative cursor-crosshair overflow-hidden rounded-lg border border-[var(--border-subtle)] bg-[var(--surface-subtle)]"
                    onClick={handleCanvasClick}
                >
                    <img src={assetUrl} alt={filename} className="block max-h-[520px] w-full object-contain" />
                    {annotations.map((ann, idx) => (
                        <div
                            key={ann.id}
                            style={{ left: `${ann.x_pct}%`, top: `${ann.y_pct}%` }}
                            className="absolute -translate-x-1/2 -translate-y-1/2 flex h-6 w-6 items-center justify-center rounded-full bg-[var(--accent-bg)] text-xs font-bold text-white shadow"
                            title={ann.body}
                        >
                            {idx + 1}
                        </div>
                    ))}
                    {draftPin && (
                        <div
                            style={{ left: `${draftPin.x}%`, top: `${draftPin.y}%` }}
                            className="absolute -translate-x-1/2 -translate-y-1/2 text-amber-500"
                        >
                            <MapPin className="h-6 w-6" />
                        </div>
                    )}
                </div>
                {draftPin && (
                    <div className="flex gap-2">
                        <Input
                            value={draftBody}
                            onChange={(e) => setDraftBody(e.target.value)}
                            placeholder={`Pin (${draftPin.x}%, ${draftPin.y}%) comment…`}
                        />
                        <Button disabled={busy || !draftBody.trim()} onClick={submitPin}>
                            Save pin
                        </Button>
                    </div>
                )}
            </div>
            <div className="space-y-2">
                <h3 className="text-sm font-semibold">{t('proofingHub.title')}</h3>
                {annotations.map((ann, idx) => (
                    <div
                        key={ann.id}
                        className="rounded-md border border-[var(--border-subtle)] p-2.5 text-xs space-y-2"
                    >
                        <div className="flex items-center justify-between">
                            <span className="font-semibold">
                                #{idx + 1} ({ann.x_pct}%, {ann.y_pct}%)
                            </span>
                            <Badge variant="outline">{ann.status}</Badge>
                        </div>
                        <p>{ann.body}</p>
                        <div className="flex flex-wrap gap-1.5">
                            {ann.converted_issue_id ? (
                                <Badge variant="outline">Subtask #{ann.converted_issue_id}</Badge>
                            ) : (
                                <Button
                                    size="sm"
                                    variant="outline"
                                    disabled={busy}
                                    onClick={() => convertToSubtask(ann.id)}
                                >
                                    <GitBranchPlus className="mr-1 h-3 w-3" />
                                    {t('proofingHub.pinToSubtask')}
                                </Button>
                            )}
                            {ann.status !== 'resolved' && (
                                <Button
                                    size="sm"
                                    variant="ghost"
                                    disabled={busy}
                                    onClick={() => resolvePin(ann.id)}
                                >
                                    <CheckCircle2 className="mr-1 h-3 w-3" />
                                    {t('proofingHub.resolvePin')}
                                </Button>
                            )}
                        </div>
                    </div>
                ))}
            </div>
        </div>
    );
}
