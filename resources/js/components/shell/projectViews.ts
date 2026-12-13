import type { LucideIcon } from 'lucide-react';
import {
    Archive,
    BarChart3,
    CalendarDays,
    ClipboardList,
    Columns3,
    FileText,
    GitBranch,
    LayoutDashboard,
    Link2,
    List,
    ListTodo,
    Package,
    Paperclip,
    Rocket,
    Tag,
    Target,
    UsersRound,
} from 'lucide-react';
import type { CSSProperties } from 'react';
import type { TranslationKey } from '@/i18n';
import type { Project, ProjectViewConfig } from '@/types/org';

export type ProjectViewKey =
    | 'summary'
    | 'backlog'
    | 'board'
    | 'issues'
    | 'calendar'
    | 'timeline'
    | 'capacity'
    | 'goals'
    | 'forms'
    | 'releases'
    | 'components'
    | 'reports'
    | 'docs'
    | 'memory'
    | 'deployments'
    | 'archived'
    | 'attachments'
    | 'development'
    | 'shortcuts';

export interface ProjectViewDefinition {
    key: ProjectViewKey;
    defaultLabelKey: TranslationKey;
    icon: LucideIcon;
    href: (projectId: number) => string;
}

export interface ResolvedProjectTab {
    key: ProjectViewKey;
    label: string;
    defaultLabel: string;
    icon: LucideIcon;
    href: string;
}

export const ALL_PROJECT_VIEWS: readonly ProjectViewDefinition[] = [
    {
        key: 'summary',
        defaultLabelKey: 'projects.views.summary',
        icon: LayoutDashboard,
        href: (id) => `/projects/${id}/summary`,
    },
    {
        key: 'backlog',
        defaultLabelKey: 'projects.views.backlog',
        icon: ListTodo,
        href: (id) => `/projects/${id}/backlog`,
    },
    { key: 'board', defaultLabelKey: 'projects.views.board', icon: Columns3, href: (id) => `/projects/${id}/board` },
    { key: 'issues', defaultLabelKey: 'projects.views.issues', icon: List, href: (id) => `/projects/${id}/issues` },
    {
        key: 'calendar',
        defaultLabelKey: 'projects.views.calendar',
        icon: CalendarDays,
        href: (id) => `/projects/${id}/calendar`,
    },
    {
        key: 'timeline',
        defaultLabelKey: 'projects.views.timeline',
        icon: GitBranch,
        href: (id) => `/projects/${id}/timeline`,
    },
    {
        key: 'capacity',
        defaultLabelKey: 'projects.views.capacity',
        icon: UsersRound,
        href: (id) => `/projects/${id}/capacity`,
    },
    { key: 'goals', defaultLabelKey: 'projects.views.goals', icon: Target, href: (id) => `/projects/${id}/goals` },
    {
        key: 'forms',
        defaultLabelKey: 'projects.views.forms',
        icon: ClipboardList,
        href: (id) => `/projects/${id}/forms`,
    },
    {
        key: 'releases',
        defaultLabelKey: 'projects.views.releases',
        icon: Tag,
        href: (id) => `/projects/${id}/releases`,
    },
    {
        key: 'components',
        defaultLabelKey: 'projects.views.components',
        icon: Package,
        href: (id) => `/projects/${id}/components`,
    },
    {
        key: 'reports',
        defaultLabelKey: 'projects.views.reports',
        icon: BarChart3,
        href: (id) => `/projects/${id}/reports`,
    },
    { key: 'docs', defaultLabelKey: 'projects.views.docs', icon: FileText, href: (id) => `/projects/${id}/docs` },
    {
        key: 'memory',
        defaultLabelKey: 'projects.views.memory',
        icon: ClipboardList,
        href: (id) => `/projects/${id}/memory`,
    },
    {
        key: 'deployments',
        defaultLabelKey: 'projects.views.deployments',
        icon: Rocket,
        href: (id) => `/projects/${id}/deployments`,
    },
    {
        key: 'archived',
        defaultLabelKey: 'projects.views.archived',
        icon: Archive,
        href: (id) => `/projects/${id}/archived`,
    },
    {
        key: 'attachments',
        defaultLabelKey: 'projects.views.attachments',
        icon: Paperclip,
        href: (id) => `/projects/${id}/attachments`,
    },
    {
        key: 'development',
        defaultLabelKey: 'projects.views.development',
        icon: GitBranch,
        href: (id) => `/projects/${id}/development`,
    },
    {
        key: 'shortcuts',
        defaultLabelKey: 'projects.views.shortcuts',
        icon: Link2,
        href: (id) => `/projects/${id}/shortcuts`,
    },
] as const;

