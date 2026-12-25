import { type MouseEvent, type ReactNode, useCallback, useRef, useState } from 'react';
import { toast } from 'sonner';
import { DeleteIssueDialog } from '@/components/boards/BoardColumnDialogs';
import { TransitionScreenModal, type TransitionSubmitPayload } from '@/components/boards/TransitionScreenModal';
import { useTranslation } from '@/i18n';
import { openIssueCreate } from '@/layouts/AppShell';
import type { AvailableTransitionDto, BoardMetadata } from '@/types/board';
import type { CustomFieldDto } from '@/types/search';
import {
    IssueActionMenu,
    type IssueMenuAction,
    type IssueMenuIssue,
    type IssueMenuOptions,
    type IssueMenuPermissions,
    type IssueMenuTarget,
} from './IssueActionMenu';
import { CloneIssueDialog, WebLinkDialog } from './IssueMenuDialogs';
import { sendIssueRequest } from './issueRequest';

type MenuExtras<T extends IssueMenuIssue> = Partial<Omit<IssueMenuTarget<T>, 'issue' | 'x' | 'y'>>;

type OpenDialog<T> =
    | { type: 'clone' | 'webLink' | 'delete'; issue: T }
    | { type: 'transition'; issue: T; transition: AvailableTransitionDto };

/** Whether a right-click here belongs to the browser, as in a text field. */
export function keepsBrowserMenu(target: EventTarget | null): boolean {
    return target instanceof Element && target.closest('input, textarea, [contenteditable="true"]') !== null;
}

/** The new values an action writes with a plain edit of the issue, or null when it needs its own request. */
export function editPayload(action: IssueMenuAction, issue: IssueMenuIssue): Record<string, unknown> | null {
    switch (action.type) {
        case 'assign':
            return action.userId === issue.assignee_id ? null : { assignee_id: action.userId };
        case 'priority':
            return action.priorityId === issue.priority_id ? null : { priority_id: action.priorityId };
        case 'epic':
            return action.epicId === issue.epic_id ? null : { epic_id: action.epicId };
        case 'sprint':
            return action.sprintId === issue.sprint_id ? null : { sprint_id: action.sprintId };
        case 'labels':
            return { labels: action.names };
        default:
            return null;
    }
}

/**
 * One issue menu for a whole page. Rows and cards only call `openMenu`; the page renders `menu` once.
 * `onAction` lets the page take an action itself by returning true, for example to move a card.
 */
