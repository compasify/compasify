import type { Variable, VariableType, VariableValue } from '@open-pencil/scene-graph';
import type { Color } from '@open-pencil/scene-graph/primitives';
import { useVariables } from '@open-pencil/vue/variables';
import { Copy, Hash, Link2, Palette, Plus, Search, ToggleLeft, Trash2, Type } from 'lucide-react';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import { Switch } from '@/components/ui/switch';
import { useTranslation } from '@/i18n';
import { toHex } from '@/lib/interface-design/color';
import { cn } from '@/lib/utils';
import { observed, useEngine } from './engine';
import { IconButton, NumberField, TextField } from './fields';
import { PaintSwatch } from './PaintField';

const TYPES = [
    ['COLOR', Palette],
    ['FLOAT', Hash],
    ['STRING', Type],
    ['BOOLEAN', ToggleLeft],
] as const satisfies readonly (readonly [VariableType, unknown])[];

const isColor = (value: VariableValue): value is Color => typeof value === 'object' && value !== null && 'r' in value;

const Value = observed(function Value({
    variable,
    value,
    nameOf,
    onChange,
}: {
    variable: Variable;
    value: VariableValue | undefined;
    nameOf: (id: string) => string | undefined;
    onChange: (value: VariableValue) => void;
}) {
    const { t } = useTranslation();
    const label = variable.name;
    if (value === undefined) return <span className="text-xs text-[var(--text-muted)]">—</span>;
    if (typeof value === 'number') return <NumberField label={label} mark="#" value={value} onPreview={onChange} />;
    if (typeof value === 'boolean')
        return <Switch aria-label={label} checked={value} onCheckedChange={(on) => onChange(on)} />;
    if (typeof value === 'string') return <TextField label={label} value={value} onCommit={onChange} />;
    if (isColor(value))
        return (
            <span className="flex items-center gap-2">
                <PaintSwatch
                    solidOnly
                    label={label}
                    paint={{ type: 'SOLID', color: { ...value, a: 1 }, opacity: value.a, visible: true }}
                    onChange={({ color, opacity }) => onChange({ ...(color ?? value), a: opacity ?? value.a })}
                />
                <span className="font-mono text-xs">{toHex(value)}</span>
            </span>
        );
    // Another variable, or a formula made elsewhere: shown, and kept as it is.
    const source = 'aliasId' in value ? nameOf(value.aliasId) : undefined;
    return (
        <span className="flex min-w-0 items-center gap-1 text-xs text-[var(--text-secondary)]">
            <Link2 className="h-3 w-3 shrink-0" />
            <span className="truncate">{source ?? t('interface.variables.formula')}</span>
        </span>
    );
});

