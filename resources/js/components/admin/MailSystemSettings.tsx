import { router, usePage } from '@inertiajs/react';
import { Cloud, FileText, Send, Server, Settings2 } from 'lucide-react';
import { useEffect, useState } from 'react';
import { SettingsGroup, type SettingsOption, SettingsOptions } from '@/components/admin/SettingsParts';
import { SettingsBody, SettingsCard, SettingsField, SettingsSaveBar } from '@/components/settings/SettingsPrimitives';
import { Button } from '@/components/ui/button';
import { Checkbox } from '@/components/ui/checkbox';
import { Input } from '@/components/ui/input';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Textarea } from '@/components/ui/textarea';
import { useTranslation } from '@/i18n';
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

    const drivers: SettingsOption<SystemMailSettingsDto['mail_driver']>[] = [
        {
            value: 'env',
            title: t('systemSettings.mail.driverEnv'),
            description: t('systemSettings.mail.driverEnvDesc', { driver: mail.env_mail_driver }),
            icon: Settings2,
            testId: 'mail-driver-env',
        },
        {
            value: 'smtp',
            title: t('systemSettings.mail.driverSmtp'),
            description: t('systemSettings.mail.driverSmtpDesc'),
            icon: Server,
            testId: 'mail-driver-smtp',
        },
        {
            value: 'resend',
            title: t('systemSettings.mail.driverResend'),
            description: t('systemSettings.mail.driverResendDesc'),
            icon: Cloud,
            testId: 'mail-driver-resend',
        },
        {
            value: 'log',
            title: t('systemSettings.mail.driverLog'),
            description: t('systemSettings.mail.driverLogDesc'),
            icon: FileText,
            testId: 'mail-driver-log',
        },
    ];

    return (
        <div className="space-y-6">
            <form onSubmit={handleSubmit}>
                <SettingsCard>
                    <SettingsOptions
                        label={t('systemSettings.mail.driverTitle')}
                        options={drivers}
                        value={driver}
                        onChange={setDriver}
                        className="border-t-0"
                    />

                    {driver === 'resend' && (
                        <SettingsGroup title={t('systemSettings.mail.driverResend')}>
                            <SettingsField
                                id="mail-resend-key"
                                label={t('systemSettings.mail.resendKeyLabel')}
                                error={errors.mail_resend_api_key}
                            >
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
                                    <label
                                        htmlFor="clear-resend-key"
                                        className="flex cursor-pointer items-center gap-2 py-1 text-xs text-[var(--text-secondary)]"
                                    >
                                        <Checkbox
                                            id="clear-resend-key"
                                            checked={clearResendKey}
                                            onCheckedChange={(checked) => setClearResendKey(Boolean(checked))}
                                        />
                                        {t('systemSettings.mail.clearSavedSecret')}
                                    </label>
                                )}
                            </SettingsField>
                        </SettingsGroup>
                    )}

                    {driver === 'smtp' && (
                        <SettingsGroup title={t('systemSettings.mail.driverSmtp')}>
                            <div className="grid gap-4 sm:grid-cols-[minmax(0,1fr)_7rem_13rem]">
                                <SettingsField
                                    id="smtp-host"
                                    label={t('systemSettings.mail.smtpHostLabel')}
                                    error={errors.mail_smtp_host}
                                >
                                    <Input
                                        id="smtp-host"
                                        value={smtpHost}
                                        onChange={(e) => setSmtpHost(e.target.value)}
                                        placeholder="smtp.example.com"
                                        maxLength={255}
                                    />
                                </SettingsField>
                                <SettingsField
                                    id="smtp-port"
                                    label={t('systemSettings.mail.smtpPortLabel')}
                                    error={errors.mail_smtp_port}
                                >
                                    <Input
                                        id="smtp-port"
                                        type="number"
                                        min={1}
                                        max={65535}
                                        value={smtpPort}
                                        onChange={(e) => setSmtpPort(e.target.value)}
                                    />
                                </SettingsField>
                                <SettingsField
                                    id="smtp-encryption"
                                    label={t('systemSettings.mail.smtpEncryptionLabel')}
                                    hint={smtpEncryption === 'none' && t('systemSettings.mail.smtpNoneHint')}
                                    error={errors.mail_smtp_encryption}
                                >
                                    <Select
                                        value={smtpEncryption}
                                        onValueChange={(value) => setSmtpEncryption(value as typeof smtpEncryption)}
                                    >
                                        <SelectTrigger id="smtp-encryption">
                                            <SelectValue />
                                        </SelectTrigger>
                                        <SelectContent>
                                            <SelectItem value="starttls">STARTTLS (587)</SelectItem>
                                            <SelectItem value="tls">TLS / SMTPS (465)</SelectItem>
                                            <SelectItem value="none">
                                                {t('systemSettings.mail.smtpEncryptionNone')}
                                            </SelectItem>
                                        </SelectContent>
                                    </Select>
                                </SettingsField>
                            </div>

                            <div className="grid gap-4 sm:grid-cols-2">
                                <SettingsField
                                    id="smtp-username"
                                    label={t('systemSettings.mail.smtpUsernameLabel')}
                                    error={errors.mail_smtp_username}
                                >
                                    <Input
                                        id="smtp-username"
                                        value={smtpUsername}
                                        onChange={(e) => setSmtpUsername(e.target.value)}
                                        placeholder="user@example.com"
                                        maxLength={255}
                                    />
                                </SettingsField>
                                <SettingsField
                                    id="smtp-password"
                                    label={t('systemSettings.mail.smtpPasswordLabel')}
                                    error={errors.mail_smtp_password}
                                >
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
                                    {mail.has_smtp_password && (
                                        <label
                                            htmlFor="clear-smtp-password"
                                            className="flex cursor-pointer items-center gap-2 py-1 text-xs text-[var(--text-secondary)]"
                                        >
                                            <Checkbox
                                                id="clear-smtp-password"
                                                checked={clearSmtpPassword}
                                                onCheckedChange={(checked) => setClearSmtpPassword(Boolean(checked))}
                                            />
                                            {t('systemSettings.mail.clearSavedSecret')}
                                        </label>
                                    )}
                                </SettingsField>
                            </div>

                            {smtpEncryption !== 'none' && (
                                <SettingsField
                                    id="smtp-custom-ca"
                                    label={t('systemSettings.mail.smtpCustomCaLabel')}
                                    hint={t('systemSettings.mail.smtpCustomCaHint')}
                                    error={errors.mail_smtp_custom_ca_pem}
                                >
                                    <Textarea
                                        id="smtp-custom-ca"
                                        rows={4}
                                        value={smtpCustomCa}
                                        onChange={(e) => setSmtpCustomCa(e.target.value)}
                                        placeholder="-----BEGIN CERTIFICATE-----"
                                        className="font-mono text-xs"
                                        spellCheck={false}
                                    />
                                </SettingsField>
                            )}
                        </SettingsGroup>
                    )}

                    <SettingsBody className="grid gap-4 space-y-0 border-t border-[var(--border-subtle)] pt-4 sm:grid-cols-2">
                        <SettingsField
                            id="mail-from-address"
                            label={t('systemSettings.mail.fromAddressLabel')}
                            error={errors.mail_from_address}
                        >
                            <Input
                                id="mail-from-address"
                                type="email"
                                value={fromAddress}
                                onChange={(e) => setFromAddress(e.target.value)}
                                placeholder={mail.env_from_address}
                                maxLength={255}
                            />
                        </SettingsField>
                        <SettingsField
                            id="mail-from-name"
                            label={t('systemSettings.mail.fromNameLabel')}
                            error={errors.mail_from_name}
                        >
                            <Input
                                id="mail-from-name"
                                value={fromName}
                                onChange={(e) => setFromName(e.target.value)}
                                placeholder={page.props?.appName || 'Compasify'}
                                maxLength={120}
                            />
                        </SettingsField>
                    </SettingsBody>

                    <SettingsSaveBar
                        dirty={isDirty}
                        processing={saving}
                        onDiscard={resetForm}
                        data-testid="save-mail-settings"
                    />
                </SettingsCard>
            </form>

            <SettingsCard title={t('systemSettings.mail.testMailTitle')}>
                <SettingsBody>
                    <SettingsField
                        id="test-mail-to"
                        label={t('systemSettings.mail.testMailRecipientLabel')}
                        hint={isDirty && t('systemSettings.mail.saveBeforeTestHint')}
                    >
                        <div className="flex flex-col gap-3 sm:flex-row">
                            <Input
                                id="test-mail-to"
                                type="email"
                                value={testRecipient}
                                onChange={(e) => setTestRecipient(e.target.value)}
                                placeholder={adminEmail || 'admin@example.com'}
                                className="sm:flex-1"
                            />
                            <Button
                                type="button"
                                variant="outline"
                                onClick={handleSendTest}
                                disabled={sendingTest || isDirty}
                                data-testid="send-test-mail"
                            >
                                <Send className="size-3.5" />
                                {sendingTest ? t('common.saving') : t('systemSettings.mail.sendTestButton')}
                            </Button>
                        </div>
                    </SettingsField>
                </SettingsBody>
            </SettingsCard>
        </div>
    );
}
