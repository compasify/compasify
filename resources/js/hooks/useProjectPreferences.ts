import { usePage } from '@inertiajs/react';
import { useSyncExternalStore } from 'react';
import { toast } from 'sonner';
import { useTranslation } from '@/i18n';
import { buildJsonHeaders } from '@/lib/http';
import type { SharedPageProps } from '@/types/auth';
import type { Scale, TimelineColumn } from '@/components/planning/Gantt';
import type { TimelineOrder } from '@/components/planning/TimelineSort';
import type { BoardViewSettings } from '@/components/boards/boardView';
import type { VersionSelection } from '@/components/boards/VersionFilter';
import type { BoardFilterSnapshot, SharedFilters } from '@/lib/views/sharedFilters';
import {
    canCapturePinSnapshot,
    expectedPinRevision,
    latestPreferences,
    recordSettingsWrite,
    resolvePinnedView,
    type SettingsWrite,
} from '@/lib/views/preferenceWrites';

export type IssueOpenMode = 'sidebar' | 'modal' | 'page';

export const DEFAULT_ISSUE_MODE: IssueOpenMode = 'modal';

export interface ProjectPreferences {
    _revision?: number;
    pinnedLists?: { id: number; name: string }[];
    pinnedViews?: PinnedProjectView[];
    viewSettings?: Record<string, ProjectViewSettings>;
    issueMode?: IssueOpenMode;
    weekends?: boolean;
    showKey?: boolean;
    showSprints?: boolean;
    showReleases?: boolean;
    scale?: Scale;
    boardVersion?: VersionSelection;
    backlogVersion?: VersionSelection;
    daysOff?: string[];
    filters?: SharedFilters;
    summaryWidgets?: string[];
    reportWidgets?: string[];
}

export type PinnedViewKind = 'board' | 'calendar' | 'timeline';

export interface PinnedProjectView {
    id: string;
    kind: PinnedViewKind;
    name: string;
}

export interface ProjectViewSettings extends BoardViewSettings {
    weekends?: boolean;
    showKey?: boolean;
    showSprints?: boolean;
    showReleases?: boolean;
    calendarMode?: 'week' | 'month';
    calendarColor?: 'status' | 'priority' | 'type';
    scale?: Scale;
    order?: TimelineOrder;
    critical?: boolean;
    computed?: boolean;
    boardVersion?: VersionSelection;
    timelineColumns?: TimelineColumn[];
    timelineDependencies?: boolean;
    timelineWeekends?: boolean;
    timelineColor?: 'status' | 'priority' | 'type' | 'epic';
    filters?: SharedFilters;
    boardFilters?: BoardFilterSnapshot;
}

const emptyViewSettings: ProjectViewSettings = {};

export function useProjectViewPreferences(projectId: number, kind: PinnedViewKind) {
    const { url } = usePage();
    const { t } = useTranslation();
    const { preferences, save } = useProjectPreferences(projectId);
    const { pin, scope, unavailable } = resolvePinnedView(url, kind, preferences.pinnedViews);
    return {
        pin,
        scope,
        unavailable,
        settings: (!unavailable && preferences.viewSettings?.[scope]) || emptyViewSettings,
        preferences,
        save: (settings: ProjectViewSettings) => {
            if (!unavailable) return save({ viewSettings: { [scope]: settings } });
            toast.error(t('projectUi.pinUnavailable'));
            return Promise.resolve(false);
        },
    };
}

export function useProjectFilterPreferences(projectId: number) {
    const { url } = usePage();
    const { t } = useTranslation();
    const { preferences, save } = useProjectPreferences(projectId);
    const path = new URL(url, 'http://project.local').pathname;
    const kind = (['board', 'calendar', 'timeline'] as const).find((kind) => path === `/projects/${projectId}/${kind}`);
    const { pin, unavailable } = kind ? resolvePinnedView(url, kind, preferences.pinnedViews) : {};
    return {
        filters: (pin && preferences.viewSettings?.[pin.id]?.filters) ?? preferences.filters,
        saveFilters: (filters: SharedFilters) => {
            if (!unavailable) return save(pin ? { viewSettings: { [pin.id]: { filters } } } : { filters });
            toast.error(t('projectUi.pinUnavailable'));
            return Promise.resolve(false);
        },
    };
}

