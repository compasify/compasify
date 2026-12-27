import { zipSync } from 'fflate';

const DOCUMENT = /\.(?:md|markdown|html?|docx)$/i;
const MAX_TOTAL_BYTES = 100 * 1024 * 1024;

export function importBundleProblem(files: File[]): 'needsDocument' | 'tooLarge' | null {
    if (!files.some((file) => DOCUMENT.test(file.name))) return 'needsDocument';
    if (files.reduce((total, file) => total + file.size, 0) > MAX_TOTAL_BYTES) return 'tooLarge';
    return null;
}

/** Packs files picked together into one uncompressed archive, so a document arrives with its images and diagrams. */
export async function bundleImportFiles(files: File[]): Promise<File> {
    const entries: Record<string, Uint8Array> = {};
    for (const file of files) {
        entries[file.name] = new Uint8Array(await file.arrayBuffer());
    }
    const zipped = zipSync(entries, { level: 0 });
    return new File([new Uint8Array(zipped)], 'import.zip', { type: 'application/zip' });
}
