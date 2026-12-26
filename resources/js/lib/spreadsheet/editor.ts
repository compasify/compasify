import { UniverSheetsCorePreset } from '@univerjs/preset-sheets-core';
import { UniverSheetsFilterPreset } from '@univerjs/preset-sheets-filter';
import { UniverSheetsFindReplacePreset } from '@univerjs/preset-sheets-find-replace';
import { UniverSheetsSortPreset } from '@univerjs/preset-sheets-sort';
import { CommandType, createUniver, LocaleType, mergeLocales } from '@univerjs/presets';
import type { Locale } from '@/types/auth';
import { EDITOR_FONT, editorTheme } from './theme';
import type { Workbook } from './workbook';
import coreStyles from '@univerjs/preset-sheets-core/lib/index.css?inline';
import filterStyles from '@univerjs/preset-sheets-filter/lib/index.css?inline';
import findStyles from '@univerjs/preset-sheets-find-replace/lib/index.css?inline';
import sortStyles from '@univerjs/preset-sheets-sort/lib/index.css?inline';

/** The editor's styles, without the rule that resets the scrollbars of the whole page. */
const STYLES = [coreStyles, filterStyles, findStyles, sortStyles, EDITOR_FONT]
    .join('\n')
    .replace(/(^|[}/\s])\*\s*\{\s*scrollbar-[^}]*\}/g, '$1');

/** Formula results arrive on their own, for every workbook at once. */
const CALCULATED = 'formula.mutation.set-formula-calculation-result';

async function languagePack(locale: Locale) {
    const packs =
        locale === 'vi'
            ? await Promise.all([
                  import('@univerjs/preset-sheets-core/locales/vi-VN'),
                  import('@univerjs/preset-sheets-filter/locales/vi-VN'),
                  import('@univerjs/preset-sheets-find-replace/locales/vi-VN'),
                  import('@univerjs/preset-sheets-sort/locales/vi-VN'),
              ])
            : await Promise.all([
                  import('@univerjs/preset-sheets-core/locales/en-US'),
                  import('@univerjs/preset-sheets-filter/locales/en-US'),
                  import('@univerjs/preset-sheets-find-replace/locales/en-US'),
                  import('@univerjs/preset-sheets-sort/locales/en-US'),
              ]);
    return mergeLocales(...packs.map((pack) => pack.default));
}

export interface SpreadsheetEditor {
    /** The workbook as it is now. */
    read: () => Workbook;
    formulaAt: (sheetId: string, row: number, column: number) => string;
    /** What a cell shows, written in its number format. */
    displayAt: (sheetId: string, row: number, column: number) => string;
    activeSheetId: () => string | null;
    setDark: (dark: boolean) => void;
    dispose: () => void;
}

export async function openEditor(
    host: HTMLElement,
    workbook: Workbook | null,
    options: { locale: Locale; dark: boolean; editable: boolean; onChange: () => void },
): Promise<SpreadsheetEditor> {
    const { editable } = options;
    const locale = options.locale === 'vi' ? LocaleType.VI_VN : LocaleType.EN_US;
    const pack = await languagePack(options.locale);
    const container = document.createElement('div');
    container.style.height = '100%';
    host.append(container);
    // Only on the page while the editor is.
    const styles = document.createElement('style');
    styles.textContent = STYLES;
    document.head.append(styles);

    const { univer, univerAPI } = createUniver({
        locale,
        locales: { [locale]: pack },
        darkMode: options.dark,
        theme: editorTheme(options.dark),
        presets: [
            UniverSheetsCorePreset({
                container,
                header: editable,
                toolbar: editable,
                // One row, so that the cells keep the room.
                ribbonType: 'simple',
                contextMenu: editable,
            }),
            UniverSheetsFilterPreset(),
            UniverSheetsSortPreset(),
            UniverSheetsFindReplacePreset(),
        ],
    });
    const book = univerAPI.createWorkbook({ ...workbook, locale });
    if (!editable) await book.getWorkbookPermission().setMode('viewer');
    const listener = univerAPI.addEvent(univerAPI.Event.CommandExecuted, ({ id, type, params }) => {
        // Choosing a cell also changes the box that text is typed in, which is a document of its own.
        const isOurs = (params as { unitId?: string } | undefined)?.unitId === book.getId();
        if (type === CommandType.MUTATION && (isOurs || id === CALCULATED)) options.onChange();
    });

    return {
        read: () => book.save(),
        formulaAt: (sheetId, row, column) => book.getSheetBySheetId(sheetId)?.getRange(row, column).getFormula() ?? '',
        displayAt: (sheetId, row, column) =>
            book.getSheetBySheetId(sheetId)?.getRange(row, column).getDisplayValue() ?? '',
        activeSheetId: () => book.getActiveSheet()?.getSheetId() ?? null,
        setDark: (dark) => {
            univerAPI.setTheme(editorTheme(dark));
            univerAPI.toggleDarkMode(dark);
        },
        dispose: () => {
            listener.dispose();
            // The editor draws with React itself, which cannot be taken down while the page is rendering.
            queueMicrotask(() => {
                univer.dispose();
                container.remove();
                styles.remove();
                document.documentElement.classList.remove('univer-dark');
            });
        },
    };
}