export function useIssueActionMenu<T extends IssueMenuIssue>({
    projectId,
    permissions,
    options,
    screenFields,
    currentUserId,
    childTypeFor,
    onAction,
    onChanged,
}: {
    projectId: number;
    permissions: IssueMenuPermissions;
    options: IssueMenuOptions;
    screenFields: Pick<BoardMetadata, 'resolutions' | 'teams'> & { customFields?: CustomFieldDto[] };
    currentUserId: number | null;
    /** The type a new child of this issue gets; leave out where children cannot be added. */
    childTypeFor?: (issue: T) => number | undefined;
    onAction?: (issue: T, action: IssueMenuAction) => boolean;
    onChanged: () => void;
}): {
    openMenu: (event: MouseEvent<HTMLElement>, issue: T, extras?: MenuExtras<T>) => void;
    menu: ReactNode;
} {
    const { t } = useTranslation();
    const [target, setTarget] = useState<IssueMenuTarget<T> | null>(null);
    const [dialog, setDialog] = useState<OpenDialog<T> | null>(null);
    const [transitionBusy, setTransitionBusy] = useState(false);
    const [transitionError, setTransitionError] = useState<string | null>(null);
    const origin = useRef<HTMLElement | null>(null);
    const marked = useRef<Element | null>(null);

    const mark = (element: Element | null) => {
        marked.current?.removeAttribute('data-menu-open');
        element?.setAttribute('data-menu-open', '');
        marked.current = element;
    };

    const openMenu = useCallback((event: MouseEvent<HTMLElement>, issue: T, extras: MenuExtras<T> = {}) => {
        const isRightClick = event.type === 'contextmenu';
        if (isRightClick) {
            if (keepsBrowserMenu(event.target)) return;
            event.preventDefault();
        }
        const element = event.currentTarget;
        const rect = element.getBoundingClientRect();
        const focused = document.activeElement;
        origin.current = focused instanceof HTMLElement && element.contains(focused) ? focused : element;
        mark(element.closest('[data-issue-menu-row]'));
        // A menu opened from the keyboard has no pointer position.
        const atPointer = isRightClick && (event.clientX !== 0 || event.clientY !== 0);
        setTarget({
            moves: {},
            ...extras,
            issue,
            x: atPointer ? event.clientX : rect.left,
            y: atPointer ? event.clientY : rect.bottom,
        });
    }, []);

    const copy = async (text: string) => {
        try {
            await navigator.clipboard.writeText(text);
            toast.success(t('agile.board.copied'));
        } catch {
            toast.error(text);
        }
    };

    const save = async (url: string, method: 'POST' | 'PATCH' | 'DELETE', payload: unknown, done: string) => {
        const { error } = await sendIssueRequest(url, method, payload, t('issueMenu.unknownError'));
        if (error !== null) toast.error(error);
        else toast.success(done);
        onChanged();
    };

    const transitionIssue = async (issue: T, transition: AvailableTransitionDto, payload?: TransitionSubmitPayload) => {
        setTransitionBusy(true);
        const { error, status, body } = await sendIssueRequest(
            `/issues/${issue.id}/transitions`,
            'POST',
            { transition_id: transition.id, to_status_id: transition.to_status_id, ...payload },
            t('issueMenu.unknownError'),
        );
        setTransitionBusy(false);
        if (error === null) {
            setDialog(null);
            toast.success(t('agile.board.updated', { key: issue.key }));
            onChanged();
            return;
        }
        if (payload) {
            setTransitionError(error);
            return;
        }
        if (status === 422 && (body.requires_screen || body.requires_comment)) {
            setTransitionError(null);
            setDialog({
                type: 'transition',
                issue,
                transition: {
                    ...transition,
                    requires_screen: true,
                    requires_comment: Boolean(body.requires_comment ?? transition.requires_comment),
                    transition_fields: Array.isArray(body.transition_fields)
                        ? (body.transition_fields as AvailableTransitionDto['transition_fields'])
                        : transition.transition_fields,
                },
            });
            return;
        }
        toast.error(error);
        onChanged();
    };

    const run = (issue: T, action: IssueMenuAction) => {
        if (action.type === 'editSummary') {
            target?.onEditSummary?.();
            return;
        }
        if (onAction?.(issue, action)) return;
        const base = `/issues/${issue.id}`;
        switch (action.type) {
            case 'copyLink':
                void copy(`${window.location.origin}/browse/${issue.key}`);
                return;
            case 'copyKey':
                void copy(issue.key);
                return;
            case 'clone':
            case 'webLink':
            case 'delete':
                setDialog({ type: action.type, issue });
                return;
            case 'transition': {
                const { transition } = action;
                if (
                    transition.requires_screen ||
                    transition.requires_comment ||
                    transition.transition_fields.length > 0
                ) {
                    setTransitionError(null);
                    setDialog({ type: 'transition', issue, transition });
                } else void transitionIssue(issue, transition);
                return;
            }
            case 'flag':
                void save(
                    `${base}/flag`,
                    action.flagged ? 'POST' : 'DELETE',
                    undefined,
                    t(action.flagged ? 'agile.board.flagAdded' : 'agile.board.flagRemoved', { key: issue.key }),
                );
                return;
            case 'archive':
                void save(`${base}/archive`, 'POST', undefined, t('issues.archivedToast', { key: issue.key }));
                return;
            case 'addChild': {
                const typeId = childTypeFor?.(issue);
                if (typeId === undefined) return;
                const option = { id: issue.id, key: issue.key, summary: issue.summary };
                openIssueCreate({
                    projectId,
                    lockProject: true,
                    issue_type_id: typeId,
                    ...(issue.issue_type.hierarchy_level >= 2
                        ? { epic_id: issue.id, epic_option: option }
                        : { parent_id: issue.id, parent_option: option }),
                    redirect_back: true,
                });
                return;
            }
            default: {
                const payload = editPayload(action, issue);
                if (payload) void save(base, 'PATCH', payload, t('agile.board.updated', { key: issue.key }));
            }
        }
    };

    const closeDialog = () => setDialog(null);

    const menu = (
        <>
            {target && (
                <IssueActionMenu
                    key={target.issue.id}
                    target={{
                        ...target,
                        canAddChild: Boolean(permissions.canCreate && childTypeFor?.(target.issue) !== undefined),
                    }}
                    permissions={permissions}
                    options={options}
                    currentUserId={currentUserId}
                    onAction={(action) => run(target.issue, action)}
                    onClose={() => {
                        mark(null);
                        setTarget(null);
                    }}
                    onRestoreFocus={() => origin.current?.focus({ preventScroll: true })}
                />
            )}
            {dialog?.type === 'clone' && (
                <CloneIssueDialog
                    issue={dialog.issue}
                    canLink={Boolean(permissions.canLink)}
                    onClose={closeDialog}
                    onCloned={onChanged}
                />
            )}
            {dialog?.type === 'webLink' && <WebLinkDialog issue={dialog.issue} onClose={closeDialog} />}
            <DeleteIssueDialog
                issue={dialog?.type === 'delete' ? dialog.issue : null}
                onOpenChange={(open) => !open && closeDialog()}
                onConfirm={() => {
                    if (dialog?.type !== 'delete') return;
                    closeDialog();
                    void save(
                        `/issues/${dialog.issue.id}`,
                        'DELETE',
                        undefined,
                        t('agile.board.issueDeleted', { key: dialog.issue.key }),
                    );
                }}
            />
            <TransitionScreenModal
                open={dialog?.type === 'transition'}
                onOpenChange={(open) => !open && !transitionBusy && closeDialog()}
                issueKey={dialog?.issue.key ?? ''}
                transition={dialog?.type === 'transition' ? dialog.transition : null}
                metadata={{ ...options, ...screenFields }}
                submitting={transitionBusy}
                error={transitionError}
                onSubmit={(payload) =>
                    dialog?.type === 'transition' && void transitionIssue(dialog.issue, dialog.transition, payload)
                }
            />
        </>
    );

    return { openMenu, menu };
}
