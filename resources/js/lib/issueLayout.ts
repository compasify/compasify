import type { TranslationKey } from '@/i18n';
import type { WorkTypeSettingEntry } from '@/types/org';
import type { CustomFieldDto } from '@/types/search';

export interface SystemDetailsFieldMeta {
    key: string;
    labelKey: TranslationKey;
    fallbackLabel: string;
    shortcut?: string;
}

/**
 * Canonical system fields available for Project Settings -> Work Types -> Issue Layout
 * and rendered inside the right-hand Details card of IssueDetailView.
 */
export const DETAILS_SYSTEM_FIELDS: readonly SystemDetailsFieldMeta[] = [
    { key: 'assignee', labelKey: 'issues.assignee', fallbackLabel: 'Assignee', shortcut: 'A' },
    { key: 'epic', labelKey: 'issues.epicLink', fallbackLabel: 'Parent / Epic' },
    { key: 'priority', labelKey: 'issues.priority', fallbackLabel: 'Priority', shortcut: 'P' },
    { key: 'labels', labelKey: 'issues.labels', fallbackLabel: 'Labels', shortcut: 'L' },
    { key: 'due_date', labelKey: 'issues.dueDate', fallbackLabel: 'Due date', shortcut: 'F' },
    { key: 'team', labelKey: 'issues.team', fallbackLabel: 'Team' },
    { key: 'start_date', labelKey: 'issues.startDate', fallbackLabel: 'Start date' },
    { key: 'sprint', labelKey: 'ui.sprintLabel', fallbackLabel: 'Sprint' },
    { key: 'story_points', labelKey: 'issues.storyPoints', fallbackLabel: 'Story points' },
    { key: 'reporter', labelKey: 'issues.reporter', fallbackLabel: 'Reporter' },
    { key: 'components', labelKey: 'issues.components', fallbackLabel: 'Components' },
    { key: 'fix_versions', labelKey: 'issues.fixVersions', fallbackLabel: 'Fix versions' },
    { key: 'affects_versions', labelKey: 'issues.affectsVersions', fallbackLabel: 'Affects versions' },
    { key: 'placements', labelKey: 'planning.multiHomingProjects', fallbackLabel: 'Projects' },
    { key: 'security_level', labelKey: 'search.admin.securityLevel', fallbackLabel: 'Security level' },
];

export const DEFAULT_CONTEXT_FIELDS: readonly string[] = [
    'assignee',
    'epic',
    'priority',
    'labels',
    'due_date',
    'team',
    'start_date',
    'sprint',
    'story_points',
];

export const DEFAULT_HIDDEN_FIELDS: readonly string[] = [
    'reporter',
    'components',
    'fix_versions',
    'affects_versions',
    'placements',
    'security_level',
];

/**
 * Legacy or non-details keys that may exist in previously saved work_type_settings.
 * - `parent` aliases to `epic` in the Details card.
 * - `status`, `original_estimate`, `time_tracking` live in dedicated bars/cards outside Details.
 */
const IGNORED_DETAILS_KEYS = new Set(['status', 'original_estimate', 'time_tracking']);

const SYSTEM_KEY_SET = new Set(DETAILS_SYSTEM_FIELDS.map((f) => f.key));

export function normalizeDetailsFieldKey(key: string): string | null {
    const trimmed = key.trim();
    if (!trimmed || IGNORED_DETAILS_KEYS.has(trimmed)) return null;
    if (trimmed === 'parent') return 'epic';
    return trimmed;
}

export function customFieldLayoutKey(field: Pick<CustomFieldDto, 'field_key'>): string {
    return `cf:${field.field_key}`;
}

export interface ProjectIssueLayout {
    /** Admin-pinned fields (shown above the divider, cannot be unpinned by individual users). */
    adminPinned: string[];
    /** Fields configured as "Hide when empty" (shown below the divider when populated). */
    hideWhenEmpty: string[];
}

/**
 * Resolves the project-wide layout for a specific work type from `project.work_type_settings`.
 * Falls back to Jira-inspired defaults when no explicit configuration has been saved yet.
 */
