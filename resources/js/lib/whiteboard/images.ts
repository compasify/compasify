import { newId, type Point, type WhiteboardElement } from './elements';

export const IMAGE_TYPES = ['image/png', 'image/jpeg', 'image/gif', 'image/webp'];
export const MAX_IMAGE_BYTES = 5 * 1024 * 1024;

/** Only pictures uploaded here are shown, so a board cannot make its readers load anything else. */
export const isBoardImage = (src: unknown): src is string =>
    typeof src === 'string' && /^\/uploads\/editor-images\/[\w.-]+$/.test(src);

export async function imageSize(file: Blob): Promise<{ w: number; h: number }> {
    const bitmap = await createImageBitmap(file);
    const size = { w: bitmap.width, h: bitmap.height };
    bitmap.close();
    return size;
}

/** A picture at its own size, or smaller when it would take up the whole board. */
export function imageElement(src: string, size: { w: number; h: number }, at: Point): WhiteboardElement {
    const fit = Math.min(1, 480 / size.w, 480 / size.h);
    const w = Math.max(20, Math.round(size.w * fit));
    const h = Math.max(20, Math.round(size.h * fit));
    return { id: newId('image'), type: 'image', src, w, h, x: Math.round(at.x - w / 2), y: Math.round(at.y - h / 2) };
}