/** The colors, numbers, texts and switches a design shares, with a value for each mode. */
const Variables = observed(function Variables({ editable }: { editable: boolean }) {
    const { t } = useTranslation();
    const model = useEngine(useVariables);
    void model.editor.state.sceneVersion;
    const collection = model.activeCollection.value;
    const modes = model.activeModes.value;
    const nameOf = (id: string) => model.editor.graph.variables.get(id)?.name;

    return (
        <fieldset disabled={!editable} className="grid min-h-80 gap-4 sm:grid-cols-[11rem_minmax(0,1fr)]">
            <div className="space-y-1">
                <div className="flex items-center justify-between text-xs font-medium text-[var(--text-secondary)]">
                    {t('interface.variables.collections')}
                    <IconButton
                        icon={Plus}
                        label={t('interface.variables.addCollection')}
                        onClick={model.addCollection}
                    />
                </div>
                <ul>
                    {model.collections.value.map(({ id, name, variableIds }) => (
                        <li key={id}>
                            <button
                                type="button"
                                aria-current={id === collection?.id}
                                className={cn(
                                    'flex h-8 w-full items-center gap-2 rounded-md px-2 text-left text-sm hover:bg-[var(--bg-hover)]',
                                    id === collection?.id && 'bg-[var(--accent-subtle)] text-[var(--accent-fg)]',
                                )}
                                onClick={() => model.setActiveCollection(id)}
                            >
                                <span className="min-w-0 flex-1 truncate">{name}</span>
                                <span className="text-xs text-[var(--text-muted)] tabular-nums">
                                    {variableIds.length}
                                </span>
                            </button>
                        </li>
                    ))}
                </ul>
            </div>
            {collection ? (
                <div className="min-w-0 space-y-3">
                    <div className="flex flex-wrap items-center gap-2">
                        <TextField
                            key={collection.id}
                            className="w-40"
                            label={t('interface.variables.collectionName')}
                            value={collection.name}
                            onCommit={(name) => name.trim() && model.renameCollection(collection.id, name.trim())}
                        />
                        <IconButton
                            icon={Trash2}
                            label={t('interface.variables.deleteCollection')}
                            onClick={() => model.removeCollection(collection.id)}
                        />
                        <label className="ml-auto flex h-7 items-center gap-1.5 rounded-md border border-[var(--border-default)] px-2">
                            <Search className="h-3 w-3 text-[var(--text-muted)]" />
                            <input
                                className="w-28 bg-transparent text-xs outline-none"
                                placeholder={t('interface.variables.search')}
                                aria-label={t('interface.variables.search')}
                                value={model.searchTerm.value}
                                onChange={(event) => model.setSearchTerm(event.target.value)}
                            />
                        </label>
                    </div>
                    <div className="overflow-x-auto scrollbar-thin">
                        <table className="w-full border-collapse text-sm">
                            <thead>
                                <tr className="border-b border-[var(--border-default)] text-left text-xs text-[var(--text-secondary)]">
                                    <th className="min-w-40 py-1.5 pr-3 font-medium">
                                        {t('interface.variables.name')}
                                    </th>
                                    {modes.map((mode) => (
                                        <th key={mode.modeId} className="min-w-36 py-1.5 pr-3 font-medium">
                                            <span className="flex items-center">
                                                <TextField
                                                    label={t('interface.variables.modeName')}
                                                    value={mode.name}
                                                    onCommit={(name) =>
                                                        name.trim() && model.renameMode(mode.modeId, name.trim())
                                                    }
                                                />
                                                <IconButton
                                                    icon={Copy}
                                                    label={t('interface.variables.duplicateMode')}
                                                    onClick={() => model.duplicateMode(mode.modeId)}
                                                />
                                                {modes.length > 1 && (
                                                    <IconButton
                                                        icon={Trash2}
                                                        label={t('interface.variables.deleteMode')}
                                                        onClick={() => model.removeMode(mode.modeId)}
                                                    />
                                                )}
                                            </span>
                                        </th>
                                    ))}
                                    <th className="w-8">
                                        <IconButton
                                            icon={Plus}
                                            label={t('interface.variables.addMode')}
                                            onClick={() => model.addMode()}
                                        />
                                    </th>
                                </tr>
                            </thead>
                            <tbody>
                                {model.variables.value.map((variable) => {
                                    const Icon = TYPES.find(([type]) => type === variable.type)?.[1] ?? Link2;
                                    return (
                                        <tr key={variable.id} className="border-b border-[var(--border-subtle)]">
                                            <td className="py-1.5 pr-3">
                                                <span className="flex items-center gap-2">
                                                    <Icon className="h-3.5 w-3.5 shrink-0 text-[var(--text-muted)]" />
                                                    <TextField
                                                        label={t('interface.variables.name')}
                                                        value={variable.name}
                                                        onCommit={(name) =>
                                                            name.trim() &&
                                                            model.renameVariable(variable.id, name.trim())
                                                        }
                                                    />
                                                </span>
                                            </td>
                                            {modes.map(({ modeId }) => (
                                                <td key={modeId} className="py-1.5 pr-3">
                                                    <Value
                                                        variable={variable}
                                                        value={variable.valuesByMode[modeId]}
                                                        nameOf={nameOf}
                                                        onChange={(value) =>
                                                            model.updateVariableValue(variable.id, modeId, value)
                                                        }
                                                    />
                                                </td>
                                            ))}
                                            <td>
                                                <IconButton
                                                    icon={Trash2}
                                                    label={t('interface.variables.delete', { name: variable.name })}
                                                    onClick={() => model.removeVariable(variable.id)}
                                                />
                                            </td>
                                        </tr>
                                    );
                                })}
                            </tbody>
                        </table>
                    </div>
                    <DropdownMenu>
                        <DropdownMenuTrigger asChild>
                            <Button type="button" variant="outline" size="sm">
                                <Plus className="h-4 w-4" />
                                {t('interface.variables.add')}
                            </Button>
                        </DropdownMenuTrigger>
                        <DropdownMenuContent align="start">
                            {TYPES.map(([type, Icon]) => (
                                <DropdownMenuItem key={type} onSelect={() => model.addVariable(type)}>
                                    <Icon className="h-4 w-4" />
                                    {t(`interface.variables.type.${type}`)}
                                </DropdownMenuItem>
                            ))}
                        </DropdownMenuContent>
                    </DropdownMenu>
                </div>
            ) : (
                <div className="grid place-items-center text-center text-sm text-[var(--text-secondary)]">
                    <div className="space-y-3">
                        <p>{t('interface.variables.empty')}</p>
                        <Button type="button" size="sm" onClick={model.addCollection}>
                            {t('interface.variables.addCollection')}
                        </Button>
                    </div>
                </div>
            )}
        </fieldset>
    );
});

export function VariablesDialog({
    open,
    editable,
    onClose,
}: {
    open: boolean;
    editable: boolean;
    onClose: () => void;
}) {
    const { t } = useTranslation();
    return (
        <Dialog open={open} onOpenChange={(next) => !next && onClose()}>
            <DialogContent
                className="max-w-4xl"
                header={
                    <DialogHeader>
                        <DialogTitle>{t('interface.variables.title')}</DialogTitle>
                        <DialogDescription>{t('interface.variables.hint')}</DialogDescription>
                    </DialogHeader>
                }
            >
                <Variables editable={editable} />
            </DialogContent>
        </Dialog>
    );
}
