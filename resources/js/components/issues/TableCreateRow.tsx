import { router } from '@inertiajs/react';
import { LoaderCircle, Plus, X } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import { IssueTypeIcon } from '@/components/icons/JiraIcons';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Select, SelectContent, SelectItem, SelectTrigger } from '@/components/ui/select';
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip';
import { useTranslation } from '@/i18n';
import { openIssueCreate } from '@/layouts/AppShell';
import type { IssueTypeDto } from '@/types/issue';

interface Props {
    projectId: number;
    issueTypes: IssueTypeDto[];
    disabled: boolean;
    open?: boolean;
    onClose?: () => void;
}

export function TableCreateRow({ projectId, issueTypes, disabled, open: controlledOpen, onClose }: Props) {
    const { t } = useTranslation();
    const types = issueTypes.filter((type) => !type.is_subtask && type.hierarchy_level > 0);
    const [uncontrolledOpen, setUncontrolledOpen] = useState(false);
    const isOpen = controlledOpen ?? uncontrolledOpen;
    const [typeId, setTypeId] = useState<number>();
    const type = types.find((item) => item.id === typeId) ?? types.find((item) => item.slug === 'task') ?? types[0];
    const [summary, setSummary] = useState('');
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState('');
    const inputRef = useRef<HTMLInputElement>(null);

    useEffect(() => {
        if (isOpen) {
            inputRef.current?.focus();
        }
    }, [isOpen]);

    if (!type) return null;

    function close() {
        if (busy) return;
        setSummary('');
        setError('');
        if (onClose) {
            onClose();
        } else {
            setUncontrolledOpen(false);
        }
    }

    function create() {
        if (disabled || busy || !summary.trim()) return;
        setBusy(true);
        setError('');
        router.post(
            `/projects/${projectId}/issues`,
            { issue_type_id: type.id, summary: summary.trim(), redirect_back: true },
            {
                preserveScroll: true,
                showProgress: false,
                onSuccess: () => {
                    setSummary('');
                    inputRef.current?.focus();
                },
                onError: (errors) => {
                    setError(Object.values(errors).join(' '));
                    if (errors.custom_fields) {
                        openIssueCreate({
                            projectId,
                            issue_type_id: type.id,
                            summary: summary.trim(),
                            redirect_back: true,
                        });
                    }
                },
                onFinish: () => setBusy(false),
            },
        );
    }

    if (!isOpen) {
        return (
            <div className="border-t border-[var(--border-default)] bg-[var(--bg-surface)] px-3 py-1.5">
                <Button
                    type="button"
                    variant="ghost"
                    size="sm"
                    disabled={disabled}
                    onClick={() => setUncontrolledOpen(true)}
                    data-testid="table-inline-create-trigger"
                    className="h-7 gap-1.5 text-xs text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                >
                    <Plus className="size-3.5" />
                    {t('projects.createIssue')}
                </Button>
            </div>
        );
    }

    return (
        <form
            data-testid="table-inline-create-form"
            className="flex shrink-0 flex-wrap items-center gap-2 border-t border-[var(--border-default)] bg-[var(--bg-surface)] px-3 py-1.5 text-xs"
            onSubmit={(event) => {
                event.preventDefault();
                create();
            }}
        >
            <Select
                value={String(type.id)}
                disabled={busy || disabled}
                onValueChange={(value) => setTypeId(Number(value))}
            >
                <Tooltip>
                    <TooltipTrigger asChild>
                        <SelectTrigger
                            aria-label={`${t('globalCreate.issueTypeLabel')}: ${type.name}`}
                            data-testid="table-create-type-select"
                            className="h-7 w-auto gap-1 px-2 text-xs"
                        >
                            <IssueTypeIcon slug={type.slug} icon={type.icon} color={type.color} size={15} />
                        </SelectTrigger>
                    </TooltipTrigger>
                    <TooltipContent>{`${t('globalCreate.issueTypeLabel')}: ${type.name}`}</TooltipContent>
                </Tooltip>
                <SelectContent align="start">
                    {types.map((item) => (
                        <SelectItem key={item.id} value={String(item.id)}>
                            <span className="inline-flex items-center gap-2">
                                <IssueTypeIcon slug={item.slug} icon={item.icon} color={item.color} size={14} />
                                <span>{item.name}</span>
                            </span>
                        </SelectItem>
                    ))}
                </SelectContent>
            </Select>
            <Input
                ref={inputRef}
                className="h-7 min-w-44 flex-1 text-[13px]"
                aria-label={t('globalCreate.summaryLabel')}
                placeholder={t('globalCreate.summaryPlaceholder')}
                data-testid="table-create-summary-input"
                value={summary}
                readOnly={busy || disabled}
                onChange={(event) => setSummary(event.target.value)}
                onKeyDown={(event) => {
                    if (event.key === 'Escape' && !busy) {
                        event.preventDefault();
                        close();
                    }
                }}
            />
            <Button
                type="submit"
                size="sm"
                className="h-7 gap-1.5 text-xs"
                data-testid="table-create-submit-btn"
                disabled={busy || disabled || !summary.trim()}
            >
                {busy && <LoaderCircle className="size-3.5 animate-spin" />}
                {busy ? t('common.creating') : t('common.create')}
            </Button>
            <Tooltip>
                <TooltipTrigger asChild>
                    <Button
                        type="button"
                        variant="ghost"
                        size="icon"
                        disabled={busy}
                        onClick={close}
                        aria-label={t('common.cancel')}
                        data-testid="table-create-cancel-btn"
                        className="size-7 text-[var(--text-muted)] hover:text-[var(--text-primary)]"
                    >
                        <X className="size-3.5" />
                    </Button>
                </TooltipTrigger>
                <TooltipContent>{t('common.cancel')}</TooltipContent>
            </Tooltip>
            {error && (
                <span role="alert" className="w-full text-[var(--danger-fg)]">
                    {error}
                </span>
            )}
        </form>
    );
}
