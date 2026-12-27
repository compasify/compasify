import { Link, router } from '@inertiajs/react';
import { ArrowLeft, Check, ChevronDown, Globe, Lock, Users } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import { hasBoard, ProjectBoardPreview } from '@/components/projects/create/ProjectBoardPreview';
import { standaloneProjectFields } from '@/components/projects/create/projectFields';
import { TemplateCatalog } from '@/components/projects/create/TemplateCatalog';
import { TemplateIllustration } from '@/components/projects/create/TemplateIllustration';
import { useBlueprintText } from '@/components/projects/create/useBlueprintText';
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
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Switch } from '@/components/ui/switch';
import { Textarea } from '@/components/ui/textarea';
import { useTranslation } from '@/i18n';
import { cn } from '@/lib/utils';
import type { ProjectTemplate, UserSummary } from '@/types/auth';
import type {
    NotificationSchemeDto,
    PermissionSchemeDto,
    ProjectAccessLevel,
    ProjectCategory,
    ProjectTemplateBlueprintDto,
} from '@/types/org';

const PROJECT_COLORS = ['#0C66E4', '#1F845A', '#6554C0', '#E56910', '#C9372C', '#008DA6'];
const KEY_PATTERN = /^[A-Z0-9]{2,10}$/;
const SELECT_TRIGGER = '[&>span]:truncate [&>span]:text-left';

function suggestKey(name: string): string {
    const words = name
        .normalize('NFD')
        .replace(/[\u0300-\u036f]/g, '')
        .replace(/[đĐ]/g, 'D')
        .toUpperCase()
        .split(/[^A-Z0-9]+/)
        .filter(Boolean);
    if (words.length === 0) return '';
    if (words.length === 1) return words[0].slice(0, 4);
    const initials = words
        .map((w) => w[0])
        .join('')
        .slice(0, 4);
    return initials.length >= 2 ? initials : words.join('').slice(0, 4);
}

function FieldError({ message }: { message?: string }) {
    if (!message) return null;
    return (
        <p role="alert" className="text-xs text-[var(--danger-fg)]">
            {message}
        </p>
    );
}

function Stepper({ step, onChoose }: { step: 1 | 2; onChoose: () => void }) {
    const { t } = useTranslation();
    const items = [t('templates.stepChoose'), t('templates.stepDetails')];
    return (
        <ol className="flex items-center gap-2 text-sm" aria-label={t('projects.createProject')}>
            {items.map((label, idx) => {
                const index = (idx + 1) as 1 | 2;
                const done = index < step;
                const current = index === step;
                const content = (
                    <>
                        <span
                            className={cn(
                                'flex h-5 w-5 items-center justify-center rounded-full text-xs font-semibold',
                                done || current
                                    ? 'bg-[var(--accent-primary)] text-white'
                                    : 'bg-[var(--bg-subtle)] text-[var(--text-muted)]',
                            )}
                        >
                            {done ? <Check className="h-3 w-3" /> : index}
                        </span>
                        <span
                            className={cn(
                                current ? 'font-medium text-[var(--text-primary)]' : 'text-[var(--text-muted)]',
                            )}
                        >
                            {label}
                        </span>
                    </>
                );
                return (
                    <li key={label} className="flex items-center gap-2" aria-current={current ? 'step' : undefined}>
                        {idx > 0 && <span className="h-px w-6 bg-[var(--border-default)]" aria-hidden="true" />}
                        {done ? (
                            <button
                                type="button"
                                onClick={onChoose}
                                className="flex cursor-pointer items-center gap-2 rounded hover:underline"
                            >
                                {content}
                            </button>
                        ) : (
                            <span className="flex items-center gap-2">{content}</span>
                        )}
                    </li>
                );
            })}
        </ol>
    );
}

