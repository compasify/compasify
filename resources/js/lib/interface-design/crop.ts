import type { Fill } from '@open-pencil/scene-graph';

interface Size {
    width: number;
    height: number;
}

/** A crop as people set it: how far zoomed in, and where the visible part lies, from 0 to 1. */
export interface CropView {
    zoom: number;
    x: number;
    y: number;
}

/** The largest part of the image, as shares of its size, that has the shape of the layer. */
function widest(layer: Size, image: Size) {
    const ratio = (layer.width * image.height) / (layer.height * image.width || 1);
    return ratio >= 1 ? { width: 1, height: 1 / ratio } : { width: ratio, height: 1 };
}

export function transformOf({ zoom, x, y }: CropView, layer: Size, image: Size): Fill['imageTransform'] {
    const all = widest(layer, image);
    const width = all.width / Math.max(1, zoom);
    const height = all.height / Math.max(1, zoom);
    return { m00: width, m01: 0, m02: x * (1 - width), m10: 0, m11: height, m12: y * (1 - height) };
}

export function cropOf(transform: Fill['imageTransform'], layer: Size, image: Size): CropView {
    if (!transform) return { zoom: 1, x: 0.5, y: 0.5 };
    const { m00, m02, m11, m12 } = transform;
    const at = (offset: number, share: number) =>
        share >= 0.9999 ? 0.5 : Math.min(1, Math.max(0, offset / (1 - share)));
    return { zoom: Math.max(1, widest(layer, image).width / (m00 || 1)), x: at(m02, m00), y: at(m12, m11) };
}