const VIEW_BY_KEY = new Map<ProjectViewKey, ProjectViewDefinition>(ALL_PROJECT_VIEWS.map((v) => [v.key, v]));

export const ALWAYS_ON_DEFAULT_VIEWS: readonly ProjectViewKey[] = ['docs', 'memory', 'deployments'];

export function isValidProjectViewKey(key: string): key is ProjectViewKey {
    return VIEW_BY_KEY.has(key as ProjectViewKey);
}

export function resolveProjectTabs(
    project: Project,
    t: (key: TranslationKey, params?: Record<string, string | number>) => string,
): ResolvedProjectTab[] {
    const rawEnabled = Array.isArray(project.enabled_views)
        ? project.enabled_views.filter((k): k is ProjectViewKey => isValidProjectViewKey(k))
        : [];

    const baseKeys: ProjectViewKey[] =
        rawEnabled.length > 0
            ? [...rawEnabled]
            : project.template === 'scrum'
              ? ['backlog', 'board', 'issues', 'releases', 'components', 'reports']
              : ['board', 'issues', 'releases', 'components', 'reports'];

    const hiddenSet = new Set(project.view_config?.hidden_views ?? []);
    const visibleSet = new Set<ProjectViewKey>(baseKeys);
    const orderedKeys: ProjectViewKey[] = [];

    for (const k of baseKeys) {
        if (!orderedKeys.includes(k)) {
            orderedKeys.push(k);
        }
    }

    for (const extra of ALWAYS_ON_DEFAULT_VIEWS) {
        if (!visibleSet.has(extra) && !hiddenSet.has(extra)) {
            visibleSet.add(extra);
            orderedKeys.push(extra);
        }
    }

    const tabOrder = (project.view_config?.tab_order ?? []).filter((k): k is ProjectViewKey =>
        isValidProjectViewKey(k),
    );
    if (tabOrder.length > 0) {
        const orderIndex = new Map<ProjectViewKey, number>(tabOrder.map((k, idx) => [k, idx]));
        orderedKeys.sort((a, b) => {
            const ia = orderIndex.get(a);
            const ib = orderIndex.get(b);
            if (ia !== undefined && ib !== undefined) return ia - ib;
            if (ia !== undefined) return -1;
            if (ib !== undefined) return 1;
            return 0;
        });
    }

    const customLabels = project.view_config?.labels ?? {};
    return orderedKeys.map((key) => {
        const def = VIEW_BY_KEY.get(key)!;
        const defaultLabel = t(def.defaultLabelKey);
        const custom = customLabels[key]?.trim();
        return {
            key,
            label: custom && custom.length > 0 ? custom : defaultLabel,
            defaultLabel,
            icon: def.icon,
            href: def.href(project.id),
        };
    });
}

export function buildMaterializedViewsPayload(
    nextVisibleKeys: string[],
    currentConfig?: ProjectViewConfig,
): {
    enabled_views: string[];
    view_config: ProjectViewConfig;
} {
    const deduped = Array.from(new Set(nextVisibleKeys.filter(isValidProjectViewKey)));
    return {
        enabled_views: deduped,
        view_config: {
            ...currentConfig,
            tab_order: deduped,
            hidden_views: ALWAYS_ON_DEFAULT_VIEWS.filter((k) => !deduped.includes(k)),
        },
    };
}