// A visit (including browser history) can deliver props read before a PATCH finished.
const changes = new Map<string, ProjectPreferences>();
const listeners = new Set<() => void>();
function subscribe(fn: () => void) {
    listeners.add(fn);
    return () => {
        listeners.delete(fn);
    };
}
const empty: ProjectPreferences = {};
const writes = new Map<string, Promise<{ ok: boolean; localSettings?: SettingsWrite }>>();

export function useProjectPreferences(projectId: number) {
    const { props } = usePage<SharedPageProps>();
    const { t } = useTranslation();
    const context = props.projectContext?.projectId === projectId ? props.projectContext : null;
    const initial = context?.preferences ?? empty;
    const identity = `${props.auth?.user?.id}:${projectId}`;
    const confirmed = useSyncExternalStore(
        subscribe,
        () => (context && props.auth?.user ? changes.get(identity) : undefined),
        () => undefined,
    );
    const saving = useSyncExternalStore(
        subscribe,
        () => writes.has(identity),
        () => false,
    );
    const preferences = latestPreferences(initial, confirmed);
    async function save(
        settings: Omit<ProjectPreferences, 'pinnedLists' | '_revision'> & { pinnedLists?: number[] },
        options?: { capturesCurrentView?: boolean },
    ) {
        const endpoint = `/projects/${projectId}/preferences`;
        const replacesPins = settings.pinnedViews !== undefined || settings.pinnedLists !== undefined;
        const previous = writes.get(identity);
        if (
            options?.capturesCurrentView &&
            !canCapturePinSnapshot(preferences, changes.get(identity), Boolean(previous))
        ) {
            toast.error(t('projectUi.pinSettingsSaving'));
            return false;
        }
        function publish(updated: ProjectPreferences) {
            if (!props.auth?.user) return;
            changes.set(identity, latestPreferences(updated, changes.get(identity)));
            listeners.forEach((fn) => fn());
        }
        const pending = (
            previous ?? Promise.resolve<{ ok: boolean; localSettings?: SettingsWrite }>({ ok: true })
        ).then(async ({ localSettings }) => {
            try {
                const expected_revision = replacesPins ? expectedPinRevision(preferences, localSettings) : undefined;
                const response = await fetch(endpoint, {
                    method: 'PATCH',
                    headers: buildJsonHeaders(),
                    body: JSON.stringify({ settings, expected_revision }),
                });
                if (response.status === 409) {
                    const latest = await fetch(endpoint, {
                        headers: { Accept: 'application/json' },
                        cache: 'no-store',
                    });
                    if (!latest.ok || !latest.headers.get('content-type')?.includes('application/json')) {
                        toast.error(t('projectUi.pinsConflictReload'));
                    } else {
                        publish(await latest.json());
                        toast.error(t('projectUi.pinsConflictRetry'));
                    }
                    return { ok: false };
                }
                if (!response.ok || !response.headers.get('content-type')?.includes('application/json'))
                    throw new Error();
                const updated: ProjectPreferences = await response.json();
                publish(updated);
                return {
                    ok: true,
                    localSettings: replacesPins ? undefined : recordSettingsWrite(updated, localSettings),
                };
            } catch {
                toast.error(t('projectUi.preferencesFailed'));
                return { ok: false };
            }
        });
        writes.set(identity, pending);
        listeners.forEach((fn) => fn());
        const { ok } = await pending;
        if (writes.get(identity) === pending) {
            writes.delete(identity);
            listeners.forEach((fn) => fn());
        }
        return ok;
    }
    return { preferences, save, identity, saving };
}
