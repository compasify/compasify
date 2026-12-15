import { router } from '@inertiajs/react';
import { Check, Cloud, Gauge, HardDrive, Server } from 'lucide-react';
import { useState } from 'react';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { Checkbox } from '@/components/ui/checkbox';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Switch } from '@/components/ui/switch';
import { useTranslation } from '@/i18n';
import { cn } from '@/lib/utils';

export interface SystemStorageSettingsDto {
    storage_driver: string;
    s3_endpoint: string | null;
    s3_bucket: string | null;
    s3_region: string;
    s3_access_key_id: string | null;
    has_s3_secret: boolean;
    s3_use_path_style: boolean;
    s3_public_url: string | null;
    max_upload_file_bytes: number;
    default_org_storage_quota_bytes: number;
}

const BYTES_PER_MB = 1024 * 1024;

function bytesToMbInput(bytes: number): string {
    if (!Number.isFinite(bytes) || bytes <= 0) return '0';
    return String(Math.round(bytes / BYTES_PER_MB));
}

function mbInputToBytes(raw: string): number {
    const parsed = Number.parseFloat(raw.trim());
    if (!Number.isFinite(parsed) || parsed <= 0) return 0;
    return Math.round(parsed * BYTES_PER_MB);
}

function formatStorageSize(mbRaw: string, unlimitedLabel: string): string {
    const mb = Number.parseFloat(mbRaw.trim());
    if (!Number.isFinite(mb) || mb <= 0) return unlimitedLabel;
    if (mb >= 1024) {
        const gb = mb / 1024;
        return `${Number.isInteger(gb) ? gb : gb.toFixed(1)} GB`;
    }
    return `${Math.round(mb)} MB`;
}

