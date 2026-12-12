import { Head, router } from '@inertiajs/react';
import { Check, KeyRound, ShieldAlert, X } from 'lucide-react';
import { useState } from 'react';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Separator } from '@/components/ui/separator';
import { useTranslation } from '@/i18n';
import { AuthLayout } from '@/layouts/AuthLayout';
import type { OauthConsentAppDto } from '@/types/integrations';

export default function OAuthConsent({
    app,
    scopes = [],
    redirectUri,
    redirect_uri,
    state = null,
    codeChallenge = null,
    code_challenge = null,
    codeChallengeMethod = null,
    code_challenge_method = null,
}: {
    app: OauthConsentAppDto;
    scopes?: string[];
    redirectUri?: string;
    redirect_uri?: string;
    state?: string | null;
    codeChallenge?: string | null;
    code_challenge?: string | null;
    codeChallengeMethod?: string | null;
    code_challenge_method?: string | null;
}) {
    const { t } = useTranslation();
    const [submitting, setSubmitting] = useState<'approve' | 'deny' | null>(null);

    const resolvedRedirectUri = redirectUri ?? redirect_uri ?? '';
    const resolvedChallenge = codeChallenge ?? code_challenge ?? null;
    const resolvedChallengeMethod = codeChallengeMethod ?? code_challenge_method ?? null;

    const submitDecision = (decision: 'approve' | 'deny') => {
        setSubmitting(decision);
        router.post(
            '/oauth/authorize',
            {
                client_id: app.client_id,
                redirect_uri: resolvedRedirectUri,
                scope: scopes.join(' '),
                scopes,
                state,
                code_challenge: resolvedChallenge,
                code_challenge_method: resolvedChallengeMethod,
                decision,
                approve: decision === 'approve',
            },
            {
                onFinish: () => setSubmitting(null),
            },
        );
    };

    const scopeLabel = (scope: string): string => {
        switch (scope) {
            case 'read:user':
                return t('integrations.oauth.scopes.read:user');
            case 'read:projects':
                return t('integrations.oauth.scopes.read:projects');
            case 'write:projects':
                return t('integrations.oauth.scopes.write:projects');
            case 'read:issues':
                return t('integrations.oauth.scopes.read:issues');
            case 'write:issues':
                return t('integrations.oauth.scopes.write:issues');
            case 'offline_access':
                return t('integrations.oauth.scopes.offline_access');
            default:
                return scope;
        }
    };

    return (
        <AuthLayout>
            <Head title={t('auth.oauthConsentTitle')} />
            <div className="space-y-5" data-testid="oauth-consent-page">
                <div className="space-y-2 text-center">
                    <div className="mx-auto flex h-11 w-11 items-center justify-center rounded-full bg-[var(--accent-subtle)] text-[var(--accent-fg)]">
                        <KeyRound className="h-5 w-5" />
                    </div>
                    <h1 className="text-xl font-bold tracking-tight text-[var(--text-primary)]">
                        {t('auth.oauthConsentTitle')}
                    </h1>
                    <p className="text-sm text-[var(--text-muted)]">
                        {t('auth.oauthConsentSubtitle', { app: app.name })}
                    </p>
                </div>

                <div className="rounded-lg border border-[var(--border-default)] bg-[var(--bg-surface)] p-3.5 space-y-2 text-xs">
                    <div className="flex items-center justify-between gap-2">
                        <span className="font-semibold text-[var(--text-primary)]">{app.name}</span>
                        <Badge variant="outline" className="font-mono text-[10px]">
                            {app.client_id}
                        </Badge>
                    </div>
                    {app.description && <p className="text-[var(--text-muted)]">{app.description}</p>}
                </div>

                <div className="space-y-2">
                    <h2 className="text-xs font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                        {t('auth.oauthConsentScopes')}
                    </h2>
                    {scopes.length === 0 ? (
                        <p className="rounded-md border border-[var(--border-subtle)] px-3 py-2 text-xs text-[var(--text-muted)]">
                            {t('auth.oauthConsentNoScopes')}
                        </p>
                    ) : (
                        <ul className="space-y-1.5 rounded-md border border-[var(--border-default)] bg-[var(--bg-surface)] p-3">
                            {scopes.map((sc) => (
                                <li key={sc} className="flex items-center gap-2 text-xs text-[var(--text-primary)]">
                                    <Check className="h-3.5 w-3.5 shrink-0 text-[var(--success-fg)]" />
                                    <span>{scopeLabel(sc)}</span>
                                </li>
                            ))}
                        </ul>
                    )}
                </div>

                <Separator />

                {resolvedRedirectUri && (
                    <div className="rounded-md border border-[var(--border-subtle)] bg-[var(--bg-subtle)] p-2.5 text-[11px] text-[var(--text-muted)] space-y-1">
                        <div className="flex items-center gap-1.5 font-medium text-[var(--text-secondary)]">
                            <ShieldAlert className="h-3.5 w-3.5 shrink-0" />
                            <span>{t('auth.oauthConsentRedirectNotice')}</span>
                        </div>
                        <p className="break-all font-mono text-[var(--text-primary)]">{resolvedRedirectUri}</p>
                    </div>
                )}

                <div className="flex items-center gap-2 pt-1">
                    <Button
                        type="button"
                        variant="outline"
                        className="flex-1"
                        disabled={submitting !== null}
                        onClick={() => submitDecision('deny')}
                        data-testid="oauth-consent-deny-btn"
                    >
                        <X className="mr-1.5 h-4 w-4" />
                        {t('auth.oauthConsentDeny')}
                    </Button>
                    <Button
                        type="button"
                        className="flex-1"
                        disabled={submitting !== null}
                        onClick={() => submitDecision('approve')}
                        data-testid="oauth-consent-approve-btn"
                    >
                        <Check className="mr-1.5 h-4 w-4" />
                        {t('auth.oauthConsentApprove')}
                    </Button>
                </div>
            </div>
        </AuthLayout>
    );
}
