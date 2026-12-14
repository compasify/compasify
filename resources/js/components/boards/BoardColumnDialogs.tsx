import { Plus } from 'lucide-react';
import { useState } from 'react';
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
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip';
import { type TranslationKey, useTranslation } from '@/i18n';
import type { BoardColumnDto, BoardIssueDto } from '@/types/board';

export type StatusCategoryValue = 'to_do' | 'in_progress' | 'done';

const CATEGORY_LABELS: Record<StatusCategoryValue, TranslationKey> = {
    to_do: 'agile.board.categoryToDo',
    in_progress: 'agile.board.categoryInProgress',
    done: 'agile.board.categoryDone',
};

export function AddColumnButton({
    onAdd,
}: {
    onAdd: (name: string, category: StatusCategoryValue) => Promise<string | null>;
}) {
    const { t } = useTranslation();
    const [open, setOpen] = useState(false);
    const [name, setName] = useState('');
    const [category, setCategory] = useState<StatusCategoryValue>('in_progress');
    const [error, setError] = useState<string | null>(null);
    const [saving, setSaving] = useState(false);

    const reset = (next: boolean) => {
        setOpen(next);
        if (!next) {
            setName('');
            setCategory('in_progress');
            setError(null);
        }
    };

    const submit = async (e: React.FormEvent) => {
        e.preventDefault();
        const trimmed = name.trim();
        if (!trimmed || saving) return;
        setSaving(true);
        const err = await onAdd(trimmed, category);
        setSaving(false);
        if (err) {
            setError(err);
            return;
        }
        reset(false);
    };

    return (
        <Popover open={open} onOpenChange={reset}>
            <Tooltip>
                <TooltipTrigger asChild>
                    <PopoverTrigger asChild>
                        <button
                            type="button"
                            aria-label={t('agile.board.addColumn')}
                            data-testid="board-add-column-btn"
                            className="flex size-8 place-self-center items-center justify-center rounded-full bg-transparent text-[var(--text-secondary)] transition-colors hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)] data-[state=open]:bg-[var(--accent-subtle)] data-[state=open]:text-[var(--accent-fg)] cursor-pointer"
                        >
                            <Plus className="h-4 w-4" />
                        </button>
                    </PopoverTrigger>
                </TooltipTrigger>
                <TooltipContent>{t('agile.board.addColumn')}</TooltipContent>
            </Tooltip>
            <PopoverContent align="end" className="w-72" data-testid="board-add-column-popover">
                <form onSubmit={submit} className="space-y-3">
                    <p className="text-sm font-semibold text-[var(--text-primary)]">{t('agile.board.addColumn')}</p>
                    <div className="space-y-1">
                        <Label htmlFor="new-column-name">{t('agile.board.columnName')}</Label>
                        <Input
                            id="new-column-name"
                            value={name}
                            maxLength={80}
                            onChange={(e) => {
                                setName(e.target.value);
                                setError(null);
                            }}
                            placeholder={t('agile.board.columnNamePlaceholder')}
                            data-testid="board-add-column-name"
                        />
                    </div>
                    <div className="space-y-1">
                        <Label>{t('agile.board.statusCategory')}</Label>
                        <Select value={category} onValueChange={(v) => setCategory(v as StatusCategoryValue)}>
                            <SelectTrigger className="h-8">
                                <SelectValue />
                            </SelectTrigger>
                            <SelectContent>
                                {(Object.keys(CATEGORY_LABELS) as StatusCategoryValue[]).map((c) => (
                                    <SelectItem key={c} value={c}>
                                        {t(CATEGORY_LABELS[c])}
                                    </SelectItem>
                                ))}
                            </SelectContent>
                        </Select>
                        <p className="text-[11px] text-[var(--text-muted)]">{t('agile.board.addColumnHint')}</p>
                    </div>
                    {error && <p className="text-xs text-[var(--danger-fg)]">{error}</p>}
                    <div className="flex justify-end gap-2">
                        <Button type="button" size="sm" variant="ghost" onClick={() => reset(false)}>
                            {t('common.cancel')}
                        </Button>
                        <Button
                            type="submit"
                            size="sm"
                            disabled={!name.trim() || saving}
                            data-testid="board-add-column-submit"
                        >
                            {t('agile.board.addColumnSubmit')}
                        </Button>
                    </div>
                </form>
            </PopoverContent>
        </Popover>
    );
}

