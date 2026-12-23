import { router, usePage } from '@inertiajs/react';
import { Check, Cloud, FileText, Mail, Send, Server, Settings2 } from 'lucide-react';
import { useEffect, useState } from 'react';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { Checkbox } from '@/components/ui/checkbox';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Textarea } from '@/components/ui/textarea';
import { useTranslation } from '@/i18n';
import { cn } from '@/lib/utils';
import type { SharedPageProps } from '@/types/auth';

export interface SystemMailSettingsDto {
    mail_driver: 'env' | 'log' | 'resend' | 'smtp';
    mail_from_address: string | null;
    mail_from_name: string | null;
    has_resend_api_key: boolean;
    mail_smtp_host: string | null;
    mail_smtp_port: number;
    mail_smtp_username: string | null;
    has_smtp_password: boolean;
    mail_smtp_encryption: 'starttls' | 'tls' | 'none';
    mail_smtp_custom_ca_pem: string | null;
    env_mail_driver: string;
    env_from_address: string;
}

export function MailSystemSettings({ mail }: { mail: SystemMailSettingsDto }) {
    const { t } = useTranslation();
    const page = usePage<SharedPageProps>();
    const adminEmail = page.props?.auth?.user?.email ?? '';

    const [driver, setDriver] = useState<'env' | 'log' | 'resend' | 'smtp'>(mail.mail_driver || 'env');
    const [fromAddress, setFromAddress] = useState(mail.mail_from_address ?? '');
    const [fromName, setFromName] = useState(mail.mail_from_name ?? '');
    const [resendKey, setResendKey] = useState('');
    const [clearResendKey, setClearResendKey] = useState(false);

    const [smtpHost, setSmtpHost] = useState(mail.mail_smtp_host ?? '');
    const [smtpPort, setSmtpPort] = useState(String(mail.mail_smtp_port || 587));
    const [smtpUsername, setSmtpUsername] = useState(mail.mail_smtp_username ?? '');
    const [smtpPassword, setSmtpPassword] = useState('');
    const [clearSmtpPassword, setClearSmtpPassword] = useState(false);
    const [smtpEncryption, setSmtpEncryption] = useState<'starttls' | 'tls' | 'none'>(
        mail.mail_smtp_encryption || 'starttls',
    );
    const [smtpCustomCa, setSmtpCustomCa] = useState(mail.mail_smtp_custom_ca_pem ?? '');

    const [testRecipient, setTestRecipient] = useState(adminEmail);
    const [sendingTest, setSendingTest] = useState(false);
    const [saving, setSaving] = useState(false);
    const [errors, setErrors] = useState<Record<string, string>>({});

    useEffect(() => {
        setDriver(mail.mail_driver || 'env');
        setFromAddress(mail.mail_from_address ?? '');
        setFromName(mail.mail_from_name ?? '');
        setSmtpHost(mail.mail_smtp_host ?? '');
        setSmtpPort(String(mail.mail_smtp_port || 587));
        setSmtpUsername(mail.mail_smtp_username ?? '');
        setSmtpEncryption(mail.mail_smtp_encryption || 'starttls');
        setSmtpCustomCa(mail.mail_smtp_custom_ca_pem ?? '');
    }, [mail]);

    const parsedPort = Number.parseInt(smtpPort, 10);
    const isDirty =
        driver !== (mail.mail_driver || 'env') ||
        fromAddress !== (mail.mail_from_address ?? '') ||
        fromName !== (mail.mail_from_name ?? '') ||
        resendKey.trim() !== '' ||
        clearResendKey ||
        smtpHost !== (mail.mail_smtp_host ?? '') ||
        (Number.isFinite(parsedPort) ? parsedPort : 587) !== (mail.mail_smtp_port || 587) ||
        smtpUsername !== (mail.mail_smtp_username ?? '') ||
        smtpPassword.trim() !== '' ||
        clearSmtpPassword ||
        smtpEncryption !== (mail.mail_smtp_encryption || 'starttls') ||
        smtpCustomCa !== (mail.mail_smtp_custom_ca_pem ?? '');

    function resetForm() {
        setDriver(mail.mail_driver || 'env');
        setFromAddress(mail.mail_from_address ?? '');
        setFromName(mail.mail_from_name ?? '');
        setResendKey('');
        setClearResendKey(false);
        setSmtpHost(mail.mail_smtp_host ?? '');
        setSmtpPort(String(mail.mail_smtp_port || 587));
        setSmtpUsername(mail.mail_smtp_username ?? '');
        setSmtpPassword('');
        setClearSmtpPassword(false);
        setSmtpEncryption(mail.mail_smtp_encryption || 'starttls');
        setSmtpCustomCa(mail.mail_smtp_custom_ca_pem ?? '');
        setErrors({});
    }

    function handleSubmit(event: React.FormEvent) {
        event.preventDefault();
        setErrors({});

        const payload: Record<string, unknown> = {
            mail_driver: driver,
            mail_from_address: fromAddress.trim() || null,
            mail_from_name: fromName.trim() || null,
        };

        if (driver === 'resend') {
            if (clearResendKey) {
                payload.clear_mail_resend_api_key = true;
            } else if (resendKey.trim() !== '') {
                payload.mail_resend_api_key = resendKey.trim();
            }
        }

        if (driver === 'smtp') {
            payload.mail_smtp_host = smtpHost.trim() || null;
            payload.mail_smtp_port = Number.isFinite(parsedPort) ? parsedPort : 587;
            payload.mail_smtp_username = smtpUsername.trim() || null;
            payload.mail_smtp_encryption = smtpEncryption;
            payload.mail_smtp_custom_ca_pem = smtpCustomCa.trim() || null;
            if (clearSmtpPassword) {
                payload.clear_mail_smtp_password = true;
            } else if (smtpPassword.trim() !== '') {
                payload.mail_smtp_password = smtpPassword.trim();
            }
        }

        setSaving(true);
        router.patch('/admin/system-settings', payload as never, {
            preserveScroll: true,
            preserveState: true,
            onError: (errs) => setErrors(errs),
            onSuccess: () => {
                setResendKey('');
                setClearResendKey(false);
                setSmtpPassword('');
                setClearSmtpPassword(false);
            },
            onFinish: () => setSaving(false),
        });
    }

    function handleSendTest() {
        setSendingTest(true);
        router.post('/admin/system-settings/test-mail', { to: testRecipient.trim() || adminEmail } as never, {
            preserveScroll: true,
            preserveState: true,
            onFinish: () => setSendingTest(false),
        });
    }

    const drivers: {
        value: 'env' | 'log' | 'resend' | 'smtp';
        title: string;
        description: string;
        icon: typeof Mail;
    }[] = [
        {
            value: 'env',
            title: t('systemSettings.mail.driverEnv'),
            description: t('systemSettings.mail.driverEnvDesc', { driver: mail.env_mail_driver }),
            icon: Settings2,
        },
        {
            value: 'smtp',
            title: t('systemSettings.mail.driverSmtp'),
            description: t('systemSettings.mail.driverSmtpDesc'),
            icon: Server,
        },
        {
            value: 'resend',
            title: t('systemSettings.mail.driverResend'),
            description: t('systemSettings.mail.driverResendDesc'),
            icon: Cloud,
        },
        {
            value: 'log',
            title: t('systemSettings.mail.driverLog'),
            description: t('systemSettings.mail.driverLogDesc'),
            icon: FileText,
        },
    ];

    const selectClass =
        'flex h-9 w-full rounded-md border border-[var(--border-default)] bg-[var(--bg-canvas)] px-3 py-1 text-sm text-[var(--text-primary)] shadow-2xs focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)]';

    return (
        <div className="space-y-6">
            <form onSubmit={handleSubmit} className="space-y-6">
                <Card>
                    <CardHeader>
                        <CardTitle className="flex items-center gap-2 text-base">
                            <Mail className="size-4 text-[var(--accent-fg)]" />
                            <span>{t('systemSettings.mail.driverTitle')}</span>
                        </CardTitle>
                        <CardDescription>{t('systemSettings.mail.driverDesc')}</CardDescription>
                    </CardHeader>
                    <CardContent className="space-y-4">
                        <div className="grid gap-3 sm:grid-cols-2">
                            {drivers.map((item) => {
                                const Icon = item.icon;
                                const selected = driver === item.value;
                                return (
                                    <button
                                        key={item.value}
                                        type="button"
                                        role="radio"
                                        aria-checked={selected}
                                        data-testid={`mail-driver-${item.value}`}
                                        onClick={() => setDriver(item.value)}
                                        className={cn(
                                            'flex flex-col items-start gap-2 rounded-lg border p-3.5 text-left transition-all cursor-pointer',
                                            selected
                                                ? 'border-[var(--accent-primary)] bg-[var(--accent-subtle)]/60 ring-1 ring-[var(--accent-primary)]/30'
                                                : 'border-[var(--border-default)] bg-[var(--bg-surface)]/50 hover:border-[var(--border-strong)] hover:bg-[var(--bg-hover)]/40',
                                        )}
                                    >
                                        <div className="flex w-full items-center justify-between gap-2">
                                            <div className="flex items-center gap-2">
                                                <div
                                                    className={cn(
                                                        'flex size-7 items-center justify-center rounded-md',
                                                        selected
                                                            ? 'bg-[var(--accent-primary)] text-white'
                                                            : 'bg-[var(--bg-subtle)] text-[var(--text-muted)]',
                                                    )}
                                                >
                                                    <Icon className="size-4" />
                                                </div>
                                                <span className="text-sm font-semibold text-[var(--text-primary)]">
                                                    {item.title}
                                                </span>
                                            </div>
                                            <span
                                                className={cn(
                                                    'flex size-4 items-center justify-center rounded-full border',
                                                    selected
                                                        ? 'border-[var(--accent-primary)] bg-[var(--accent-primary)] text-white'
                                                        : 'border-[var(--border-strong)] bg-[var(--bg-canvas)]',
                                                )}
                                            >
                                                {selected && <Check className="size-2.5 stroke-[3]" />}
                                            </span>
                                        </div>
                                        <p className="text-xs leading-relaxed text-[var(--text-muted)]">
                                            {item.description}
                                        </p>
                                    </button>
                                );
                            })}
                        </div>

                        <div className="grid gap-4 pt-2 sm:grid-cols-2">
                            <div className="space-y-1.5">
                                <Label htmlFor="mail-from-address">{t('systemSettings.mail.fromAddressLabel')}</Label>
                                <Input
                                    id="mail-from-address"
                                    type="email"
                                    value={fromAddress}
                                    onChange={(e) => setFromAddress(e.target.value)}
                                    placeholder={mail.env_from_address}
                                    maxLength={255}
                                />
                                {errors.mail_from_address && (
                                    <p className="text-xs text-[var(--danger-fg)]">{errors.mail_from_address}</p>
                                )}
                            </div>
                            <div className="space-y-1.5">
                                <Label htmlFor="mail-from-name">{t('systemSettings.mail.fromNameLabel')}</Label>
                                <Input
                                    id="mail-from-name"
                                    value={fromName}
                                    onChange={(e) => setFromName(e.target.value)}
                                    placeholder={page.props?.appName || 'Compasify'}
                                    maxLength={120}
                                />
                                {errors.mail_from_name && (
                                    <p className="text-xs text-[var(--danger-fg)]">{errors.mail_from_name}</p>
                                )}
                            </div>
                        </div>

                        {driver === 'resend' && (
                            <div className="space-y-3 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-4">
                                <div className="flex items-center justify-between gap-2">
                                    <Label htmlFor="mail-resend-key" className="text-sm font-medium">
                                        {t('systemSettings.mail.resendKeyLabel')}
                                    </Label>
                                    {mail.has_resend_api_key && (
                                        <Badge variant="outline">{t('systemSettings.mail.secretSavedBadge')}</Badge>
                                    )}
                                </div>
                                <Input
                                    id="mail-resend-key"
                                    type="password"
                                    autoComplete="new-password"
                                    value={resendKey}
                                    onChange={(e) => {
                                        setResendKey(e.target.value);
                                        if (e.target.value) setClearResendKey(false);
                                    }}
                                    placeholder={
                                        mail.has_resend_api_key
                                            ? t('systemSettings.storage.s3SecretSavedPlaceholder')
                                            : 're_...'
                                    }
                                />
                                {mail.has_resend_api_key && (
                                    <div className="flex items-center gap-2">
                                        <Checkbox
                                            id="clear-resend-key"
                                            checked={clearResendKey}
                                            onCheckedChange={(checked) => setClearResendKey(Boolean(checked))}
                                        />
                                        <Label
                                            htmlFor="clear-resend-key"
                                            className="text-xs font-normal cursor-pointer"
                                        >
                                            {t('systemSettings.mail.clearSavedSecret')}
                                        </Label>
                                    </div>
                                )}
                            </div>
                        )}

                        {driver === 'smtp' && (
                            <div className="space-y-4 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-4">
                                <div className="grid gap-4 sm:grid-cols-3">
                                    <div className="space-y-1.5 sm:col-span-2">
                                        <Label htmlFor="smtp-host">{t('systemSettings.mail.smtpHostLabel')}</Label>
                                        <Input
                                            id="smtp-host"
                                            value={smtpHost}
                                            onChange={(e) => setSmtpHost(e.target.value)}
                                            placeholder="smtp.example.com"
                                            maxLength={255}
                                        />
                                    </div>
                                    <div className="space-y-1.5">
                                        <Label htmlFor="smtp-port">{t('systemSettings.mail.smtpPortLabel')}</Label>
                                        <Input
                                            id="smtp-port"
                                            type="number"
                                            min={1}
                                            max={65535}
                                            value={smtpPort}
                                            onChange={(e) => setSmtpPort(e.target.value)}
                                        />
                                        {errors.mail_smtp_port && (
                                            <p className="text-xs text-[var(--danger-fg)]">{errors.mail_smtp_port}</p>
                                        )}
                                    </div>
                                </div>

                                <div className="grid gap-4 sm:grid-cols-3">
                                    <div className="space-y-1.5">
                                        <Label htmlFor="smtp-encryption">
                                            {t('systemSettings.mail.smtpEncryptionLabel')}
                                        </Label>
                                        <select
                                            id="smtp-encryption"
                                            value={smtpEncryption}
                                            onChange={(e) =>
                                                setSmtpEncryption(e.target.value as 'starttls' | 'tls' | 'none')
                                            }
                                            className={selectClass}
                                        >
                                            <option value="starttls">STARTTLS (587)</option>
                                            <option value="tls">TLS / SMTPS (465)</option>
                                            <option value="none">None (25 / local)</option>
                                        </select>
                                        {smtpEncryption === 'none' && (
                                            <p className="text-xs text-[var(--text-muted)]">
                                                {t('systemSettings.mail.smtpNoneHint')}
                                            </p>
                                        )}
                                        {errors.mail_smtp_encryption && (
                                            <p className="text-xs text-[var(--danger-fg)]">
                                                {errors.mail_smtp_encryption}
                                            </p>
                                        )}
                                    </div>
                                    <div className="space-y-1.5">
                                        <Label htmlFor="smtp-username">
                                            {t('systemSettings.mail.smtpUsernameLabel')}
                                        </Label>
                                        <Input
                                            id="smtp-username"
                                            value={smtpUsername}
                                            onChange={(e) => setSmtpUsername(e.target.value)}
                                            placeholder="user@example.com"
                                            maxLength={255}
                                        />
                                    </div>
                                    <div className="space-y-1.5">
                                        <div className="flex items-center justify-between gap-2">
                                            <Label htmlFor="smtp-password">
                                                {t('systemSettings.mail.smtpPasswordLabel')}
                                            </Label>
                                            {mail.has_smtp_password && (
                                                <Badge variant="outline" className="text-[10px]">
                                                    {t('systemSettings.mail.secretSavedBadge')}
                                                </Badge>
                                            )}
                                        </div>
                                        <Input
                                            id="smtp-password"
                                            type="password"
                                            autoComplete="new-password"
                                            value={smtpPassword}
                                            onChange={(e) => {
                                                setSmtpPassword(e.target.value);
                                                if (e.target.value) setClearSmtpPassword(false);
                                            }}
                                            placeholder={
                                                mail.has_smtp_password
                                                    ? t('systemSettings.storage.s3SecretSavedPlaceholder')
                                                    : '••••••••'
                                            }
                                        />
                                    </div>
                                </div>

                                {smtpEncryption !== 'none' && (
                                    <div className="space-y-1.5">
                                        <Label htmlFor="smtp-custom-ca">
                                            {t('systemSettings.mail.smtpCustomCaLabel')}
                                        </Label>
                                        <Textarea
                                            id="smtp-custom-ca"
                                            rows={4}
                                            value={smtpCustomCa}
                                            onChange={(e) => setSmtpCustomCa(e.target.value)}
                                            placeholder="-----BEGIN CERTIFICATE-----"
                                            className="font-mono text-xs"
                                            spellCheck={false}
                                        />
                                        <p className="text-xs text-[var(--text-muted)]">
                                            {t('systemSettings.mail.smtpCustomCaHint')}
                                        </p>
                                        {errors.mail_smtp_custom_ca_pem && (
                                            <p className="text-xs text-[var(--danger-fg)]">
                                                {errors.mail_smtp_custom_ca_pem}
                                            </p>
                                        )}
                                    </div>
                                )}

                                {mail.has_smtp_password && (
                                    <div className="flex items-center gap-2">
                                        <Checkbox
                                            id="clear-smtp-password"
                                            checked={clearSmtpPassword}
                                            onCheckedChange={(checked) => setClearSmtpPassword(Boolean(checked))}
                                        />
                                        <Label
                                            htmlFor="clear-smtp-password"
                                            className="text-xs font-normal cursor-pointer"
                                        >
                                            {t('systemSettings.mail.clearSavedSecret')}
                                        </Label>
                                    </div>
                                )}
                            </div>
                        )}
                    </CardContent>

                    <div className="flex flex-wrap items-center justify-between gap-3 rounded-b-lg border-t border-[var(--border-subtle)] bg-[var(--bg-surface)]/60 px-5 py-3">
                        <span className="text-xs text-[var(--text-muted)]">
                            {isDirty ? t('systemSettings.actions.unsavedHint') : '\u00A0'}
                        </span>
                        <div className="flex items-center gap-2">
                            {isDirty && (
                                <Button type="button" size="sm" variant="ghost" onClick={resetForm} disabled={saving}>
                                    {t('systemSettings.actions.discard')}
                                </Button>
                            )}
                            <Button
                                type="submit"
                                size="sm"
                                disabled={saving || !isDirty}
                                data-testid="save-mail-settings"
                            >
                                {saving ? t('common.saving') : t('common.save')}
                            </Button>
                        </div>
                    </div>
                </Card>
            </form>

            <Card>
                <CardHeader>
                    <CardTitle className="flex items-center gap-2 text-base">
                        <Send className="size-4 text-[var(--accent-fg)]" />
                        <span>{t('systemSettings.mail.testMailTitle')}</span>
                    </CardTitle>
                    <CardDescription>{t('systemSettings.mail.testMailDesc')}</CardDescription>
                </CardHeader>
                <CardContent>
                    <div className="flex flex-col gap-3 sm:flex-row sm:items-end">
                        <div className="flex-1 space-y-1.5">
                            <Label htmlFor="test-mail-to">{t('systemSettings.mail.testMailRecipientLabel')}</Label>
                            <Input
                                id="test-mail-to"
                                type="email"
                                value={testRecipient}
                                onChange={(e) => setTestRecipient(e.target.value)}
                                placeholder={adminEmail || 'admin@example.com'}
                            />
                        </div>
                        <Button
                            type="button"
                            variant="outline"
                            onClick={handleSendTest}
                            disabled={sendingTest || isDirty}
                            data-testid="send-test-mail"
                        >
                            <Send className="size-3.5" />
                            <span>{sendingTest ? t('common.saving') : t('systemSettings.mail.sendTestButton')}</span>
                        </Button>
                    </div>
                    {isDirty && (
                        <p className="mt-2 text-xs text-[var(--text-muted)]">
                            {t('systemSettings.mail.saveBeforeTestHint')}
                        </p>
                    )}
                </CardContent>
            </Card>
        </div>
    );
}
