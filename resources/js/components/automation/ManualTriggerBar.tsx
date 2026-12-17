import { Play, Zap } from 'lucide-react';
import { useEffect, useState } from 'react';
import { toast } from 'sonner';
import { Button } from '@/components/ui/button';
import { useTranslation } from '@/i18n';
import { buildJsonHeaders } from '@/lib/http';

interface ManualButtonDto {
    id: number;
    name: string;
    button_label: string;
    placement: 'issue_card' | 'board' | 'both';
    project_id: number | null;
}

export function ManualTriggerBar({
    projectId,
    placement,
    issueId,
    onTriggered,
}: {
    projectId: number;
    placement: 'issue_card' | 'board';
    issueId?: number;
    onTriggered?: () => void;
}) {
    const { t } = useTranslation();
    const [buttons, setButtons] = useState<ManualButtonDto[]>([]);
    const [runningId, setRunningId] = useState<number | null>(null);

    useEffect(() => {
        let cancelled = false;
        const params = new URLSearchParams({ placement });
        if (issueId) params.set('issue_id', String(issueId));

        fetch(`/projects/${projectId}/automation/buttons?${params.toString()}`, {
            headers: { Accept: 'application/json' },
        })
            .then((res) => (res.ok ? res.json() : null))
            .then((data: { buttons?: ManualButtonDto[] } | null) => {
                if (!cancelled && Array.isArray(data?.buttons)) {
                    setButtons(data.buttons);
                }
            })
            .catch(() => {});

        return () => {
            cancelled = true;
        };
    }, [projectId, placement, issueId]);

    if (buttons.length === 0) return null;

    const triggerButton = async (btn: ManualButtonDto) => {
        setRunningId(btn.id);
        try {
            const res = await fetch(`/automation-rules/${btn.id}/trigger`, {
                method: 'POST',
                headers: buildJsonHeaders(),
                body: JSON.stringify({ issue_id: issueId ?? null, payload: {} }),
            });
            if (!res.ok) {
                toast.error(t('automationV2.triggerFailed'));
                return;
            }
            toast.success(t('automationV2.triggerSuccess', { name: btn.button_label }));
            onTriggered?.();
        } finally {
            setRunningId(null);
        }
    };

    return (
        <div className="flex flex-wrap items-center gap-1.5" data-testid={`manual-trigger-bar-${placement}`}>
            {buttons.map((btn) => (
                <Button
                    key={btn.id}
                    type="button"
                    size="sm"
                    variant="outline"
                    disabled={runningId === btn.id}
                    onClick={() => void triggerButton(btn)}
                    className="h-7 gap-1.5 text-xs"
                    data-testid={`manual-trigger-btn-${btn.id}`}
                >
                    {runningId === btn.id ? (
                        <Play className="h-3 w-3 animate-pulse text-[var(--accent-fg)]" />
                    ) : (
                        <Zap className="h-3 w-3 text-amber-500" />
                    )}
                    <span>{runningId === btn.id ? t('automationV2.triggerRunning') : btn.button_label}</span>
                </Button>
            ))}
        </div>
    );
}
