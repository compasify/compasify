import { toast } from 'sonner';
import { uploadFile } from '@/components/issues/uploadFile';
import { useTranslation } from '@/i18n';
import type { Point, WhiteboardElement } from '@/lib/whiteboard/elements';
import { IMAGE_TYPES, imageElement, imageSize, isBoardImage, MAX_IMAGE_BYTES } from '@/lib/whiteboard/images';
import { readBoardFile } from '@/lib/whiteboard/import';

/** How many elements the server accepts on one board. */
export const MAX_ELEMENTS = 2000;
const MAX_FILE_BYTES = 30 * 1024 * 1024;

/** Turns files into elements. Pictures are uploaded first, so that everyone on the board can see them. */
export function useBoardImport() {
    const { t } = useTranslation();

    const upload = async (file: File): Promise<string | null> => {
        const result = await uploadFile({
            url: '/uploads/editor-images',
            field: 'image',
            file,
            maxBytes: MAX_IMAGE_BYTES,
            t,
        });
        if (result.ok && isBoardImage(result.data.url)) return result.data.url;
        const reason = result.ok ? t('issues.uploadError') : result.reason;
        toast.error(t('issues.uploadFailed', { name: file.name, reason }));
        return null;
    };

    const readImage = async (file: File, at: Point): Promise<WhiteboardElement[]> => {
        const size = await imageSize(file).catch(() => null);
        const src = size && (await upload(file));
        return size && src ? [imageElement(src, size, at)] : [];
    };

    const readBoard = async (file: File): Promise<WhiteboardElement[]> => {
        const board =
            file.size > MAX_FILE_BYTES ? null : readBoardFile(file.name, await file.text(), window.location.origin);
        if (!board) {
            toast.error(t('whiteboardHub.import.unknown', { name: file.name }));
            return [];
        }
        const addresses = new Map<string, string | null>();
        for (const src of new Set(board.elements.flatMap((el) => (el.type === 'image' && el.src ? [el.src] : [])))) {
            const data = board.files[src];
            if (typeof data === 'string' && data.startsWith('data:image/')) {
                const blob = await fetch(data)
                    .then((res) => res.blob())
                    .catch(() => null);
                const picture = blob && new File([blob], `image.${blob.type.split('/')[1]}`, { type: blob.type });
                addresses.set(src, picture && (await upload(picture)));
            } else addresses.set(src, isBoardImage(src) ? src : null);
        }
        return board.elements.flatMap((el) => {
            if (el.type !== 'image') return [el];
            const src = addresses.get(el.src ?? '');
            return src ? [{ ...el, src }] : [];
        });
    };

    /** The elements of each file; pictures lie around `at`, boards where they were. */
    return async (files: File[], at: Point): Promise<{ pictures: WhiteboardElement[]; board: WhiteboardElement[] }> => {
        const pictures: WhiteboardElement[] = [];
        const board: WhiteboardElement[] = [];
        for (const file of files) {
            if (IMAGE_TYPES.includes(file.type)) {
                const shift = pictures.length * 32;
                pictures.push(...(await readImage(file, { x: at.x + shift, y: at.y + shift })));
            } else board.push(...(await readBoard(file)));
        }
        return { pictures, board };
    };
}
