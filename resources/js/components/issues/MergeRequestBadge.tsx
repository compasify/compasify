import { GitPullRequest } from 'lucide-react';
import { Badge } from '@/components/ui/badge';
import { useTranslation } from '@/i18n';
import type { MergeRequestSummary } from '@/types/issue';

const VARIANTS = { merged: 'success', closed: 'danger', open: 'warning' } as const;

export function mergeRequestState(status: string): keyof typeof VARIANTS {
    const value = status.toLowerCase();
    return value === 'merged' || value === 'closed' ? value : 'open';
}

/** The state of a merge request. It holds no link, so it can sit inside a card that is one. */
export function MergeRequestBadge({ request }: { request: MergeRequestSummary }) {
    const { t } = useTranslation();
    const state = mergeRequestState(request.status);
    return (
        <Badge variant={VARIANTS[state]} className="gap-1 text-[10px]" title={request.title}>
            <GitPullRequest className="size-3" aria-hidden />
            {t(`issues.mergeRequestState.${state}`)}
        </Badge>
    );
}
