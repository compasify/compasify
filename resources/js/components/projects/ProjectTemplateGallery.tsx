import { Link, router } from '@inertiajs/react';
import {
    Briefcase,
    Check,
    Columns3,
    Cpu,
    FolderKanban,
    Globe,
    Layers,
    Lock,
    Megaphone,
    Palette,
    Search,
    Shield,
    Sparkles,
    Trash2,
    Users,
    Workflow,
    Zap,
} from 'lucide-react';
import { useMemo, useState } from 'react';
import { IssueTypeIcon, StatusBadge } from '@/components/icons/JiraIcons';
import {
    AlertDialog,
    AlertDialogAction,
    AlertDialogCancel,
    AlertDialogContent,
    AlertDialogDescription,
    AlertDialogFooter,
    AlertDialogHeader,
    AlertDialogTitle,
} from '@/components/ui/alert-dialog';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Checkbox } from '@/components/ui/checkbox';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Textarea } from '@/components/ui/textarea';
import { type TranslationKey, useTranslation } from '@/i18n';
import type { ProjectTemplate, UserSummary } from '@/types/auth';
import type {
    BlueprintCategory,
    NotificationSchemeDto,
    PermissionSchemeDto,
    ProjectAccessLevel,
    ProjectCategory,
    ProjectTemplateBlueprintDto,
} from '@/types/org';

const PROJECT_COLORS = ['#0C66E4', '#1F845A', '#6554C0', '#E56910', '#C9372C', '#008DA6'];

type FilterCategory = 'all' | BlueprintCategory | 'blank';

function CategoryGlyph({ category, icon }: { category: BlueprintCategory; icon?: string }) {
    if (icon === 'bug' || icon === 'cpu' || category === 'it_ops') {
        return <Cpu className="h-4 w-4" />;
    }
    if (category === 'product_design') return <Palette className="h-4 w-4" />;
    if (category === 'marketing_hr') return <Megaphone className="h-4 w-4" />;
    if (category === 'work_management') return <Briefcase className="h-4 w-4" />;
    if (category === 'custom') return <Layers className="h-4 w-4" />;
    return <FolderKanban className="h-4 w-4" />;
}

