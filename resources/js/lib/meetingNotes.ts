const OPEN_TASK = /^(\s*[-*] \[ \] )(.+?)\s*$/;

export interface ActionItem {
    /** Line number in the notes. */
    line: number;
    text: string;
}

/** The unchecked checklist entries of the notes. */
export function actionItems(markdown: string): ActionItem[] {
    return markdown.split('\n').flatMap((line, index) => {
        const match = OPEN_TASK.exec(line);
        return match ? [{ line: index, text: match[2] }] : [];
    });
}

/** Adds the key of the issue created for a line to the end of that line. */
export function withIssueKeys(markdown: string, keys: Map<number, string>): string {
    return markdown
        .split('\n')
        .map((line, index) => (keys.has(index) ? `${line.trimEnd()} (${keys.get(index)})` : line))
        .join('\n');
}