export type ProjectBackgroundPresetKey = 'ocean' | 'emerald' | 'sunset' | 'violet' | 'slate' | 'graphite' | 'grid';

export interface ProjectBackgroundPreset {
    key: ProjectBackgroundPresetKey;
    labelKey: TranslationKey;
    swatch: string;
    style: CSSProperties;
}

export const PROJECT_BACKGROUND_PRESETS: readonly ProjectBackgroundPreset[] = [
    {
        key: 'ocean',
        labelKey: 'projects.background.presets.ocean',
        swatch: 'linear-gradient(135deg, #0ea5e9 0%, #2563eb 100%)',
        style: {
            backgroundImage:
                'radial-gradient(ellipse at top right, rgba(14, 165, 233, 0.14), transparent 55%), linear-gradient(180deg, rgba(37, 99, 235, 0.06) 0%, transparent 220px)',
        },
    },
    {
        key: 'emerald',
        labelKey: 'projects.background.presets.emerald',
        swatch: 'linear-gradient(135deg, #10b981 0%, #059669 100%)',
        style: {
            backgroundImage:
                'radial-gradient(ellipse at top right, rgba(16, 185, 129, 0.14), transparent 55%), linear-gradient(180deg, rgba(5, 150, 105, 0.06) 0%, transparent 220px)',
        },
    },
    {
        key: 'sunset',
        labelKey: 'projects.background.presets.sunset',
        swatch: 'linear-gradient(135deg, #f97316 0%, #e11d48 100%)',
        style: {
            backgroundImage:
                'radial-gradient(ellipse at top right, rgba(249, 115, 22, 0.14), transparent 55%), linear-gradient(180deg, rgba(225, 29, 72, 0.05) 0%, transparent 220px)',
        },
    },
    {
        key: 'violet',
        labelKey: 'projects.background.presets.violet',
        swatch: 'linear-gradient(135deg, #8b5cf6 0%, #6366f1 100%)',
        style: {
            backgroundImage:
                'radial-gradient(ellipse at top right, rgba(139, 92, 246, 0.14), transparent 55%), linear-gradient(180deg, rgba(99, 102, 241, 0.06) 0%, transparent 220px)',
        },
    },
    {
        key: 'slate',
        labelKey: 'projects.background.presets.slate',
        swatch: 'linear-gradient(135deg, #64748b 0%, #334155 100%)',
        style: {
            backgroundImage: 'linear-gradient(180deg, rgba(100, 116, 139, 0.09) 0%, transparent 220px)',
        },
    },
    {
        key: 'graphite',
        labelKey: 'projects.background.presets.graphite',
        swatch: 'linear-gradient(135deg, #3f3f46 0%, #18181b 100%)',
        style: {
            backgroundImage: 'linear-gradient(180deg, rgba(63, 63, 70, 0.10) 0%, transparent 220px)',
        },
    },
    {
        key: 'grid',
        labelKey: 'projects.background.presets.grid',
        swatch: 'radial-gradient(circle, #64748b 1px, transparent 1px)',
        style: {
            backgroundImage: 'radial-gradient(rgba(100, 116, 139, 0.18) 1px, transparent 1px)',
            backgroundSize: '20px 20px',
        },
    },
] as const;

export function isValidHexColor(value: string): boolean {
    return /^#(?:[0-9a-fA-F]{3}|[0-9a-fA-F]{6})$/.test(value.trim());
}

export function getProjectBackdropStyle(background?: string | null): CSSProperties | undefined {
    if (!background) return undefined;
    const trimmed = background.trim();
    if (!trimmed) return undefined;
    const preset = PROJECT_BACKGROUND_PRESETS.find((p) => p.key === trimmed.toLowerCase());
    if (preset) return preset.style;
    if (isValidHexColor(trimmed)) {
        return {
            backgroundImage: `linear-gradient(180deg, color-mix(in srgb, ${trimmed} 14%, transparent) 0%, transparent 220px)`,
        };
    }
    return undefined;
}
