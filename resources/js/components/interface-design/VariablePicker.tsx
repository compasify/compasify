import type { VariableType } from '@open-pencil/scene-graph';
import { Variable as VariableIcon } from 'lucide-react';
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuLabel,
    DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import { useTranslation } from '@/i18n';
import { cn } from '@/lib/utils';
import { observed, useSession } from './engine';

/** The variable every selected layer follows on all of `paths`, if it is one and the same. */
export function useFollowed(paths: readonly string[] | undefined) {
    const { editor, state } = useSession();
    if (!paths?.length) return undefined;
    const ids = new Set(
        [...state.selectedIds].flatMap((id) => paths.map((path) => editor.getBoundVariable(id, path) ?? null)),
    );
    const [only] = ids;
    return ids.size === 1 && only ? editor.graph.variables.get(only) : undefined;
}

/** Lets a value of the selected layers follow a variable of this design or of a library it uses. */
export const VariablePicker = observed(function VariablePicker({
    type,
    paths,
    wide,
}: {
    type: VariableType;
    /** The fields of a layer that follow it together. */
    paths: readonly string[];
    /** Writes the variable's name out. */
    wide?: boolean;
}) {
    const { t } = useTranslation();
    const { editor, state, libraries } = useSession();
    void state.sceneVersion;
    const bound = useFollowed(paths);
    const own = editor.graph.getLiveVariables().filter((variable) => variable.type === type);
    const offered = libraries.source.variables([type]);
    if (own.length + offered.length === 0) return null;
    const follow = (id: string | undefined) =>
        editor.undo.runBatch(id ? 'Bind variable' : 'Unbind variable', () => {
            for (const node of state.selectedIds)
                for (const path of paths)
                    if (id) editor.bindVariable(node, path, id);
                    else if (editor.getBoundVariable(node, path)) editor.unbindVariable(node, path);
        });
    const name = bound ? t('interface.variables.follows', { name: bound.name }) : t('interface.variables.follow');
    return (
        <DropdownMenu>
            <DropdownMenuTrigger asChild>
                <button
                    type="button"
                    aria-label={name}
                    title={name}
                    className={cn(
                        'flex h-6 shrink-0 items-center justify-center gap-1.5 rounded text-[var(--text-muted)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]',
                        wide ? 'w-full justify-start px-1.5 text-xs' : 'w-5',
                        bound && 'text-[var(--accent-fg)]',
                    )}
                >
                    <VariableIcon className="h-3 w-3 shrink-0" />
                    {wide && <span className="truncate">{bound?.name ?? t('interface.variables.none')}</span>}
                </button>
            </DropdownMenuTrigger>
            <DropdownMenuContent align="end" className="max-h-80 w-56 overflow-y-auto">
                {bound && (
                    <DropdownMenuItem onSelect={() => follow(undefined)}>
                        {t('interface.variables.none')}
                    </DropdownMenuItem>
                )}
                {own.map((variable) => (
                    <DropdownMenuItem
                        key={variable.id}
                        className={cn(variable.id === bound?.id && 'bg-[var(--accent-subtle)]')}
                        onSelect={() => follow(variable.id)}
                    >
                        <span className="truncate">{variable.name}</span>
                    </DropdownMenuItem>
                ))}
                {offered.map((variable, index) => (
                    <div key={variable.id}>
                        {variable.libraryName !== offered[index - 1]?.libraryName && (
                            <DropdownMenuLabel className="truncate text-xs font-normal text-[var(--text-muted)]">
                                {variable.libraryName}
                            </DropdownMenuLabel>
                        )}
                        <DropdownMenuItem onSelect={() => follow(libraries.source.importVariable(variable.id))}>
                            <span className="truncate">{variable.name}</span>
                        </DropdownMenuItem>
                    </div>
                ))}
            </DropdownMenuContent>
        </DropdownMenu>
    );
});
