import { useEffect, useState } from 'react';
import { useTranslation } from '@/i18n';
import type { ActivityDto, AttachmentDto, CommentDto, WorklogDto } from '@/types/issue';
import { ActivityStream } from './ActivityStream';
import { AttachmentLightbox } from './AttachmentLightbox';

interface IssueActivityData {
    comments: CommentDto[];
    activities: ActivityDto[];
    attachments: AttachmentDto[];
    worklogs?: WorklogDto[];
    canComment: boolean;
    canAttach: boolean;
}

export function IssueActivityPanel({ issueId, revision }: { issueId: number; revision: number }) {
    const { t } = useTranslation();
    const [activity, setActivity] = useState<IssueActivityData>();
    const [failed, setFailed] = useState(false);
    const [edits, setEdits] = useState(0);

    useEffect(() => {
        const controller = new AbortController();
        const { signal } = controller;
        async function load() {
            try {
                const response = await fetch(`/issues/${issueId}/activity`, {
                    headers: { Accept: 'application/json' },
                    signal,
                });
                if (!response.ok) {
                    if (!signal.aborted && [401, 403, 404, 410].includes(response.status)) setActivity(undefined);
                    throw new Error();
                }
                const data: IssueActivityData = await response.json();
                if (!signal.aborted) {
                    setActivity(data);
                    setFailed(false);
                }
            } catch {
                if (!signal.aborted) setFailed(true);
            }
        }
        void load();
        return () => controller.abort();
    }, [issueId, revision, edits]);

    const refresh = () => setEdits((value) => value + 1);
    if (!activity)
        return <p role={failed ? 'alert' : 'status'}>{t(failed ? 'agile.board.requestFailed' : 'common.loading')}</p>;

    return (
        <div className="space-y-4 border-t border-[var(--border-subtle)] pt-3">
            {failed && <p role="alert">{t('agile.board.requestFailed')}</p>}
            <AttachmentLightbox
                issueId={issueId}
                attachments={activity.attachments}
                canEdit={activity.canAttach}
                onUpdated={refresh}
            />
            <ActivityStream
                issueId={issueId}
                comments={activity.comments}
                activities={activity.activities}
                worklogs={activity.worklogs}
                canComment={activity.canComment}
                onUpdated={refresh}
            />
        </div>
    );
}