export function DeleteColumnDialog({
    column,
    columns,
    issueCount,
    onOpenChange,
    onConfirm,
}: {
    column: BoardColumnDto | null;
    columns: BoardColumnDto[];
    issueCount: number;
    onOpenChange: (open: boolean) => void;
    onConfirm: (moveToColumnId: number | null) => void;
}) {
    const { t } = useTranslation();
    const targets = columns.filter((c) => c.id !== column?.id);
    const [moveTo, setMoveTo] = useState<string>('');
    const target = moveTo || (targets[0] ? String(targets[0].id) : '');

    return (
        <AlertDialog open={column !== null} onOpenChange={onOpenChange}>
            <AlertDialogContent data-testid="column-delete-modal">
                <AlertDialogHeader>
                    <AlertDialogTitle>
                        {t('agile.board.deleteColumnTitle', { name: column?.name ?? '' })}
                    </AlertDialogTitle>
                    <AlertDialogDescription>
                        {issueCount > 0
                            ? t('agile.board.deleteColumnMoveHint', { count: issueCount })
                            : t('agile.board.deleteColumnEmptyHint')}
                    </AlertDialogDescription>
                </AlertDialogHeader>
                {issueCount > 0 && targets.length > 0 && (
                    <div className="space-y-1">
                        <Label>{t('agile.board.moveWorkTo')}</Label>
                        <Select value={target} onValueChange={setMoveTo}>
                            <SelectTrigger className="h-8" data-testid="column-delete-target">
                                <SelectValue />
                            </SelectTrigger>
                            <SelectContent>
                                {targets.map((c) => (
                                    <SelectItem key={c.id} value={String(c.id)}>
                                        {c.name}
                                    </SelectItem>
                                ))}
                            </SelectContent>
                        </Select>
                    </div>
                )}
                <AlertDialogFooter>
                    <AlertDialogCancel>{t('common.cancel')}</AlertDialogCancel>
                    <AlertDialogAction
                        data-testid="column-delete-confirm"
                        onClick={() => onConfirm(issueCount > 0 && target ? Number(target) : null)}
                    >
                        {t('agile.board.deleteColumn')}
                    </AlertDialogAction>
                </AlertDialogFooter>
            </AlertDialogContent>
        </AlertDialog>
    );
}

export function DeleteIssueDialog({
    issue,
    onOpenChange,
    onConfirm,
}: {
    issue: BoardIssueDto | null;
    onOpenChange: (open: boolean) => void;
    onConfirm: () => void;
}) {
    const { t } = useTranslation();
    return (
        <AlertDialog open={issue !== null} onOpenChange={onOpenChange}>
            <AlertDialogContent data-testid="issue-delete-modal">
                <AlertDialogHeader>
                    <AlertDialogTitle>{t('agile.board.deleteIssueTitle', { key: issue?.key ?? '' })}</AlertDialogTitle>
                    <AlertDialogDescription>{t('agile.board.deleteIssueDescription')}</AlertDialogDescription>
                </AlertDialogHeader>
                <AlertDialogFooter>
                    <AlertDialogCancel>{t('common.cancel')}</AlertDialogCancel>
                    <AlertDialogAction data-testid="issue-delete-confirm" onClick={onConfirm}>
                        {t('agile.board.deleteIssue')}
                    </AlertDialogAction>
                </AlertDialogFooter>
            </AlertDialogContent>
        </AlertDialog>
    );
}