export function StorageSystemSettings({ storage }: { storage: SystemStorageSettingsDto }) {
    const { t } = useTranslation();

    const initialDriver = storage.storage_driver === 's3' ? 's3' : 'local';
    const initialMaxUploadMb = bytesToMbInput(storage.max_upload_file_bytes);
    const initialDefaultQuotaMb = bytesToMbInput(storage.default_org_storage_quota_bytes);

    const [driver, setDriver] = useState<'local' | 's3'>(initialDriver);
    const [endpoint, setEndpoint] = useState(storage.s3_endpoint ?? '');
    const [bucket, setBucket] = useState(storage.s3_bucket ?? '');
    const [region, setRegion] = useState(storage.s3_region || 'us-east-1');
    const [accessKeyId, setAccessKeyId] = useState(storage.s3_access_key_id ?? '');
    const [secretAccessKey, setSecretAccessKey] = useState('');
    const [clearSecret, setClearSecret] = useState(false);
    const [usePathStyle, setUsePathStyle] = useState(storage.s3_use_path_style);
    const [publicUrl, setPublicUrl] = useState(storage.s3_public_url ?? '');
    const [maxUploadMb, setMaxUploadMb] = useState(initialMaxUploadMb);
    const [defaultQuotaMb, setDefaultQuotaMb] = useState(initialDefaultQuotaMb);
    const [saving, setSaving] = useState(false);
    const [errors, setErrors] = useState<Record<string, string>>({});

    const isDirty =
        driver !== initialDriver ||
        endpoint !== (storage.s3_endpoint ?? '') ||
        bucket !== (storage.s3_bucket ?? '') ||
        region !== (storage.s3_region || 'us-east-1') ||
        accessKeyId !== (storage.s3_access_key_id ?? '') ||
        secretAccessKey.trim() !== '' ||
        clearSecret ||
        usePathStyle !== storage.s3_use_path_style ||
        publicUrl !== (storage.s3_public_url ?? '') ||
        maxUploadMb !== initialMaxUploadMb ||
        defaultQuotaMb !== initialDefaultQuotaMb;

    function resetForm() {
        setDriver(initialDriver);
        setEndpoint(storage.s3_endpoint ?? '');
        setBucket(storage.s3_bucket ?? '');
        setRegion(storage.s3_region || 'us-east-1');
        setAccessKeyId(storage.s3_access_key_id ?? '');
        setSecretAccessKey('');
        setClearSecret(false);
        setUsePathStyle(storage.s3_use_path_style);
        setPublicUrl(storage.s3_public_url ?? '');
        setMaxUploadMb(initialMaxUploadMb);
        setDefaultQuotaMb(initialDefaultQuotaMb);
        setErrors({});
    }

    function handleSubmit(event: React.FormEvent) {
        event.preventDefault();
        setErrors({});

        const payload: Record<string, unknown> = {
            storage_driver: driver,
            max_upload_file_bytes: mbInputToBytes(maxUploadMb),
            default_org_storage_quota_bytes: mbInputToBytes(defaultQuotaMb),
        };

        if (driver === 's3') {
            payload.s3_endpoint = endpoint.trim() || null;
            payload.s3_bucket = bucket.trim() || null;
            payload.s3_region = region.trim() || 'us-east-1';
            payload.s3_access_key_id = accessKeyId.trim() || null;
            payload.s3_use_path_style = usePathStyle;
            payload.s3_public_url = publicUrl.trim() || null;

            if (clearSecret) {
                payload.s3_secret_access_key = null;
            } else if (secretAccessKey.trim() !== '') {
                payload.s3_secret_access_key = secretAccessKey.trim();
            }
        }

        setSaving(true);
        router.patch('/admin/system-settings', payload as never, {
            preserveScroll: true,
            preserveState: true,
            onError: (errs) => setErrors(errs),
            onSuccess: () => {
                setSecretAccessKey('');
                setClearSecret(false);
            },
            onFinish: () => setSaving(false),
        });
    }

    const drivers: {
        value: 'local' | 's3';
        title: string;
        description: string;
        icon: typeof Server;
    }[] = [
        {
            value: 'local',
            title: t('systemSettings.storage.driverLocal'),
            description: t('systemSettings.storage.driverLocalDesc'),
            icon: Server,
        },
        {
            value: 's3',
            title: t('systemSettings.storage.driverS3'),
            description: t('systemSettings.storage.driverS3Desc'),
            icon: Cloud,
        },
    ];

    const unlimitedLabel = t('systemSettings.storage.unlimited');
    const maxUploadFormatted = formatStorageSize(maxUploadMb, unlimitedLabel);
    const defaultQuotaFormatted = formatStorageSize(defaultQuotaMb, unlimitedLabel);

    return (
        <form onSubmit={handleSubmit} className="space-y-6" data-testid="system-storage-settings">
            <Card>
                <CardHeader>
                    <CardTitle className="flex items-center gap-2 text-base">
                        <HardDrive className="size-4 text-[var(--accent-fg)]" />
                        <span>{t('systemSettings.storage.backendTitle')}</span>
                    </CardTitle>
                    <CardDescription>{t('systemSettings.storage.backendDesc')}</CardDescription>
                </CardHeader>

                <CardContent className="space-y-5">
                    <div
                        role="radiogroup"
                        aria-label={t('systemSettings.storage.backendTitle')}
                        className="grid gap-3 sm:grid-cols-2"
                    >
                        {drivers.map((item) => {
                            const Icon = item.icon;
                            const selected = driver === item.value;
                            return (
                                <button
                                    key={item.value}
                                    type="button"
                                    role="radio"
                                    aria-checked={selected}
                                    data-testid={`storage-driver-${item.value}`}
                                    onClick={() => setDriver(item.value)}
                                    className={cn(
                                        'flex flex-col items-start gap-2.5 rounded-lg border p-4 text-left transition-all cursor-pointer focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)]',
                                        selected
                                            ? 'border-[var(--accent-primary)] bg-[var(--accent-subtle)]/60 ring-1 ring-[var(--accent-primary)]/30'
                                            : 'border-[var(--border-default)] bg-[var(--bg-surface)]/50 hover:border-[var(--border-strong)] hover:bg-[var(--bg-hover)]/40',
                                    )}
                                >
                                    <div className="flex w-full items-center justify-between gap-2">
                                        <div
                                            className={cn(
                                                'flex size-8 items-center justify-center rounded-md',
                                                selected
                                                    ? 'bg-[var(--accent-primary)] text-white'
                                                    : 'bg-[var(--bg-subtle)] text-[var(--text-muted)]',
                                            )}
                                        >
                                            <Icon className="size-4" />
                                        </div>
                                        <span
                                            className={cn(
                                                'flex size-4 items-center justify-center rounded-full border transition-colors',
                                                selected
                                                    ? 'border-[var(--accent-primary)] bg-[var(--accent-primary)] text-white'
                                                    : 'border-[var(--border-strong)] bg-[var(--bg-canvas)]',
                                            )}
                                        >
                                            {selected && <Check className="size-2.5 stroke-[3]" />}
                                        </span>
                                    </div>
                                    <div className="space-y-1">
                                        <p className="text-sm font-semibold text-[var(--text-primary)]">{item.title}</p>
                                        <p className="text-xs leading-relaxed text-[var(--text-muted)]">
                                            {item.description}
                                        </p>
                                    </div>
                                </button>
                            );
                        })}
                    </div>

                    {driver === 's3' && (
                        <div className="space-y-4 rounded-lg border border-[var(--border-default)] bg-[var(--bg-surface)] p-4">
                            <div className="flex flex-wrap items-center justify-between gap-2">
                                <div>
                                    <p className="text-sm font-semibold text-[var(--text-primary)]">
                                        {t('systemSettings.storage.s3ConfigTitle')}
                                    </p>
                                    <p className="text-xs text-[var(--text-muted)]">
                                        {t('systemSettings.storage.s3ConfigDesc')}
                                    </p>
                                </div>
                                {storage.has_s3_secret && <Badge variant="success">Secret configured</Badge>}
                            </div>

                            <div className="grid gap-4 sm:grid-cols-2">
                                <div className="space-y-1.5 sm:col-span-2">
                                    <Label htmlFor="s3-endpoint" className="text-xs">
                                        {t('systemSettings.storage.s3Endpoint')}
                                    </Label>
                                    <Input
                                        id="s3-endpoint"
                                        value={endpoint}
                                        onChange={(e) => setEndpoint(e.target.value)}
                                        placeholder={t('systemSettings.storage.s3EndpointPlaceholder')}
                                        className="font-mono text-xs"
                                    />
                                    {errors.s3_endpoint && (
                                        <p className="text-xs text-[var(--danger-fg)]">{errors.s3_endpoint}</p>
                                    )}
                                </div>

                                <div className="space-y-1.5">
                                    <Label htmlFor="s3-bucket" className="text-xs">
                                        {t('systemSettings.storage.s3Bucket')}
                                    </Label>
                                    <Input
                                        id="s3-bucket"
                                        value={bucket}
                                        onChange={(e) => setBucket(e.target.value)}
                                        placeholder={t('systemSettings.storage.s3BucketPlaceholder')}
                                        className="font-mono text-xs"
                                    />
                                    {errors.s3_bucket && (
                                        <p className="text-xs text-[var(--danger-fg)]">{errors.s3_bucket}</p>
                                    )}
                                </div>

                                <div className="space-y-1.5">
                                    <Label htmlFor="s3-region" className="text-xs">
                                        {t('systemSettings.storage.s3Region')}
                                    </Label>
                                    <Input
                                        id="s3-region"
                                        value={region}
                                        onChange={(e) => setRegion(e.target.value)}
                                        placeholder={t('systemSettings.storage.s3RegionPlaceholder')}
                                        className="font-mono text-xs"
                                    />
                                    {errors.s3_region && (
                                        <p className="text-xs text-[var(--danger-fg)]">{errors.s3_region}</p>
                                    )}
                                </div>

                                <div className="space-y-1.5">
                                    <Label htmlFor="s3-access-key" className="text-xs">
                                        {t('systemSettings.storage.s3AccessKeyId')}
                                    </Label>
                                    <Input
                                        id="s3-access-key"
                                        value={accessKeyId}
                                        onChange={(e) => setAccessKeyId(e.target.value)}
                                        placeholder={t('systemSettings.storage.s3AccessKeyPlaceholder')}
                                        className="font-mono text-xs"
                                    />
                                    {errors.s3_access_key_id && (
                                        <p className="text-xs text-[var(--danger-fg)]">{errors.s3_access_key_id}</p>
                                    )}
                                </div>

                                <div className="space-y-1.5">
                                    <Label htmlFor="s3-secret-key" className="text-xs">
                                        {t('systemSettings.storage.s3SecretAccessKey')}
                                    </Label>
                                    <Input
                                        id="s3-secret-key"
                                        type="password"
                                        autoComplete="new-password"
                                        value={secretAccessKey}
                                        disabled={clearSecret}
                                        onChange={(e) => setSecretAccessKey(e.target.value)}
                                        placeholder={
                                            storage.has_s3_secret
                                                ? t('systemSettings.storage.s3SecretSavedPlaceholder')
                                                : t('systemSettings.storage.s3SecretEmptyPlaceholder')
                                        }
                                        className="font-mono text-xs"
                                    />
                                    {storage.has_s3_secret && (
                                        <label className="flex cursor-pointer items-center gap-1.5 pt-1 text-[11px] text-[var(--text-muted)]">
                                            <Checkbox
                                                checked={clearSecret}
                                                onCheckedChange={(v) => setClearSecret(Boolean(v))}
                                            />
                                            <span>{t('systemSocial.clearSecret')}</span>
                                        </label>
                                    )}
                                    {errors.s3_secret_access_key && (
                                        <p className="text-xs text-[var(--danger-fg)]">{errors.s3_secret_access_key}</p>
                                    )}
                                </div>

                                <div className="space-y-1.5 sm:col-span-2">
                                    <Label htmlFor="s3-public-url" className="text-xs">
                                        {t('systemSettings.storage.s3PublicUrl')}
                                    </Label>
                                    <Input
                                        id="s3-public-url"
                                        value={publicUrl}
                                        onChange={(e) => setPublicUrl(e.target.value)}
                                        placeholder={t('systemSettings.storage.s3PublicUrlPlaceholder')}
                                        className="font-mono text-xs"
                                    />
                                    {errors.s3_public_url && (
                                        <p className="text-xs text-[var(--danger-fg)]">{errors.s3_public_url}</p>
                                    )}
                                </div>
                            </div>

                            <div className="flex items-start justify-between gap-4 border-t border-[var(--border-subtle)] pt-3">
                                <div className="space-y-0.5">
                                    <Label htmlFor="s3-path-style" className="text-xs font-medium">
                                        {t('systemSettings.storage.s3PathStyle')}
                                    </Label>
                                    <p className="text-[11px] text-[var(--text-muted)]">
                                        {t('systemSettings.storage.s3PathStyleHelp')}
                                    </p>
                                </div>
                                <Switch id="s3-path-style" checked={usePathStyle} onCheckedChange={setUsePathStyle} />
                            </div>
                        </div>
                    )}
                </CardContent>
            </Card>

            <Card>
                <CardHeader>
                    <CardTitle className="flex items-center gap-2 text-base">
                        <Gauge className="size-4 text-[var(--accent-fg)]" />
                        <span>{t('systemSettings.storage.quotasTitle')}</span>
                    </CardTitle>
                    <CardDescription>{t('systemSettings.storage.quotasDesc')}</CardDescription>
                </CardHeader>

                <CardContent>
                    <div className="grid gap-4 sm:grid-cols-2">
                        <div className="space-y-1.5">
                            <Label htmlFor="max-upload-mb" className="text-xs">
                                {t('systemSettings.storage.maxUploadLabel')}
                            </Label>
                            <Input
                                id="max-upload-mb"
                                type="number"
                                min={0}
                                step={1}
                                value={maxUploadMb}
                                onChange={(e) => setMaxUploadMb(e.target.value)}
                                className="font-mono text-xs"
                            />
                            <p className="text-[11px] text-[var(--text-muted)]">
                                {t('systemSettings.storage.maxUploadHelp').replace('{formatted}', maxUploadFormatted)}
                            </p>
                            {errors.max_upload_file_bytes && (
                                <p className="text-xs text-[var(--danger-fg)]">{errors.max_upload_file_bytes}</p>
                            )}
                        </div>

                        <div className="space-y-1.5">
                            <Label htmlFor="default-quota-mb" className="text-xs">
                                {t('systemSettings.storage.defaultQuotaLabel')}
                            </Label>
                            <Input
                                id="default-quota-mb"
                                type="number"
                                min={0}
                                step={1}
                                value={defaultQuotaMb}
                                onChange={(e) => setDefaultQuotaMb(e.target.value)}
                                className="font-mono text-xs"
                            />
                            <p className="text-[11px] text-[var(--text-muted)]">
                                {t('systemSettings.storage.defaultQuotaHelp').replace(
                                    '{formatted}',
                                    defaultQuotaFormatted,
                                )}
                            </p>
                            {errors.default_org_storage_quota_bytes && (
                                <p className="text-xs text-[var(--danger-fg)]">
                                    {errors.default_org_storage_quota_bytes}
                                </p>
                            )}
                        </div>
                    </div>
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
                        <Button type="submit" size="sm" disabled={saving || !isDirty}>
                            {saving ? t('common.saving') : t('common.save')}
                        </Button>
                    </div>
                </div>
            </Card>
        </form>
    );
}
