import { Link, router, usePage } from '@inertiajs/react';
import { ArrowRight, CheckCircle2, Circle, Rocket, X } from 'lucide-react';
import { useState } from 'react';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { useTranslation } from '@/i18n';
import type { OnboardingProp, OnboardingStepKey, SharedPageProps } from '@/types/auth';

const STEP_COPY_KEYS: Record<
    OnboardingStepKey,
    {
        title:
            | 'onboarding.steps.create_org.title'
            | 'onboarding.steps.create_project.title'
            | 'onboarding.steps.create_issue.title'
            | 'onboarding.steps.invite_teammate.title'
            | 'onboarding.steps.customize_board.title';
        desc:
            | 'onboarding.steps.create_org.desc'
            | 'onboarding.steps.create_project.desc'
            | 'onboarding.steps.create_issue.desc'
            | 'onboarding.steps.invite_teammate.desc'
            | 'onboarding.steps.customize_board.desc';
    }
> = {
    create_org: {
        title: 'onboarding.steps.create_org.title',
        desc: 'onboarding.steps.create_org.desc',
    },
    create_project: {
        title: 'onboarding.steps.create_project.title',
        desc: 'onboarding.steps.create_project.desc',
    },
    create_issue: {
        title: 'onboarding.steps.create_issue.title',
        desc: 'onboarding.steps.create_issue.desc',
    },
    invite_teammate: {
        title: 'onboarding.steps.invite_teammate.title',
        desc: 'onboarding.steps.invite_teammate.desc',
    },
    customize_board: {
        title: 'onboarding.steps.customize_board.title',
        desc: 'onboarding.steps.customize_board.desc',
    },
};

export function OnboardingChecklist({ onboarding: propOverride }: { onboarding?: OnboardingProp | null }) {
    const { t } = useTranslation();
    const { props } = usePage<SharedPageProps>();
    const onboarding = propOverride !== undefined ? propOverride : props.onboarding;
    const [pendingStep, setPendingStep] = useState<string | null>(null);
    const [dismissing, setDismissing] = useState(false);

    if (!onboarding || onboarding.dismissed || onboarding.items.length === 0) {
        return null;
    }

    const percent =
        onboarding.totalCount > 0 ? Math.round((onboarding.completedCount / onboarding.totalCount) * 100) : 0;

    const handleToggleStep = (stepKey: OnboardingStepKey) => {
        setPendingStep(stepKey);
        router.patch(
            '/onboarding/checklist',
            { toggle_step: stepKey },
            {
                preserveScroll: true,
                onFinish: () => setPendingStep(null),
            },
        );
    };

    const handleDismiss = () => {
        setDismissing(true);
        router.patch(
            '/onboarding/checklist',
            { dismissed: true },
            {
                preserveScroll: true,
                onFinish: () => setDismissing(false),
            },
        );
    };

    return (
        <Card
            data-testid="onboarding-checklist"
            className="border-[var(--accent-primary)]/30 bg-gradient-to-br from-[var(--bg-elevated)] to-[var(--accent-subtle)]/35 shadow-[var(--shadow-sm)]"
        >
            <CardHeader className="pb-3">
                <div className="flex items-start justify-between gap-3">
                    <div className="flex items-start gap-3">
                        <span className="flex h-9 w-9 shrink-0 items-center justify-center rounded-lg bg-[var(--accent-subtle)] text-[var(--accent-fg)]">
                            <Rocket className="h-4.5 w-4.5" />
                        </span>
                        <div>
                            <div className="flex flex-wrap items-center gap-2">
                                <CardTitle className="text-base">{t('onboarding.title')}</CardTitle>
                                <span
                                    data-testid="onboarding-progress-badge"
                                    className="rounded-full bg-[var(--accent-subtle)] px-2 py-0.5 text-[11px] font-semibold text-[var(--accent-fg)]"
                                >
                                    {t('onboarding.progress', {
                                        completed: onboarding.completedCount,
                                        total: onboarding.totalCount,
                                    })}
                                </span>
                            </div>
                            <CardDescription className="mt-0.5 text-xs">{t('onboarding.subtitle')}</CardDescription>
                        </div>
                    </div>

                    <Button
                        type="button"
                        variant="ghost"
                        size="sm"
                        disabled={dismissing}
                        onClick={handleDismiss}
                        data-testid="onboarding-dismiss-btn"
                        aria-label={t('onboarding.dismiss')}
                        className="h-7 gap-1 px-2 text-xs text-[var(--text-muted)]"
                    >
                        <X className="h-3.5 w-3.5" />
                        <span className="hidden sm:inline">{t('onboarding.dismiss')}</span>
                    </Button>
                </div>

                <div className="mt-3 h-1.5 w-full overflow-hidden rounded-full bg-[var(--bg-subtle)]">
                    <div
                        className="h-full rounded-full bg-[var(--accent-primary)] transition-all duration-300"
                        style={{ width: `${percent}%` }}
                    />
                </div>
            </CardHeader>

            <CardContent className="pt-1">
                <div className="grid gap-2 sm:grid-cols-2 lg:grid-cols-5">
                    {onboarding.items.map((item) => {
                        const copy = STEP_COPY_KEYS[item.key];
                        const isBusy = pendingStep === item.key;

                        return (
                            <div
                                key={item.key}
                                data-testid={`onboarding-step-${item.key}`}
                                className={`flex flex-col justify-between rounded-lg border p-3 transition-colors ${
                                    item.completed
                                        ? 'border-[var(--status-done-fg)]/25 bg-[var(--status-done-bg)]/30'
                                        : 'border-[var(--border-default)] bg-[var(--bg-elevated)] hover:border-[var(--accent-primary)]/50'
                                }`}
                            >
                                <div className="flex items-start gap-2">
                                    <button
                                        type="button"
                                        disabled={isBusy}
                                        onClick={() => handleToggleStep(item.key)}
                                        aria-label={copy ? t(copy.title) : item.key}
                                        data-testid={`onboarding-toggle-${item.key}`}
                                        className="mt-0.5 shrink-0 text-[var(--accent-fg)] transition-transform hover:scale-105 cursor-pointer disabled:opacity-50"
                                    >
                                        {item.completed ? (
                                            <CheckCircle2 className="h-4.5 w-4.5 text-[var(--status-done-fg)]" />
                                        ) : (
                                            <Circle className="h-4.5 w-4.5 text-[var(--text-muted)]" />
                                        )}
                                    </button>
                                    <div className="min-w-0 flex-1">
                                        <p
                                            className={`text-xs font-semibold leading-snug ${
                                                item.completed
                                                    ? 'text-[var(--text-secondary)] line-through'
                                                    : 'text-[var(--text-primary)]'
                                            }`}
                                        >
                                            {copy ? t(copy.title) : item.key}
                                        </p>
                                        <p className="mt-1 line-clamp-2 text-[11px] leading-relaxed text-[var(--text-muted)]">
                                            {copy ? t(copy.desc) : ''}
                                        </p>
                                    </div>
                                </div>

                                <div className="mt-2.5 flex justify-end">
                                    <Link
                                        href={item.href}
                                        className="inline-flex items-center gap-1 text-[11px] font-semibold text-[var(--accent-fg)] hover:underline"
                                    >
                                        <span>{item.completed ? t('common.edit') : t('common.next')}</span>
                                        <ArrowRight className="h-3 w-3" />
                                    </Link>
                                </div>
                            </div>
                        );
                    })}
                </div>
            </CardContent>
        </Card>
    );
}
