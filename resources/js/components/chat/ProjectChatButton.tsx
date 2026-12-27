import { router } from '@inertiajs/react';
import { MessagesSquare } from 'lucide-react';
import { useState } from 'react';
import { toast } from 'sonner';
import { Button } from '@/components/ui/button';
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip';
import { useTranslation } from '@/i18n';
import { apiRequest } from '@/lib/http';
import { Confirm } from './Confirm';

/** Opens the channel of a project. Its administrators can turn it on from here. */
export function ProjectChatButton({ projectId }: { projectId: number }) {
    const { t } = useTranslation();
    const [busy, setBusy] = useState(false);
    const [asking, setAsking] = useState(false);
    const path = `/projects/${projectId}/chat`;

    async function run(method: 'GET' | 'POST') {
        setBusy(true);
        const res = await apiRequest<{ conversation_id: number | null; can_create?: boolean }>(path, {
            method,
            fallbackError: t('chat.actionFailed'),
        });
        setBusy(false);
        if (!res.ok || !res.data) toast.error(t('chat.actionFailed'));
        else if (res.data.conversation_id) router.visit(`/chat/${res.data.conversation_id}`);
        else if (res.data.can_create) setAsking(true);
        else toast.info(t('chat.projectChannelOff'));
    }

    return (
        <>
            <Tooltip>
                <TooltipTrigger asChild>
                    <Button
                        type="button"
                        variant="outline"
                        size="icon"
                        disabled={busy}
                        aria-label={t('chat.projectChannel')}
                        data-testid="project-chat"
                        className="size-8 text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                        onClick={() => void run('GET')}
                    >
                        <MessagesSquare className="size-3.5" />
                    </Button>
                </TooltipTrigger>
                <TooltipContent>{t('chat.projectChannel')}</TooltipContent>
            </Tooltip>
            <Confirm
                open={asking}
                title={t('chat.projectChannelTitle')}
                text={t('chat.projectChannelHelp')}
                action={t('chat.turnOn')}
                onClose={() => setAsking(false)}
                onConfirm={() => void run('POST')}
            />
        </>
    );
}