export function resolveProjectIssueLayout(
    workTypeSettings: Record<string, WorkTypeSettingEntry> | null | undefined,
    issueTypeId: number,
    applicableCustomFields: readonly Pick<CustomFieldDto, 'id' | 'field_key' | 'is_required'>[] = [],
): ProjectIssueLayout {
    const entry = workTypeSettings?.[String(issueTypeId)];
    const cfByLegacyId = new Map(applicableCustomFields.map((cf) => [`cf_${cf.id}`, customFieldLayoutKey(cf)]));
    const validCustomKeys = new Set(applicableCustomFields.map((cf) => customFieldLayoutKey(cf)));

    const normalizeAndFilter = (keys: readonly string[] | undefined): string[] => {
        if (!keys) return [];
        const out: string[] = [];
        const seen = new Set<string>();
        for (const raw of keys) {
            const mapped = cfByLegacyId.get(raw) ?? normalizeDetailsFieldKey(raw);
            if (!mapped || seen.has(mapped)) continue;
            if (!SYSTEM_KEY_SET.has(mapped) && !validCustomKeys.has(mapped)) continue;
            seen.add(mapped);
            out.push(mapped);
        }
        return out;
    };

    const hasExplicitConfig =
        entry !== undefined && (Array.isArray(entry.context_fields) || Array.isArray(entry.hidden_fields));

    const adminPinned = hasExplicitConfig
        ? normalizeAndFilter(entry.context_fields)
        : normalizeAndFilter(DEFAULT_CONTEXT_FIELDS);

    const adminPinnedSet = new Set(adminPinned);

    const hideWhenEmpty = hasExplicitConfig
        ? normalizeAndFilter(entry.hidden_fields).filter((k) => !adminPinnedSet.has(k))
        : normalizeAndFilter(DEFAULT_HIDDEN_FIELDS).filter((k) => !adminPinnedSet.has(k));

    const placedSet = new Set([...adminPinned, ...hideWhenEmpty]);

    // Ensure every applicable custom field is reachable:
    // - When no explicit work-type layout exists yet, show custom fields in adminPinned so nothing disappears.
    // - When explicit layout exists, place unconfigured required custom fields in adminPinned and optional ones in hideWhenEmpty.
    for (const cf of applicableCustomFields) {
        const key = customFieldLayoutKey(cf);
        if (placedSet.has(key)) continue;
        placedSet.add(key);
        if (!hasExplicitConfig || cf.is_required) {
            adminPinned.push(key);
        } else {
            hideWhenEmpty.push(key);
        }
    }

    return { adminPinned, hideWhenEmpty };
}

export interface UserIssueLayoutPreference {
    /** Extra fields personally pinned by this user (beyond admin-pinned fields). */
    pinnedFields: string[];
    /** Custom ordering of pinned fields for this user (may include both admin-pinned and user-pinned keys). */
    pinnedOrder: string[];
}

const STORAGE_PREFIX = 'compasify:issue-details-layout:v1';

export function buildUserLayoutStorageKey(
    userId: number | string | null | undefined,
    projectId: number,
    issueTypeId: number,
): string {
    return `${STORAGE_PREFIX}:${userId ?? 'anon'}:${projectId}:${issueTypeId}`;
}

export function loadUserIssueLayout(storageKey: string): UserIssueLayoutPreference {
    if (typeof window === 'undefined' || !window.localStorage) {
        return { pinnedFields: [], pinnedOrder: [] };
    }
    try {
        const raw = window.localStorage.getItem(storageKey);
        if (!raw) return { pinnedFields: [], pinnedOrder: [] };
        const parsed = JSON.parse(raw) as Partial<UserIssueLayoutPreference> | null;
        const pinnedFields = Array.isArray(parsed?.pinnedFields)
            ? parsed.pinnedFields.filter((x): x is string => typeof x === 'string')
            : [];
        const pinnedOrder = Array.isArray(parsed?.pinnedOrder)
            ? parsed.pinnedOrder.filter((x): x is string => typeof x === 'string')
            : [];
        return { pinnedFields, pinnedOrder };
    } catch {
        return { pinnedFields: [], pinnedOrder: [] };
    }
}

export function saveUserIssueLayout(storageKey: string, pref: UserIssueLayoutPreference): void {
    if (typeof window === 'undefined' || !window.localStorage) return;
    try {
        window.localStorage.setItem(storageKey, JSON.stringify(pref));
    } catch {
        // Ignore storage quota / privacy mode errors
    }
}

export interface EffectiveDetailsField {
    key: string;
    pinned: boolean;
    pinnedByAdmin: boolean;
}

export interface EffectiveIssueLayout {
    pinned: EffectiveDetailsField[];
    unpinned: EffectiveDetailsField[];
}

/**
 * Merges project-wide admin layout with per-user personal pins & ordering.
 * Guarantees admin-pinned fields can never be unpinned by personal preferences,
 * while still allowing personal reordering and pinning of extra fields.
 */
