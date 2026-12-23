/** Small text in a screenshot stays readable at this size, and the request stays small. */
const MAX_SIDE = 1600;
/** The server refuses longer data; a lower quality is tried before giving up. */
const MAX_DATA_URL_CHARS = 1_700_000;

export function fitWithin(width: number, height: number, maxSide: number): { width: number; height: number } {
    const scale = Math.min(1, maxSide / Math.max(width, height));
    return { width: Math.max(1, Math.round(width * scale)), height: Math.max(1, Math.round(height * scale)) };
}

/** Shrinks a picture to a JPEG data URL, or returns null when it cannot be read. */
export async function readPictureForAi(file: File): Promise<string | null> {
    try {
        const bitmap = await createImageBitmap(file);
        const size = fitWithin(bitmap.width, bitmap.height, MAX_SIDE);
        const canvas = document.createElement('canvas');
        canvas.width = size.width;
        canvas.height = size.height;
        const context = canvas.getContext('2d');
        if (!context) return null;
        context.fillStyle = '#ffffff';
        context.fillRect(0, 0, size.width, size.height);
        context.drawImage(bitmap, 0, 0, size.width, size.height);
        bitmap.close();
        for (const quality of [0.88, 0.7, 0.5]) {
            const url = canvas.toDataURL('image/jpeg', quality);
            if (url.length <= MAX_DATA_URL_CHARS) return url;
        }
        return null;
    } catch {
        return null;
    }
}