export function ProjectTemplateGallery({
    blueprints,
    initialBlueprint = null,
    mode = 'standalone',
    submitUrl = '/projects',
    users = [],
    schemes = [],
    canManageSchemes = false,
    categories = [],
    notificationSchemes = [],
    canDeleteCustomTemplate = false,
    cancelHref = '/projects',
    onSkip,
    errors = {},
}: {
    blueprints: ProjectTemplateBlueprintDto[];
    /** Chosen from the start, which skips the catalogue. */
    initialBlueprint?: ProjectTemplateBlueprintDto | null;
    mode?: 'standalone' | 'wizard';
    submitUrl?: string;
    users?: UserSummary[];
    schemes?: PermissionSchemeDto[];
    canManageSchemes?: boolean;
    categories?: ProjectCategory[];
    notificationSchemes?: NotificationSchemeDto[];
    canDeleteCustomTemplate?: boolean;
    cancelHref?: string;
    onSkip?: () => void;
    errors?: Record<string, string>;
}) {
    const { t } = useTranslation();
    const { nameOf, descriptionOf } = useBlueprintText();
    const topRef = useRef<HTMLDivElement>(null);

    const defaultScheme = schemes.find((s) => s.is_default) ?? schemes[0];
    const defaultNotifScheme = notificationSchemes.find((s) => s.is_default) ?? notificationSchemes[0];

    const [selected, setSelected] = useState<ProjectTemplateBlueprintDto | null>(initialBlueprint);
    const [name, setName] = useState('');
    const [key, setKey] = useState('');
    const [keyTouched, setKeyTouched] = useState(false);
    const [description, setDescription] = useState('');
    const [avatarColor, setAvatarColor] = useState(() =>
        initialBlueprint && PROJECT_COLORS.includes(initialBlueprint.color)
            ? initialBlueprint.color
            : PROJECT_COLORS[0],
    );
    const [accessLevel, setAccessLevel] = useState<ProjectAccessLevel>('open');
    const [seedSampleData, setSeedSampleData] = useState<boolean>(mode === 'wizard');
    const [boardModel, setBoardModel] = useState<ProjectTemplate>(initialBlueprint?.base_template ?? 'kanban');
    const [leadId, setLeadId] = useState<string>(users[0]?.id ? String(users[0].id) : '');
    const [permissionSchemeId, setPermissionSchemeId] = useState<string>(defaultScheme ? String(defaultScheme.id) : '');
    const [categoryId, setCategoryId] = useState<string>('none');
    const [notificationSchemeId, setNotificationSchemeId] = useState<string>(
        defaultNotifScheme ? String(defaultNotifScheme.id) : 'none',
    );
    const [showAdvanced, setShowAdvanced] = useState(false);
    const [clientErrors, setClientErrors] = useState<Record<string, string>>({});
    const [submitting, setSubmitting] = useState(false);
    const [deleteTarget, setDeleteTarget] = useState<ProjectTemplateBlueprintDto | null>(null);

    const step = selected ? 2 : 1;
    const effectiveTemplate: ProjectTemplate = selected ? boardModel : 'kanban';
    const showAdvancedSection = mode === 'standalone' && users.length > 0;
    const fieldError = (field: string) => clientErrors[field] ?? errors[field];

    useEffect(() => {
        const advancedFields = ['lead_id', 'permission_scheme_id', 'category_id', 'notification_scheme_id'];
        if (advancedFields.some((f) => errors[f])) setShowAdvanced(true);
    }, [errors]);

    const scrollToTop = () => topRef.current?.scrollIntoView({ block: 'start', behavior: 'smooth' });

    const chooseBlueprint = (bp: ProjectTemplateBlueprintDto) => {
        setSelected(bp);
        setBoardModel(bp.base_template);
        setAvatarColor(PROJECT_COLORS.includes(bp.color) ? bp.color : PROJECT_COLORS[0]);
        if (bp.sample_issue_count === 0) setSeedSampleData(false);
        scrollToTop();
    };

    const backToCatalog = () => {
        setSelected(null);
        scrollToTop();
    };

    const handleNameChange = (nextName: string) => {
        setName(nextName);
        setClientErrors(({ name: _name, ...rest }) => rest);
        if (!keyTouched) setKey(suggestKey(nextName));
    };

    const handleKeyChange = (value: string) => {
        setKeyTouched(value !== '');
        setKey(
            value
                .toUpperCase()
                .replace(/[^A-Z0-9]/g, '')
                .slice(0, 10),
        );
        setClientErrors(({ key: _key, ...rest }) => rest);
    };

    const handleSubmit = (e: React.FormEvent) => {
        e.preventDefault();
        if (!selected) return;

        const nextErrors: Record<string, string> = {};
        if (!name.trim()) nextErrors.name = t('templates.nameRequired');
        if (!KEY_PATTERN.test(key)) nextErrors.key = t('templates.keyInvalid');
        setClientErrors(nextErrors);
        const firstInvalid = Object.keys(nextErrors)[0];
        if (firstInvalid) {
            document.getElementById(firstInvalid === 'name' ? 'tpl-proj-name' : 'tpl-proj-key')?.focus();
            return;
        }

        const payload: Record<string, unknown> = {
            skip: false,
            name: name.trim(),
            key,
            description: description.trim() || null,
            blueprint_key: selected.key,
            template: effectiveTemplate,
            base_template: effectiveTemplate,
            board_type: effectiveTemplate,
            access_level: accessLevel,
            seed_sample_data: selected.sample_issue_count > 0 ? seedSampleData : false,
            avatar_color: avatarColor,
        };

        if (mode === 'standalone') {
            Object.assign(
                payload,
                standaloneProjectFields(leadId, categoryId, canManageSchemes, permissionSchemeId, notificationSchemeId),
            );
        }

        setSubmitting(true);
        router.post(submitUrl, payload as never, {
            onFinish: () => setSubmitting(false),
        });
    };

    const confirmDeleteCustomTemplate = () => {
        if (!deleteTarget?.custom_template_id) return;
        router.delete(`/organizations/project-templates/${deleteTarget.custom_template_id}`, {
            preserveScroll: true,
            onSuccess: () => setDeleteTarget(null),
        });
    };

    const accessOptions = [
        { value: 'open' as const, label: t('templates.accessOpen'), desc: t('templates.accessOpenDesc'), icon: Globe },
        {
            value: 'limited' as const,
            label: t('templates.accessLimited'),
            desc: t('templates.accessLimitedDesc'),
            icon: Users,
        },
        {
            value: 'private' as const,
            label: t('templates.accessPrivate'),
            desc: t('templates.accessPrivateDesc'),
            icon: Lock,
        },
    ];

    return (
        <div ref={topRef} className="scroll-mt-20 space-y-6">
            <div className="flex flex-wrap items-center justify-between gap-3">
                <Stepper step={step} onChoose={backToCatalog} />
                {mode === 'wizard' && onSkip && step === 1 && (
                    <Button type="button" variant="ghost" onClick={onSkip} data-testid="wizard-skip-project-btn">
                        {t('setup.skipProject')}
                    </Button>
                )}
            </div>

            {!selected ? (
                <TemplateCatalog
                    blueprints={blueprints}
                    onUse={chooseBlueprint}
                    onDelete={canDeleteCustomTemplate ? setDeleteTarget : undefined}
                />
            ) : (
                <div className="grid grid-cols-[minmax(0,1fr)] items-start gap-8 lg:grid-cols-[minmax(0,28rem)_minmax(0,1fr)] xl:gap-12">
                    <form onSubmit={handleSubmit} noValidate className="space-y-6" data-testid="project-details-form">
                        <div className="flex items-center gap-3 rounded-lg border border-[var(--border-default)] bg-[var(--bg-elevated)] p-2.5 pr-3">
                            <div
                                className="h-12 w-20 shrink-0 rounded-md p-1"
                                style={{
                                    background: `color-mix(in srgb, ${selected.color || '#0C66E4'} 8%, var(--bg-surface))`,
                                }}
                            >
                                <TemplateIllustration blueprint={selected} />
                            </div>
                            <div className="min-w-0 flex-1">
                                <p className="truncate text-sm font-semibold text-[var(--text-primary)]">
                                    {nameOf(selected)}
                                </p>
                                <p
                                    className="truncate text-xs text-[var(--text-muted)]"
                                    title={descriptionOf(selected)}
                                >
                                    {descriptionOf(selected)}
                                </p>
                            </div>
                            <Button
                                type="button"
                                variant="ghost"
                                size="sm"
                                onClick={backToCatalog}
                                data-testid="change-template-btn"
                            >
                                {t('templates.changeTemplate')}
                            </Button>
                        </div>

                        <div className="space-y-1.5">
                            <Label htmlFor="tpl-proj-name">{t('projects.nameLabel')}</Label>
                            <Input
                                id="tpl-proj-name"
                                data-testid="project-name-input"
                                value={name}
                                onChange={(e) => handleNameChange(e.target.value)}
                                placeholder={t('templates.namePlaceholder')}
                                aria-invalid={Boolean(fieldError('name'))}
                                autoFocus
                                className="h-10 aria-invalid:border-[var(--danger-fg)]"
                            />
                            <FieldError message={fieldError('name')} />
                        </div>

                        <div className="space-y-1.5">
                            <Label htmlFor="tpl-proj-key">{t('projects.keyLabel')}</Label>
                            <Input
                                id="tpl-proj-key"
                                data-testid="project-key-input"
                                value={key}
                                onChange={(e) => handleKeyChange(e.target.value)}
                                placeholder="WEB"
                                maxLength={10}
                                aria-invalid={Boolean(fieldError('key'))}
                                aria-describedby="tpl-proj-key-help"
                                className="h-10 w-40 font-mono uppercase aria-invalid:border-[var(--danger-fg)]"
                            />
                            {fieldError('key') ? (
                                <FieldError message={fieldError('key')} />
                            ) : (
                                <p id="tpl-proj-key-help" className="text-xs text-[var(--text-muted)]">
                                    {t('templates.keyHelp', { key: key || 'WEB' })}
                                </p>
                            )}
                        </div>

                        {hasBoard(selected) && (
                            <fieldset className="space-y-1.5">
                                <legend className="mb-1.5 text-sm font-medium text-[var(--text-primary)]">
                                    {t('templates.baseTemplate')}
                                </legend>
                                <div className="grid grid-cols-2 gap-2">
                                    {(['kanban', 'scrum'] as const).map((tpl) => {
                                        const active = boardModel === tpl;
                                        return (
                                            <button
                                                key={tpl}
                                                type="button"
                                                aria-pressed={active}
                                                data-testid={`board-model-${tpl}`}
                                                onClick={() => setBoardModel(tpl)}
                                                className={cn(
                                                    'cursor-pointer rounded-md border px-3 py-2.5 text-left transition-colors',
                                                    active
                                                        ? 'border-[var(--accent-primary)] bg-[var(--accent-subtle)]'
                                                        : 'border-[var(--border-default)] hover:bg-[var(--bg-hover)]',
                                                )}
                                            >
                                                <span className="block text-sm font-medium text-[var(--text-primary)]">
                                                    {tpl === 'scrum' ? t('projects.scrum') : t('projects.kanban')}
                                                </span>
                                                <span className="block text-xs text-[var(--text-muted)]">
                                                    {tpl === 'scrum'
                                                        ? t('templates.scrumModelHint')
                                                        : t('templates.kanbanModelHint')}
                                                </span>
                                            </button>
                                        );
                                    })}
                                </div>
                            </fieldset>
                        )}

                        <fieldset>
                            <legend className="mb-2 text-sm font-medium text-[var(--text-primary)]">
                                {t('templates.accessLevelLabel')}
                            </legend>
                            <div
                                role="radiogroup"
                                className="divide-y divide-[var(--border-subtle)] overflow-hidden rounded-lg border border-[var(--border-default)]"
                            >
                                {accessOptions.map((opt) => {
                                    const Icon = opt.icon;
                                    const active = accessLevel === opt.value;
                                    return (
                                        <button
                                            key={opt.value}
                                            type="button"
                                            role="radio"
                                            aria-checked={active}
                                            data-testid={`access-level-${opt.value}`}
                                            onClick={() => setAccessLevel(opt.value)}
                                            className={cn(
                                                'flex w-full cursor-pointer items-start gap-3 px-3.5 py-3 text-left transition-colors',
                                                active ? 'bg-[var(--accent-subtle)]' : 'hover:bg-[var(--bg-hover)]',
                                            )}
                                        >
                                            <Icon
                                                className={cn(
                                                    'mt-0.5 h-4 w-4 shrink-0',
                                                    active ? 'text-[var(--accent-fg)]' : 'text-[var(--text-muted)]',
                                                )}
                                            />
                                            <span className="min-w-0 flex-1">
                                                <span className="block text-sm font-medium text-[var(--text-primary)]">
                                                    {opt.label}
                                                </span>
                                                <span className="block text-xs leading-5 text-[var(--text-muted)]">
                                                    {opt.desc}
                                                </span>
                                            </span>
                                            <span
                                                className={cn(
                                                    'mt-0.5 flex h-4 w-4 shrink-0 items-center justify-center rounded-full border',
                                                    active
                                                        ? 'border-[var(--accent-primary)] bg-[var(--accent-primary)]'
                                                        : 'border-[var(--border-strong)]',
                                                )}
                                            >
                                                {active && <span className="h-1.5 w-1.5 rounded-full bg-white" />}
                                            </span>
                                        </button>
                                    );
                                })}
                            </div>
                        </fieldset>

                        <fieldset>
                            <legend className="mb-2 text-sm font-medium text-[var(--text-primary)]">
                                {t('projects.avatarColorLabel')}
                            </legend>
                            <div className="flex gap-2">
                                {PROJECT_COLORS.map((color) => {
                                    const active = avatarColor === color;
                                    return (
                                        <button
                                            key={color}
                                            type="button"
                                            aria-label={color}
                                            aria-pressed={active}
                                            onClick={() => setAvatarColor(color)}
                                            className={cn(
                                                'flex h-7 w-7 cursor-pointer items-center justify-center rounded-md transition-transform hover:scale-110',
                                                active &&
                                                    'ring-2 ring-[var(--focus-ring)] ring-offset-2 ring-offset-[var(--bg-canvas)]',
                                            )}
                                            style={{ backgroundColor: color }}
                                        >
                                            {active && <Check className="h-3.5 w-3.5 text-white" />}
                                        </button>
                                    );
                                })}
                            </div>
                        </fieldset>

                        <div className="space-y-1.5">
                            <Label htmlFor="tpl-proj-desc">
                                {t('projects.descriptionLabel')}{' '}
                                <span className="font-normal text-[var(--text-muted)]">({t('common.optional')})</span>
                            </Label>
                            <Textarea
                                id="tpl-proj-desc"
                                value={description}
                                onChange={(e) => setDescription(e.target.value)}
                                placeholder={t('templates.descriptionPlaceholder')}
                                rows={3}
                            />
                        </div>

                        {selected.sample_issue_count > 0 && (
                            <div className="flex items-start justify-between gap-4 rounded-lg border border-[var(--border-default)] px-3.5 py-3">
                                <label htmlFor="seed-sample-data" className="cursor-pointer space-y-0.5">
                                    <span className="block text-sm font-medium text-[var(--text-primary)]">
                                        {t('templates.sampleDataLabel')}
                                    </span>
                                    <span className="block text-xs leading-5 text-[var(--text-muted)]">
                                        {t('templates.sampleDataHint', { count: selected.sample_issue_count })}
                                    </span>
                                </label>
                                <Switch
                                    id="seed-sample-data"
                                    checked={seedSampleData}
                                    onCheckedChange={setSeedSampleData}
                                    data-testid="seed-sample-data-checkbox"
                                    className="mt-0.5"
                                />
                            </div>
                        )}

                        {showAdvancedSection && (
                            <div className="rounded-lg border border-[var(--border-default)]">
                                <button
                                    type="button"
                                    aria-expanded={showAdvanced}
                                    aria-controls="project-advanced-settings"
                                    onClick={() => setShowAdvanced((v) => !v)}
                                    className="flex w-full cursor-pointer items-start justify-between gap-3 px-3.5 py-3 text-left"
                                    data-testid="project-advanced-toggle"
                                >
                                    <span>
                                        <span className="block text-sm font-medium text-[var(--text-primary)]">
                                            {t('templates.advancedTitle')}
                                        </span>
                                        <span className="block text-xs leading-5 text-[var(--text-muted)]">
                                            {t('templates.advancedHint')}
                                        </span>
                                    </span>
                                    <ChevronDown
                                        className={cn(
                                            'mt-0.5 h-4 w-4 shrink-0 text-[var(--text-muted)] transition-transform',
                                            showAdvanced && 'rotate-180',
                                        )}
                                    />
                                </button>
                                {showAdvanced && (
                                    <div
                                        id="project-advanced-settings"
                                        className="space-y-4 border-t border-[var(--border-subtle)] px-3.5 py-4"
                                    >
                                        <div className="space-y-1.5">
                                            <Label>{t('projects.leadLabel')}</Label>
                                            <Select value={leadId} onValueChange={setLeadId}>
                                                <SelectTrigger className={SELECT_TRIGGER}>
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
                                            <FieldError message={errors.lead_id} />
                                        </div>
                                        {canManageSchemes && (
                                            <div className="space-y-1.5">
                                                <Label>{t('projects.permissionSchemeLabel')}</Label>
                                                <Select
                                                    value={permissionSchemeId}
                                                    onValueChange={setPermissionSchemeId}
                                                >
                                                    <SelectTrigger className={SELECT_TRIGGER}>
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
                                                <FieldError message={errors.permission_scheme_id} />
                                            </div>
                                        )}
                                        {canManageSchemes && (
                                            <div className="space-y-1.5">
                                                <Label>{t('projects.notificationSchemeLabel')}</Label>
                                                <Select
                                                    value={notificationSchemeId}
                                                    onValueChange={setNotificationSchemeId}
                                                >
                                                    <SelectTrigger className={SELECT_TRIGGER}>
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
                                                <FieldError message={errors.notification_scheme_id} />
                                            </div>
                                        )}
                                        <div className="space-y-1.5">
                                            <Label>{t('projects.categoryLabel')}</Label>
                                            <Select value={categoryId} onValueChange={setCategoryId}>
                                                <SelectTrigger className={SELECT_TRIGGER}>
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
                                    </div>
                                )}
                            </div>
                        )}

                        <div className="flex flex-wrap items-center justify-between gap-2 border-t border-[var(--border-subtle)] pt-5">
                            <Button type="button" variant="ghost" onClick={backToCatalog}>
                                <ArrowLeft className="h-4 w-4" />
                                {t('common.back')}
                            </Button>
                            <div className="flex items-center gap-2">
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
                        </div>
                    </form>

                    <aside className="lg:sticky lg:top-20" aria-label={t('templates.previewTitle')}>
                        <div className="mb-3 flex items-baseline justify-between gap-3">
                            <h2 className="text-sm font-semibold text-[var(--text-primary)]">
                                {t('templates.previewTitle')}
                            </h2>
                            <p className="text-xs text-[var(--text-muted)]">{t('templates.previewHint')}</p>
                        </div>
                        <ProjectBoardPreview
                            blueprint={selected}
                            name={name.trim()}
                            projectKey={key}
                            color={avatarColor}
                            template={effectiveTemplate}
                        />
                    </aside>
                </div>
            )}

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
