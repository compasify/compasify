import type { MenuActionNode } from '@open-pencil/vue/editor/menu-model';
import { type TranslationKey, useTranslation } from '@/i18n';
import { en } from '@/i18n/en';

/** The engine spells some keys out. */
export const keysOf = (shortcut: string) => shortcut.replace('Left Bracket', '[').replace('Right Bracket', ']');

/** The name of a command in our own words; anything the engine names itself, such as a page, stays. */
export function useCommandName() {
    const { t } = useTranslation();
    return ({ id, label }: Pick<MenuActionNode, 'id' | 'label'>) => {
        const key = id?.split('.')[1];
        if (key && key in en.interface.command) return t(`interface.command.${key}` as TranslationKey);
        if (label in en.interface.submenu) return t(`interface.submenu.${label}` as TranslationKey);
        return label;
    };
}
