import type { LucideIcon } from 'lucide-react';
import {
    Activity,
    Archive,
    BarChart3,
    CalendarDays,
    ChartGantt,
    ClipboardList,
    Columns3,
    DollarSign,
    GitBranch,
    Inbox,
    LayoutDashboard,
    Lightbulb,
    Link2,
    List,
    ListTodo,
    Package,
    Paperclip,
    PenTool,
    Rocket,
    ShieldCheck,
    Tag,
    Target,
    UsersRound,
    FolderKanban,
} from 'lucide-react';
import type { CSSProperties } from 'react';
import type { TranslationKey } from '@/i18n';
import type { Project, ProjectViewConfig } from '@/types/org';
import { DocsLineIcon } from '@/components/icons/DocsIcons';

export type ProjectViewKey =
    | 'summary'
    | 'inbox'
    | 'backlog'
    | 'board'
    | 'issues'
    | 'calendar'
    | 'timeline'
    | 'plans'
    | 'capacity'
    | 'discovery'
    | 'health'
    | 'financials'
    | 'governance'
    | 'whiteboard'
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
        key: 'inbox',
        defaultLabelKey: 'projects.views.inbox',
        icon: Inbox,
        href: (id) => `/projects/${id}/inbox`,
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
        icon: ChartGantt,
        href: (id) => `/projects/${id}/timeline`,
    },
    {
        key: 'plans',
        defaultLabelKey: 'planning.portfolio',
        icon: FolderKanban,
        href: (id) => `/projects/${id}/plans`,
    },
    {
        key: 'capacity',
        defaultLabelKey: 'projects.views.capacity',
        icon: UsersRound,
        href: (id) => `/projects/${id}/capacity`,
    },
    {
        key: 'discovery',
        defaultLabelKey: 'projects.views.discovery',
        icon: Lightbulb,
        href: (id) => `/projects/${id}/discovery`,
    },
    {
        key: 'health',
        defaultLabelKey: 'projects.views.health',
        icon: Activity,
        href: (id) => `/projects/${id}/health`,
    },
    {
        key: 'financials',
        defaultLabelKey: 'projects.views.financials',
        icon: DollarSign,
        href: (id) => `/projects/${id}/financials`,
    },
    {
        key: 'governance',
        defaultLabelKey: 'projects.views.governance',
        icon: ShieldCheck,
        href: (id) => `/projects/${id}/governance`,
    },
    {
        key: 'whiteboard',
        defaultLabelKey: 'projects.views.whiteboard',
        icon: PenTool,
        href: (id) => `/projects/${id}/whiteboards`,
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
    { key: 'docs', defaultLabelKey: 'projects.views.docs', icon: DocsLineIcon, href: (id) => `/projects/${id}/docs` },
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

export const ALWAYS_ON_DEFAULT_VIEWS: readonly ProjectViewKey[] = ['summary', 'docs', 'memory', 'deployments'];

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
              ? ['summary', 'backlog', 'board', 'issues', 'releases', 'components', 'reports']
              : ['summary', 'board', 'issues', 'releases', 'components', 'reports'];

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
            if (extra === 'summary') {
                orderedKeys.unshift(extra);
            } else {
                orderedKeys.push(extra);
            }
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
            if (a === 'summary' && ia === undefined) return -1;
            if (b === 'summary' && ib === undefined) return 1;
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

export type ProjectBackgroundPresetKey =
    | 'ocean'
    | 'aqua'
    | 'emerald'
    | 'sunset'
    | 'violet'
    | 'slate'
    | 'graphite'
    | 'grid';

export interface ProjectBackgroundPreset {
    key: ProjectBackgroundPresetKey;
    labelKey: TranslationKey;
    swatch: string;
    style: CSSProperties;
}

export interface ProjectBackgroundPhoto {
    id: string;
    label: string;
    tags: string;
    thumb: string;
    full: string;
    fallbackBg: string;
}

export interface ProjectBackgroundSolidColor {
    hex: string;
    label: string;
}

export const PROJECT_BACKGROUND_PHOTOS: readonly ProjectBackgroundPhoto[] = [
    {
        id: 'skyline',
        label: 'Blue city skyline',
        tags: 'city skyline night blue buildings urban',
        thumb: 'https://images.unsplash.com/photo-1477959858617-67f85cf4f1df?auto=format&fit=crop&w=320&q=70',
        full: 'https://images.unsplash.com/photo-1477959858617-67f85cf4f1df?auto=format&fit=crop&w=1920&q=80',
        fallbackBg: 'linear-gradient(135deg, #0b2a5b 0%, #1d4ed8 100%)',
    },
    {
        id: 'dusk',
        label: 'Horizon dusk',
        tags: 'dusk night horizon orange dark evening',
        thumb: 'https://images.unsplash.com/photo-1495616811223-4d98c6e9c869?auto=format&fit=crop&w=320&q=70',
        full: 'https://images.unsplash.com/photo-1495616811223-4d98c6e9c869?auto=format&fit=crop&w=1920&q=80',
        fallbackBg: 'linear-gradient(135deg, #1f2937 0%, #9a3412 100%)',
    },
    {
        id: 'golden-city',
        label: 'Golden sunset',
        tags: 'sunset golden orange city warm sky',
        thumb: 'https://images.unsplash.com/photo-1506744038136-46273834b3fb?auto=format&fit=crop&w=320&q=70',
        full: 'https://images.unsplash.com/photo-1506744038136-46273834b3fb?auto=format&fit=crop&w=1920&q=80',
        fallbackBg: 'linear-gradient(135deg, #d97706 0%, #7c2d12 100%)',
    },
    {
        id: 'bokeh',
        label: 'Night lights',
        tags: 'bokeh abstract dark red neon lights night',
        thumb: 'https://images.unsplash.com/photo-1519681393784-d120267933ba?auto=format&fit=crop&w=320&q=70',
        full: 'https://images.unsplash.com/photo-1519681393784-d120267933ba?auto=format&fit=crop&w=1920&q=80',
        fallbackBg: 'linear-gradient(135deg, #18181b 0%, #7f1d1d 100%)',
    },
    {
        id: 'twilight',
        label: 'Lavender twilight',
        tags: 'twilight purple city tower evening',
        thumb: 'https://images.unsplash.com/photo-1507525428034-b723cf961d3e?auto=format&fit=crop&w=320&q=70',
        full: 'https://images.unsplash.com/photo-1507525428034-b723cf961d3e?auto=format&fit=crop&w=1920&q=80',
        fallbackBg: 'linear-gradient(135deg, #6d28d9 0%, #1e1b4b 100%)',
    },
    {
        id: 'desert',
        label: 'Desert dunes',
        tags: 'desert sand dunes trees warm landscape minimal',
        thumb: 'https://images.unsplash.com/photo-1509316975850-ff9c5deb0cd9?auto=format&fit=crop&w=320&q=70',
        full: 'https://images.unsplash.com/photo-1509316975850-ff9c5deb0cd9?auto=format&fit=crop&w=1920&q=80',
        fallbackBg: 'linear-gradient(135deg, #a8a29e 0%, #57534e 100%)',
    },
    {
        id: 'eclipse',
        label: 'Cosmos',
        tags: 'space moon eclipse galaxy dark stars astronomy',
        thumb: 'https://images.unsplash.com/photo-1462331940025-496dfbfc7564?auto=format&fit=crop&w=320&q=70',
        full: 'https://images.unsplash.com/photo-1462331940025-496dfbfc7564?auto=format&fit=crop&w=1920&q=80',
        fallbackBg: 'linear-gradient(135deg, #09090b 0%, #7c2d12 100%)',
    },
    {
        id: 'clouds',
        label: 'Above the clouds',
        tags: 'clouds sky blue aerial flight calm',
        thumb: 'https://images.unsplash.com/photo-1501785888041-af3ef285b470?auto=format&fit=crop&w=320&q=70',
        full: 'https://images.unsplash.com/photo-1501785888041-af3ef285b470?auto=format&fit=crop&w=1920&q=80',
        fallbackBg: 'linear-gradient(135deg, #0369a1 0%, #0c4a6e 100%)',
    },
    {
        id: 'peaks',
        label: 'Alpine peaks',
        tags: 'mountains snow peaks nature alpine winter',
        thumb: 'https://images.unsplash.com/photo-1464822759023-fed622ff2c3b?auto=format&fit=crop&w=320&q=70',
        full: 'https://images.unsplash.com/photo-1464822759023-fed622ff2c3b?auto=format&fit=crop&w=1920&q=80',
        fallbackBg: 'linear-gradient(135deg, #334155 0%, #0f172a 100%)',
    },
    {
        id: 'forest',
        label: 'Misty forest',
        tags: 'forest trees mist green pine nature',
        thumb: 'https://images.unsplash.com/photo-1441974231531-c6227db76b6e?auto=format&fit=crop&w=320&q=70',
        full: 'https://images.unsplash.com/photo-1441974231531-c6227db76b6e?auto=format&fit=crop&w=1920&q=80',
        fallbackBg: 'linear-gradient(135deg, #14532d 0%, #052e16 100%)',
    },
    {
        id: 'aurora',
        label: 'Northern aurora',
        tags: 'aurora northern lights night green sky stars',
        thumb: 'https://images.unsplash.com/photo-1531366936337-7c912a4589a7?auto=format&fit=crop&w=320&q=70',
        full: 'https://images.unsplash.com/photo-1531366936337-7c912a4589a7?auto=format&fit=crop&w=1920&q=80',
        fallbackBg: 'linear-gradient(135deg, #065f46 0%, #1e1b4b 100%)',
    },
    {
        id: 'waves',
        label: 'Ocean waves',
        tags: 'ocean sea waves blue water coast beach',
        thumb: 'https://images.unsplash.com/photo-1505118380757-91f5f5632de0?auto=format&fit=crop&w=320&q=70',
        full: 'https://images.unsplash.com/photo-1505118380757-91f5f5632de0?auto=format&fit=crop&w=1920&q=80',
        fallbackBg: 'linear-gradient(135deg, #0284c7 0%, #0f172a 100%)',
    },
    {
        id: 'canyon',
        label: 'Canyon glow',
        tags: 'canyon desert red rock warm sunset',
        thumb: 'https://images.unsplash.com/photo-1474044159687-1ee9f3a51722?auto=format&fit=crop&w=320&q=70',
        full: 'https://images.unsplash.com/photo-1474044159687-1ee9f3a51722?auto=format&fit=crop&w=1920&q=80',
        fallbackBg: 'linear-gradient(135deg, #c2410c 0%, #431407 100%)',
    },
    {
        id: 'lake',
        label: 'Serene lake',
        tags: 'lake reflection water calm mountain blue',
        thumb: 'https://images.unsplash.com/photo-1439066615861-d1af74d74000?auto=format&fit=crop&w=320&q=70',
        full: 'https://images.unsplash.com/photo-1439066615861-d1af74d74000?auto=format&fit=crop&w=1920&q=80',
        fallbackBg: 'linear-gradient(135deg, #0ea5e9 0%, #1e3a8a 100%)',
    },
    {
        id: 'minimal-arch',
        label: 'Minimal architecture',
        tags: 'minimal architecture white modern clean geometric',
        thumb: 'https://images.unsplash.com/photo-1486406146926-c627a92ad1ab?auto=format&fit=crop&w=320&q=70',
        full: 'https://images.unsplash.com/photo-1486406146926-c627a92ad1ab?auto=format&fit=crop&w=1920&q=80',
        fallbackBg: 'linear-gradient(135deg, #cbd5e1 0%, #475569 100%)',
    },
    {
        id: 'pastel-sky',
        label: 'Pastel horizon',
        tags: 'pastel pink blue soft sky clouds calm',
        thumb: 'https://images.unsplash.com/photo-1513002749550-c59d786b8e6c?auto=format&fit=crop&w=320&q=70',
        full: 'https://images.unsplash.com/photo-1513002749550-c59d786b8e6c?auto=format&fit=crop&w=1920&q=80',
        fallbackBg: 'linear-gradient(135deg, #fbcfe8 0%, #93c5fd 100%)',
    },
] as const;

export const PROJECT_BACKGROUND_SOLID_COLORS: readonly ProjectBackgroundSolidColor[] = [
    { hex: '#F1F2F4', label: 'Neutral' },
    { hex: '#F3F0FF', label: 'Lavender' },
    { hex: '#E9F2FF', label: 'Sky' },
    { hex: '#E7F9FF', label: 'Ice' },
    { hex: '#DCFFF1', label: 'Mint' },
    { hex: '#FFECF0', label: 'Blush' },
] as const;

export const PROJECT_BACKGROUND_PRESETS: readonly ProjectBackgroundPreset[] = [
    {
        key: 'slate',
        labelKey: 'projects.background.presets.slate',
        swatch: 'linear-gradient(135deg, #e2e8f0 0%, #94a3b8 100%)',
        style: {
            backgroundImage: 'linear-gradient(135deg, rgba(226, 232, 240, 0.55) 0%, rgba(148, 163, 184, 0.25) 100%)',
        },
    },
    {
        key: 'violet',
        labelKey: 'projects.background.presets.violet',
        swatch: 'linear-gradient(135deg, #e9d5ff 0%, #a5b4fc 100%)',
        style: {
            backgroundImage: 'linear-gradient(135deg, rgba(233, 213, 255, 0.5) 0%, rgba(165, 180, 252, 0.35) 100%)',
        },
    },
    {
        key: 'ocean',
        labelKey: 'projects.background.presets.ocean',
        swatch: 'linear-gradient(135deg, #bfdbfe 0%, #60a5fa 100%)',
        style: {
            backgroundImage: 'linear-gradient(135deg, rgba(191, 219, 254, 0.55) 0%, rgba(96, 165, 250, 0.32) 100%)',
        },
    },
    {
        key: 'aqua',
        labelKey: 'projects.background.presets.aqua',
        swatch: 'linear-gradient(135deg, #bae6fd 0%, #38bdf8 100%)',
        style: {
            backgroundImage: 'linear-gradient(135deg, rgba(186, 230, 253, 0.55) 0%, rgba(56, 189, 248, 0.3) 100%)',
        },
    },
    {
        key: 'emerald',
        labelKey: 'projects.background.presets.emerald',
        swatch: 'linear-gradient(135deg, #bbf7d0 0%, #34d399 100%)',
        style: {
            backgroundImage: 'linear-gradient(135deg, rgba(187, 247, 208, 0.5) 0%, rgba(52, 211, 153, 0.3) 100%)',
        },
    },
    {
        key: 'sunset',
        labelKey: 'projects.background.presets.sunset',
        swatch: 'linear-gradient(135deg, #fecdd3 0%, #fb7185 100%)',
        style: {
            backgroundImage: 'linear-gradient(135deg, rgba(254, 205, 211, 0.52) 0%, rgba(251, 113, 133, 0.3) 100%)',
        },
    },
    {
        key: 'graphite',
        labelKey: 'projects.background.presets.graphite',
        swatch: 'linear-gradient(135deg, #3f3f46 0%, #18181b 100%)',
        style: {
            backgroundImage: 'linear-gradient(180deg, rgba(63, 63, 70, 0.14) 0%, transparent 220px)',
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

export const PROJECT_BACKGROUND_GRADIENTS: readonly ProjectBackgroundPreset[] = PROJECT_BACKGROUND_PRESETS.slice(0, 6);

export function isValidHexColor(value: string): boolean {
    return /^#(?:[0-9a-fA-F]{3}|[0-9a-fA-F]{6})$/.test(value.trim());
}

export function isProjectImageBackground(background?: string | null): boolean {
    if (!background) return false;
    const lower = background.trim().toLowerCase();
    return lower.startsWith('photo:') || lower.startsWith('custom:');
}

export function getProjectBackdropStyle(background?: string | null, projectId?: number): CSSProperties | undefined {
    if (!background) return undefined;
    const trimmed = background.trim();
    if (!trimmed) return undefined;
    const lower = trimmed.toLowerCase();

    if (lower.startsWith('photo:')) {
        const photoId = lower.slice('photo:'.length);
        const photo = PROJECT_BACKGROUND_PHOTOS.find((p) => p.id === photoId);
        if (photo) {
            return {
                backgroundImage: `linear-gradient(180deg, color-mix(in srgb, var(--bg-canvas) 38%, transparent) 0%, color-mix(in srgb, var(--bg-canvas) 14%, transparent) 130px, transparent 260px), url("${photo.full}")`,
                backgroundSize: 'cover',
                backgroundPosition: 'center',
            };
        }
    }

    if (lower.startsWith('custom:') && projectId) {
        const filename = trimmed.slice('custom:'.length);
        if (filename) {
            return {
                backgroundImage: `linear-gradient(180deg, color-mix(in srgb, var(--bg-canvas) 38%, transparent) 0%, color-mix(in srgb, var(--bg-canvas) 14%, transparent) 130px, transparent 260px), url("/projects/${projectId}/background?v=${encodeURIComponent(filename)}")`,
                backgroundSize: 'cover',
                backgroundPosition: 'center',
            };
        }
    }

    const preset = PROJECT_BACKGROUND_PRESETS.find((p) => p.key === lower);
    if (preset) return preset.style;

    if (isValidHexColor(trimmed)) {
        return {
            backgroundColor: `color-mix(in srgb, ${trimmed} 72%, var(--bg-canvas))`,
        };
    }

    return undefined;
}