export function resolveEffectiveIssueLayout(
    projectLayout: ProjectIssueLayout,
    userPref: UserIssueLayoutPreference,
    availableKeys: readonly string[],
): EffectiveIssueLayout {
    const availableSet = new Set(availableKeys);
    const adminPinned = projectLayout.adminPinned.filter((k) => availableSet.has(k));
    const adminPinnedSet = new Set(adminPinned);

    const userPinned = userPref.pinnedFields.filter((k) => availableSet.has(k) && !adminPinnedSet.has(k));
    const allPinnedSet = new Set([...adminPinned, ...userPinned]);

    const orderedPinnedKeys: string[] = [];
    const seenPinned = new Set<string>();

    // First apply user's custom order for any key that is currently pinned
    for (const k of userPref.pinnedOrder) {
        if (allPinnedSet.has(k) && !seenPinned.has(k)) {
            seenPinned.add(k);
            orderedPinnedKeys.push(k);
        }
    }
    // Append remaining admin-pinned fields in project order
    for (const k of adminPinned) {
        if (!seenPinned.has(k)) {
            seenPinned.add(k);
            orderedPinnedKeys.push(k);
        }
    }
    // Append remaining user-pinned fields
    for (const k of userPinned) {
        if (!seenPinned.has(k)) {
            seenPinned.add(k);
            orderedPinnedKeys.push(k);
        }
    }

    const pinned: EffectiveDetailsField[] = orderedPinnedKeys.map((key) => ({
        key,
        pinned: true,
        pinnedByAdmin: adminPinnedSet.has(key),
    }));

    const unpinnedKeys: string[] = [];
    const seenUnpinned = new Set<string>();
    for (const k of projectLayout.hideWhenEmpty) {
        if (availableSet.has(k) && !allPinnedSet.has(k) && !seenUnpinned.has(k)) {
            seenUnpinned.add(k);
            unpinnedKeys.push(k);
        }
    }
    const unpinned: EffectiveDetailsField[] = unpinnedKeys.map((key) => ({
        key,
        pinned: false,
        pinnedByAdmin: false,
    }));

    return { pinned, unpinned };
}

/**
 * Checks whether a YYYY-MM-DD due date is strictly before today (local date)
 * and the issue is not in a `done` status category.
 */
export function isIssueDueDateOverdue(
    dueDate: string | null | undefined,
    statusCategory: string | null | undefined,
    now: Date = new Date(),
): boolean {
    if (!dueDate || statusCategory === 'done') return false;
    const match = /^(\d{4})-(\d{2})-(\d{2})/.exec(dueDate.trim());
    if (!match) return false;
    const year = Number(match[1]);
    const month = Number(match[2]) - 1;
    const day = Number(match[3]);
    const dueLocal = new Date(year, month, day);
    const todayLocal = new Date(now.getFullYear(), now.getMonth(), now.getDate());
    return dueLocal.getTime() < todayLocal.getTime();
}

export type SidebarCardId = 'details' | 'time_tracking' | 'development' | 'automation' | 'confluence' | 'linked_docs';

export const DEFAULT_SIDEBAR_CARD_ORDER: readonly SidebarCardId[] = [
    'details',
    'development',
    'automation',
    'time_tracking',
    'linked_docs',
    'confluence',
];

const SIDEBAR_CARD_SET = new Set<string>(DEFAULT_SIDEBAR_CARD_ORDER);
const SIDEBAR_CARDS_STORAGE_PREFIX = 'compasify:issue-sidebar-cards:v1';

export function buildSidebarCardsStorageKey(userId: number | string | null | undefined, projectId: number): string {
    return `${SIDEBAR_CARDS_STORAGE_PREFIX}:${userId ?? 'anon'}:${projectId}`;
}

export function normalizeSidebarCardOrder(raw: readonly string[] | null | undefined): SidebarCardId[] {
    const out: SidebarCardId[] = [];
    const seen = new Set<string>();
    for (const item of raw ?? []) {
        if (SIDEBAR_CARD_SET.has(item) && !seen.has(item)) {
            seen.add(item);
            out.push(item as SidebarCardId);
        }
    }
    for (const def of DEFAULT_SIDEBAR_CARD_ORDER) {
        if (!seen.has(def)) {
            seen.add(def);
            out.push(def);
        }
    }
    return out;
}

export function loadSidebarCardOrder(storageKey: string): SidebarCardId[] {
    if (typeof window === 'undefined' || !window.localStorage) {
        return [...DEFAULT_SIDEBAR_CARD_ORDER];
    }
    try {
        const raw = window.localStorage.getItem(storageKey);
        if (!raw) return [...DEFAULT_SIDEBAR_CARD_ORDER];
        const parsed = JSON.parse(raw);
        return Array.isArray(parsed)
            ? normalizeSidebarCardOrder(parsed.filter((x): x is string => typeof x === 'string'))
            : [...DEFAULT_SIDEBAR_CARD_ORDER];
    } catch {
        return [...DEFAULT_SIDEBAR_CARD_ORDER];
    }
}

export function saveSidebarCardOrder(storageKey: string, order: readonly SidebarCardId[]): void {
    if (typeof window === 'undefined' || !window.localStorage) return;
    try {
        window.localStorage.setItem(storageKey, JSON.stringify(order));
    } catch {
        // Ignore storage quota / privacy mode errors
    }
}