export function ProjectTemplateGallery({
    blueprints,
    mode = 'standalone',
    submitUrl = '/projects',
    users = [],
    schemes = [],
    categories = [],
    notificationSchemes = [],
    canDeleteCustomTemplate = false,
    cancelHref = '/projects',
    onSkip,
    errors = {},
}: {
    blueprints: ProjectTemplateBlueprintDto[];
    mode?: 'standalone' | 'wizard';
    submitUrl?: string;
    users?: UserSummary[];
    schemes?: PermissionSchemeDto[];
    categories?: ProjectCategory[];
    notificationSchemes?: NotificationSchemeDto[];
    canDeleteCustomTemplate?: boolean;
    cancelHref?: string;
    onSkip?: () => void;
    errors?: Record<string, string>;
}) {
    const { t } = useTranslation();

    const [activeCategory, setActiveCategory] = useState<FilterCategory>('all');
    const [searchQuery, setSearchQuery] = useState('');
    const [selectedKey, setSelectedKey] = useState<string>(() => blueprints[0]?.key ?? 'software_scrum');

    const selected = useMemo(
        () => blueprints.find((b) => b.key === selectedKey) ?? blueprints[0] ?? null,
        [blueprints, selectedKey],
    );

    const defaultScheme = schemes.find((s) => s.is_default) ?? schemes[0];
    const defaultNotifScheme = notificationSchemes.find((s) => s.is_default) ?? notificationSchemes[0];

    const [name, setName] = useState('');
    const [key, setKey] = useState('');
    const [keyTouched, setKeyTouched] = useState(false);
    const [description, setDescription] = useState('');
    const [avatarColor, setAvatarColor] = useState(selected?.color || PROJECT_COLORS[0]);
    const [accessLevel, setAccessLevel] = useState<ProjectAccessLevel>('open');
    const [seedSampleData, setSeedSampleData] = useState<boolean>(mode === 'wizard');
    const [blankBaseTemplate, setBlankBaseTemplate] = useState<ProjectTemplate>('kanban');
    const [leadId, setLeadId] = useState<string>(users[0]?.id ? String(users[0].id) : '');
    const [permissionSchemeId, setPermissionSchemeId] = useState<string>(defaultScheme ? String(defaultScheme.id) : '');
    const [categoryId, setCategoryId] = useState<string>('none');
    const [notificationSchemeId, setNotificationSchemeId] = useState<string>(
        defaultNotifScheme ? String(defaultNotifScheme.id) : 'none',
    );
    const [submitting, setSubmitting] = useState(false);
    const [deleteTarget, setDeleteTarget] = useState<ProjectTemplateBlueprintDto | null>(null);

    const resolveName = (bp: ProjectTemplateBlueprintDto) => {
        if (!bp.is_custom && bp.name_key) {
            const candidate = bp.name_key.includes('.') ? bp.name_key : `templates.builtInNames.${bp.name_key}`;
            const translated = t(candidate as TranslationKey);
            if (translated !== candidate) return translated;
        }
        const byKey = `templates.builtInNames.${bp.key}`;
        const byKeyTranslated = t(byKey as TranslationKey);
        if (!bp.is_custom && byKeyTranslated !== byKey) return byKeyTranslated;
        return bp.display_name;
    };

    const resolveDesc = (bp: ProjectTemplateBlueprintDto) => {
        if (!bp.is_custom && bp.description_key) {
            const candidate = bp.description_key.includes('.')
                ? bp.description_key
                : `templates.builtInDescriptions.${bp.description_key}`;
            const translated = t(candidate as TranslationKey);
            if (translated !== candidate) return translated;
        }
        const byKey = `templates.builtInDescriptions.${bp.key}`;
        const byKeyTranslated = t(byKey as TranslationKey);
        if (!bp.is_custom && byKeyTranslated !== byKey) return byKeyTranslated;
        return bp.display_description;
    };

    const filteredBlueprints = useMemo(() => {
        const q = searchQuery.trim().toLowerCase();
        return blueprints.filter((bp) => {
            if (activeCategory === 'blank' && bp.key !== 'blank') return false;
            if (activeCategory === 'custom' && !bp.is_custom) return false;
            if (
                activeCategory !== 'all' &&
                activeCategory !== 'blank' &&
                activeCategory !== 'custom' &&
                (bp.category !== activeCategory || bp.key === 'blank')
            ) {
                return false;
            }
            if (!q) return true;
            const bpName = resolveName(bp).toLowerCase();
            const bpDesc = resolveDesc(bp).toLowerCase();
            return bpName.includes(q) || bpDesc.includes(q) || bp.key.toLowerCase().includes(q);
        });
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [blueprints, activeCategory, searchQuery]);

    const handleSelectBlueprint = (bp: ProjectTemplateBlueprintDto) => {
        setSelectedKey(bp.key);
        setAvatarColor(bp.color || PROJECT_COLORS[0]);
        if (bp.sample_issue_count === 0) {
            setSeedSampleData(false);
        }
    };

    const handleNameChange = (nextName: string) => {
        setName(nextName);
        if (!keyTouched) {
            setKey(
                nextName
                    .replace(/[^A-Za-z0-9]/g, '')
                    .slice(0, 4)
                    .toUpperCase(),
            );
        }
    };

    const handleSubmit = (e: React.FormEvent) => {
        e.preventDefault();
        if (!selected || !name.trim() || !key.trim()) return;
        setSubmitting(true);

        const effectiveTemplate: ProjectTemplate =
            selected.key === 'blank' ? blankBaseTemplate : selected.base_template;

        const payload: Record<string, unknown> = {
            skip: false,
            name: name.trim(),
            key: key.trim().toUpperCase(),
            description: description.trim() || null,
            blueprint_key: selected.key,
            template: effectiveTemplate,
            base_template: effectiveTemplate,
            access_level: accessLevel,
            seed_sample_data: selected.sample_issue_count > 0 ? seedSampleData : false,
            avatar_color: avatarColor,
        };

        if (mode === 'standalone') {
            payload.lead_id = leadId ? Number(leadId) : null;
            payload.permission_scheme_id = permissionSchemeId ? Number(permissionSchemeId) : null;
            payload.category_id = categoryId !== 'none' ? Number(categoryId) : null;
            payload.notification_scheme_id = notificationSchemeId !== 'none' ? Number(notificationSchemeId) : null;
        }

        router.post(submitUrl, payload as never, {
            onFinish: () => setSubmitting(false),
        });
    };

    const confirmDeleteCustomTemplate = () => {
        if (!deleteTarget?.custom_template_id) return;
        router.delete(`/organizations/project-templates/${deleteTarget.custom_template_id}`, {
            preserveScroll: true,
            onSuccess: () => {
                if (selectedKey === deleteTarget.key) {
                    const fallback = blueprints.find((b) => b.key !== deleteTarget.key);
                    if (fallback) setSelectedKey(fallback.key);
                }
                setDeleteTarget(null);
            },
        });
    };

    const categoryTabs: { id: FilterCategory; label: string }[] = [
        { id: 'all', label: t('templates.categories.all') },
        { id: 'software', label: t('templates.categories.software') },
        { id: 'work_management', label: t('templates.categories.work_management') },
        { id: 'product_design', label: t('templates.categories.product_design') },
        { id: 'it_ops', label: t('templates.categories.it_ops') },
        { id: 'marketing_hr', label: t('templates.categories.marketing_hr') },
        { id: 'custom', label: t('templates.categories.custom') },
        { id: 'blank', label: t('templates.categories.blank') },
    ];

    const accessOptions: {
        value: ProjectAccessLevel;
        label: string;
        desc: string;
        icon: typeof Globe;
    }[] = [
        { value: 'open', label: t('templates.accessOpen'), desc: t('templates.accessOpenDesc'), icon: Globe },
        { value: 'limited', label: t('templates.accessLimited'), desc: t('templates.accessLimitedDesc'), icon: Users },
        { value: 'private', label: t('templates.accessPrivate'), desc: t('templates.accessPrivateDesc'), icon: Lock },
    ];

    return (
        <div className="grid gap-6 lg:grid-cols-12" data-testid="project-template-gallery">
            {/* Left column: Search, Category Pills & Template Cards */}
            <div className="space-y-4 lg:col-span-7">
                <div className="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
                    <div>
                        <h2 className="text-base font-semibold text-[var(--text-primary)]">
                            {t('templates.galleryTitle')}
                        </h2>
                        <p className="text-xs text-[var(--text-muted)]">{t('templates.gallerySubtitle')}</p>
                    </div>
                    <div className="relative w-full sm:w-56">
                        <Search className="pointer-events-none absolute top-2.5 left-2.5 h-3.5 w-3.5 text-[var(--text-muted)]" />
                        <Input
                            value={searchQuery}
                            onChange={(e) => setSearchQuery(e.target.value)}
                            placeholder={t('templates.searchPlaceholder')}
                            data-testid="template-search-input"
                            className="h-8 pl-8 text-xs"
                        />
                    </div>
                </div>

                <div className="flex flex-wrap gap-1.5" role="tablist" aria-label={t('templates.galleryTitle')}>
                    {categoryTabs.map((cat) => {
                        const active = activeCategory === cat.id;
                        return (
                            <button
                                key={cat.id}
                                type="button"
                                role="tab"
                                aria-selected={active}
                                data-testid={`template-category-${cat.id}`}
                                onClick={() => setActiveCategory(cat.id)}
                                className={`rounded-full px-3 py-1 text-xs font-medium transition-colors cursor-pointer ${
                                    active
                                        ? 'bg-[var(--accent-primary)] text-white shadow-2xs'
                                        : 'border border-[var(--border-default)] bg-[var(--bg-elevated)] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]'
                                }`}
                            >
                                {cat.label}
                            </button>
                        );
                    })}
                </div>

                {filteredBlueprints.length === 0 ? (
                    <div className="rounded-xl border border-dashed border-[var(--border-default)] bg-[var(--bg-surface)] px-6 py-12 text-center text-sm text-[var(--text-muted)]">
                        {activeCategory === 'custom'
                            ? t('templates.noCustomTemplates')
                            : t('templates.noTemplatesMatch')}
                    </div>
                ) : (
                    <div className="grid gap-3 sm:grid-cols-2">
                        {filteredBlueprints.map((bp) => {
                            const isSelected = selected?.key === bp.key;
                            const bpName = resolveName(bp);
                            const bpDesc = resolveDesc(bp);

                            return (
                                <div
                                    key={bp.key}
                                    data-testid={`template-card-${bp.key}`}
                                    onClick={() => handleSelectBlueprint(bp)}
                                    onKeyDown={(e) => {
                                        if (e.key === 'Enter' || e.key === ' ') {
                                            e.preventDefault();
                                            handleSelectBlueprint(bp);
                                        }
                                    }}
                                    role="button"
                                    tabIndex={0}
                                    className={`group relative flex flex-col justify-between rounded-xl border p-4 text-left transition-all cursor-pointer focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)] ${
                                        isSelected
                                            ? 'border-[var(--accent-primary)] bg-[var(--accent-subtle)]/40 shadow-[var(--shadow-sm)]'
                                            : 'border-[var(--border-default)] bg-[var(--bg-elevated)] hover:border-[var(--border-strong)] hover:bg-[var(--bg-surface)]'
                                    }`}
                                >
                                    <div>
                                        <div className="flex items-start justify-between gap-2">
                                            <div className="flex items-center gap-2.5">
                                                <span
                                                    className="flex h-8 w-8 shrink-0 items-center justify-center rounded-lg text-white shadow-2xs"
                                                    style={{ backgroundColor: bp.color || '#0C66E4' }}
                                                >
                                                    <CategoryGlyph category={bp.category} icon={bp.icon} />
                                                </span>
                                                <div className="min-w-0">
                                                    <p className="truncate text-sm font-semibold text-[var(--text-primary)]">
                                                        {bpName}
                                                    </p>
                                                    <div className="mt-0.5 flex items-center gap-1.5">
                                                        <Badge
                                                            variant="outline"
                                                            className="px-1.5 py-0 text-[10px] uppercase"
                                                        >
                                                            {bp.base_template}
                                                        </Badge>
                                                        {bp.is_custom && (
                                                            <Badge
                                                                variant="primary"
                                                                className="px-1.5 py-0 text-[10px]"
                                                            >
                                                                {t('common.custom')}
                                                            </Badge>
                                                        )}
                                                    </div>
                                                </div>
                                            </div>

                                            <div className="flex items-center gap-1">
                                                {bp.is_custom && bp.custom_template_id && canDeleteCustomTemplate && (
                                                    <button
                                                        type="button"
                                                        aria-label={t('templates.deleteTemplate')}
                                                        data-testid={`delete-custom-template-${bp.custom_template_id}`}
                                                        onClick={(e) => {
                                                            e.stopPropagation();
                                                            setDeleteTarget(bp);
                                                        }}
                                                        className="rounded p-1 text-[var(--text-muted)] hover:bg-[var(--danger-bg)] hover:text-[var(--danger-fg)] cursor-pointer"
                                                    >
                                                        <Trash2 className="h-3.5 w-3.5" />
                                                    </button>
                                                )}
                                                {isSelected && (
                                                    <span className="flex h-5 w-5 items-center justify-center rounded-full bg-[var(--accent-primary)] text-white">
                                                        <Check className="h-3 w-3" />
                                                    </span>
                                                )}
                                            </div>
                                        </div>

                                        <p className="mt-2.5 line-clamp-2 text-xs leading-relaxed text-[var(--text-secondary)]">
                                            {bpDesc}
                                        </p>
                                    </div>

                                    <div className="mt-3 flex flex-wrap items-center gap-1.5 border-t border-[var(--border-subtle)] pt-2.5 text-[11px] text-[var(--text-muted)]">
                                        <span>{t('templates.colsCount', { count: bp.board.columns.length })}</span>
                                        <span>·</span>
                                        <span>{t('templates.typesCount', { count: bp.issue_types.length })}</span>
                                        {bp.automation_presets.length > 0 && (
                                            <>
                                                <span>·</span>
                                                <span className="inline-flex items-center gap-0.5 text-[var(--accent-fg)]">
                                                    <Zap className="h-3 w-3" />
                                                    {bp.automation_presets.length}
                                                </span>
                                            </>
                                        )}
                                    </div>
                                </div>
                            );
                        })}
                    </div>
                )}
            </div>

            {/* Right column: Blueprint Preview + Configuration Form */}
            <div className="lg:col-span-5">
                {selected && (
                    <form
                        onSubmit={handleSubmit}
                        className="sticky top-20 space-y-4 rounded-xl border border-[var(--border-default)] bg-[var(--bg-elevated)] p-5 shadow-[var(--shadow-sm)]"
                        data-testid="template-preview-panel"
                    >
                        {/* Blueprint Preview Header */}
                        <div className="flex items-start gap-3 border-b border-[var(--border-subtle)] pb-4">
                            <span
                                className="flex h-10 w-10 shrink-0 items-center justify-center rounded-lg text-white shadow-xs"
                                style={{ backgroundColor: avatarColor }}
                            >
                                <CategoryGlyph category={selected.category} icon={selected.icon} />
                            </span>
                            <div className="min-w-0 flex-1">
                                <div className="flex items-center gap-2">
                                    <h3 className="truncate text-base font-bold text-[var(--text-primary)]">
                                        {resolveName(selected)}
                                    </h3>
                                </div>
                                <p className="mt-0.5 text-xs text-[var(--text-muted)]">{resolveDesc(selected)}</p>
                            </div>
                        </div>

                        {/* Blueprint Architecture Preview */}
                        <div className="space-y-3 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-3.5 text-xs">
                            <div>
                                <p className="mb-1.5 flex items-center gap-1.5 text-[11px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                                    <Workflow className="h-3.5 w-3.5" />
                                    {t('templates.workflowLabel')}
                                </p>
                                <div className="flex flex-wrap items-center gap-1.5">
                                    {selected.workflow.statuses.map((st, idx) => (
                                        <span key={st.slug} className="inline-flex items-center gap-1">
                                            <StatusBadge
                                                name={st.name}
                                                category={st.category}
                                                className="text-[10px]"
                                            />
                                            {idx < selected.workflow.statuses.length - 1 && (
                                                <span className="text-[var(--text-muted)]">→</span>
                                            )}
                                        </span>
                                    ))}
                                </div>
                            </div>

                            <div>
                                <p className="mb-1.5 flex items-center gap-1.5 text-[11px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                                    <Columns3 className="h-3.5 w-3.5" />
                                    {t('templates.columnsLabel')}
                                </p>
                                <div className="flex flex-wrap gap-1.5">
                                    {selected.board.columns.map((col) => (
                                        <span
                                            key={col.name}
                                            className="inline-flex items-center gap-1 rounded border border-[var(--border-default)] bg-[var(--bg-elevated)] px-2 py-0.5 text-[11px] font-medium text-[var(--text-secondary)]"
                                        >
                                            <span>{col.name}</span>
                                            {col.max_wip !== null && (
                                                <span className="font-mono text-[10px] text-[var(--accent-fg)]">
                                                    ({t('templates.wipMaxOnly', { max: col.max_wip })})
                                                </span>
                                            )}
                                        </span>
                                    ))}
                                </div>
                            </div>

                            {selected.issue_types.length > 0 && (
                                <div>
                                    <p className="mb-1.5 text-[11px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                                        {t('templates.issueTypesLabel')}
                                    </p>
                                    <div className="flex flex-wrap gap-2">
                                        {selected.issue_types.map((it) => (
                                            <span
                                                key={it.slug}
                                                className="inline-flex items-center gap-1 text-[11px] text-[var(--text-secondary)]"
                                            >
                                                <IssueTypeIcon
                                                    slug={it.slug}
                                                    icon={it.icon}
                                                    color={it.color}
                                                    size={14}
                                                />
                                                <span>{it.name}</span>
                                            </span>
                                        ))}
                                    </div>
                                </div>
                            )}

                            {(selected.custom_fields.length > 0 || selected.automation_presets.length > 0) && (
                                <div className="grid gap-2 border-t border-[var(--border-subtle)] pt-2 sm:grid-cols-2">
                                    {selected.custom_fields.length > 0 && (
                                        <div>
                                            <p className="text-[10px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                                                {t('templates.customFieldsLabel')}
                                            </p>
                                            <ul className="mt-1 space-y-0.5 text-[11px] text-[var(--text-secondary)]">
                                                {selected.custom_fields.map((cf) => (
                                                    <li key={cf.field_key} className="truncate">
                                                        • {cf.name}
                                                    </li>
                                                ))}
                                            </ul>
                                        </div>
                                    )}
                                    {selected.automation_presets.length > 0 && (
                                        <div>
                                            <p className="text-[10px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                                                {t('templates.automationLabel')}
                                            </p>
                                            <ul className="mt-1 space-y-0.5 text-[11px] text-[var(--text-secondary)]">
                                                {selected.automation_presets.map((rule) => (
                                                    <li key={rule.name} className="truncate">
                                                        • {rule.name}
                                                    </li>
                                                ))}
                                            </ul>
                                        </div>
                                    )}
                                </div>
                            )}
                        </div>

                        {/* Project Form Fields */}
                        <div className="grid gap-3 sm:grid-cols-3">
                            <div className="space-y-1 sm:col-span-2">
                                <Label htmlFor="tpl-proj-name">{t('projects.nameLabel')}</Label>
                                <Input
                                    id="tpl-proj-name"
                                    data-testid="project-name-input"
                                    value={name}
                                    onChange={(e) => handleNameChange(e.target.value)}
                                    placeholder="Apollo Platform"
                                    required
                                />
                                {errors.name && <p className="text-xs text-[var(--danger-fg)]">{errors.name}</p>}
                            </div>
                            <div className="space-y-1">
                                <Label htmlFor="tpl-proj-key">{t('projects.keyLabel')}</Label>
                                <Input
                                    id="tpl-proj-key"
                                    data-testid="project-key-input"
                                    value={key}
                                    onChange={(e) => {
                                        setKeyTouched(true);
                                        setKey(e.target.value.toUpperCase());
                                    }}
                                    placeholder="APL"
                                    maxLength={10}
                                    className="font-mono uppercase"
                                    required
                                />
                                {errors.key && <p className="text-xs text-[var(--danger-fg)]">{errors.key}</p>}
                            </div>
                        </div>

                        {selected.key === 'blank' && (
                            <div className="space-y-1">
                                <Label>{t('templates.baseTemplate')}</Label>
                                <div className="grid grid-cols-2 gap-2">
                                    {(['scrum', 'kanban'] as const).map((tpl) => (
                                        <button
                                            key={tpl}
                                            type="button"
                                            onClick={() => setBlankBaseTemplate(tpl)}
                                            className={`rounded-md border px-3 py-2 text-left text-xs font-medium cursor-pointer ${
                                                blankBaseTemplate === tpl
                                                    ? 'border-[var(--accent-primary)] bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                                    : 'border-[var(--border-default)] text-[var(--text-secondary)] hover:bg-[var(--bg-surface)]'
                                            }`}
                                        >
                                            {tpl === 'scrum' ? t('projects.scrum') : t('projects.kanban')}
                                        </button>
                                    ))}
                                </div>
                            </div>
                        )}

                        <div className="space-y-1.5">
                            <Label className="flex items-center gap-1.5">
                                <Shield className="h-3.5 w-3.5 text-[var(--text-muted)]" />
                                <span>{t('templates.accessLevelLabel')}</span>
                            </Label>
                            <div className="grid grid-cols-3 gap-2">
                                {accessOptions.map((opt) => {
                                    const Icon = opt.icon;
                                    const active = accessLevel === opt.value;
                                    return (
                                        <button
                                            key={opt.value}
                                            type="button"
                                            data-testid={`access-level-${opt.value}`}
                                            onClick={() => setAccessLevel(opt.value)}
                                            title={opt.desc}
                                            className={`flex flex-col items-start gap-1 rounded-md border p-2 text-left transition-colors cursor-pointer ${
                                                active
                                                    ? 'border-[var(--accent-primary)] bg-[var(--accent-subtle)] text-[var(--accent-fg)]'
                                                    : 'border-[var(--border-default)] bg-[var(--bg-canvas)] text-[var(--text-secondary)] hover:bg-[var(--bg-surface)]'
                                            }`}
                                        >
                                            <span className="flex items-center gap-1 text-xs font-semibold">
                                                <Icon className="h-3.5 w-3.5" />
                                                <span>{opt.label}</span>
                                            </span>
                                            <span className="line-clamp-2 text-[10px] leading-tight text-[var(--text-muted)]">
                                                {opt.desc}
                                            </span>
                                        </button>
                                    );
                                })}
                            </div>
                        </div>

                        {mode === 'standalone' && users.length > 0 && schemes.length > 0 && (
                            <div className="grid gap-3 sm:grid-cols-2">
                                <div className="space-y-1">
                                    <Label>{t('projects.leadLabel')}</Label>
                                    <Select value={leadId} onValueChange={setLeadId}>
                                        <SelectTrigger>
                                            <SelectValue />
                                        </SelectTrigger>
                                        <SelectContent>
                                            {users.map((u) => (
                                                <SelectItem key={u.id} value={String(u.id)}>
                                                    {u.name}
                                                </SelectItem>
                                            ))}
                                        </SelectContent>
                                    </Select>
                                </div>
                                <div className="space-y-1">
                                    <Label>{t('projects.permissionSchemeLabel')}</Label>
                                    <Select value={permissionSchemeId} onValueChange={setPermissionSchemeId}>
                                        <SelectTrigger>
                                            <SelectValue />
                                        </SelectTrigger>
                                        <SelectContent>
                                            {schemes.map((s) => (
                                                <SelectItem key={s.id} value={String(s.id)}>
                                                    {s.name}
                                                </SelectItem>
                                            ))}
                                        </SelectContent>
                                    </Select>
                                </div>
                                <div className="space-y-1">
                                    <Label>{t('projects.categoryLabel')}</Label>
                                    <Select value={categoryId} onValueChange={setCategoryId}>
                                        <SelectTrigger>
                                            <SelectValue />
                                        </SelectTrigger>
                                        <SelectContent>
                                            <SelectItem value="none">{t('projects.noCategory')}</SelectItem>
                                            {categories.map((c) => (
                                                <SelectItem key={c.id} value={String(c.id)}>
                                                    {c.name}
                                                </SelectItem>
                                            ))}
                                        </SelectContent>
                                    </Select>
                                </div>
                                <div className="space-y-1">
                                    <Label>{t('projects.notificationSchemeLabel')}</Label>
                                    <Select value={notificationSchemeId} onValueChange={setNotificationSchemeId}>
                                        <SelectTrigger>
                                            <SelectValue />
                                        </SelectTrigger>
                                        <SelectContent>
                                            <SelectItem value="none">{t('common.none')}</SelectItem>
                                            {notificationSchemes.map((ns) => (
                                                <SelectItem key={ns.id} value={String(ns.id)}>
                                                    {ns.name}
                                                </SelectItem>
                                            ))}
                                        </SelectContent>
                                    </Select>
                                </div>
                            </div>
                        )}

                        <div className="space-y-1">
                            <Label htmlFor="tpl-proj-desc">{t('projects.descriptionLabel')}</Label>
                            <Textarea
                                id="tpl-proj-desc"
                                value={description}
                                onChange={(e) => setDescription(e.target.value)}
                                rows={2}
                            />
                        </div>

                        <div className="flex items-center justify-between gap-3">
                            <div className="space-y-1">
                                <Label className="text-xs">{t('projects.avatarColorLabel')}</Label>
                                <div className="flex gap-1.5">
                                    {PROJECT_COLORS.map((color) => (
                                        <button
                                            key={color}
                                            type="button"
                                            aria-label={color}
                                            onClick={() => setAvatarColor(color)}
                                            className={`h-6 w-6 rounded cursor-pointer ${
                                                avatarColor === color
                                                    ? 'ring-2 ring-offset-2 ring-offset-[var(--bg-elevated)] ring-[var(--accent-primary)]'
                                                    : ''
                                            }`}
                                            style={{ backgroundColor: color }}
                                        />
                                    ))}
                                </div>
                            </div>
                        </div>

                        {selected.sample_issue_count > 0 && (
                            <label
                                htmlFor="seed-sample-data"
                                className="flex items-start gap-2.5 rounded-lg border border-[var(--border-default)] bg-[var(--bg-surface)] p-3 cursor-pointer"
                            >
                                <Checkbox
                                    id="seed-sample-data"
                                    checked={seedSampleData}
                                    onCheckedChange={(checked) => setSeedSampleData(checked === true)}
                                    data-testid="seed-sample-data-checkbox"
                                    className="mt-0.5"
                                />
                                <div className="space-y-0.5 text-xs">
                                    <p className="flex items-center gap-1.5 font-semibold text-[var(--text-primary)]">
                                        <Sparkles className="h-3.5 w-3.5 text-[var(--accent-fg)]" />
                                        <span>{t('templates.sampleDataLabel')}</span>
                                    </p>
                                    <p className="text-[11px] text-[var(--text-muted)]">
                                        {t('templates.sampleDataHint', { count: selected.sample_issue_count })}
                                    </p>
                                </div>
                            </label>
                        )}

                        <div className="flex flex-wrap items-center justify-end gap-2 border-t border-[var(--border-subtle)] pt-3">
                            {mode === 'wizard' && onSkip ? (
                                <Button
                                    type="button"
                                    variant="ghost"
                                    onClick={onSkip}
                                    data-testid="wizard-skip-project-btn"
                                >
                                    {t('setup.skipProject')}
                                </Button>
                            ) : (
                                <Button asChild variant="ghost">
                                    <Link href={cancelHref}>{t('common.cancel')}</Link>
                                </Button>
                            )}
                            <Button type="submit" disabled={submitting} data-testid="create-project-submit">
                                {submitting ? t('common.creating') : t('projects.createProject')}
                            </Button>
                        </div>
                    </form>
                )}
            </div>

            <AlertDialog open={Boolean(deleteTarget)} onOpenChange={(open) => !open && setDeleteTarget(null)}>
                <AlertDialogContent>
                    <AlertDialogHeader>
                        <AlertDialogTitle>{t('templates.deleteTemplateTitle')}</AlertDialogTitle>
                        <AlertDialogDescription>{t('templates.deleteTemplateDesc')}</AlertDialogDescription>
                    </AlertDialogHeader>
                    <AlertDialogFooter>
                        <AlertDialogCancel>{t('common.cancel')}</AlertDialogCancel>
                        <AlertDialogAction onClick={confirmDeleteCustomTemplate}>
                            {t('common.delete')}
                        </AlertDialogAction>
                    </AlertDialogFooter>
                </AlertDialogContent>
            </AlertDialog>
        </div>
    );
}
