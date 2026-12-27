const NEAR = 34;

/**
 * Makes the background of a photo see-through when it is one plain color: it starts at the edges and
 * stops where the color changes. Returns null when the edges are not plain.
 */
export async function cutOut(url: string): Promise<Blob | null> {
    const image = new Image();
    image.src = url;
    await image.decode();
    const scale = Math.min(1, 3000 / Math.max(image.naturalWidth, image.naturalHeight));
    const canvas = document.createElement('canvas');
    canvas.width = Math.round(image.naturalWidth * scale);
    canvas.height = Math.round(image.naturalHeight * scale);
    const context = canvas.getContext('2d')!;
    context.drawImage(image, 0, 0, canvas.width, canvas.height);
    const picture = context.getImageData(0, 0, canvas.width, canvas.height);
    if (!clearEdges(picture.data, canvas.width, canvas.height)) return null;
    context.putImageData(picture, 0, 0);
    return new Promise((resolve) => canvas.toBlob(resolve, 'image/png'));
}

export function clearEdges(data: Uint8ClampedArray, width: number, height: number): boolean {
    const edge: number[] = [];
    for (let x = 0; x < width; x += 1) edge.push(x, (height - 1) * width + x);
    for (let y = 0; y < height; y += 1) edge.push(y * width, y * width + width - 1);
    const middle = (channel: number) => {
        const values = edge.map((at) => data[at * 4 + channel]).sort((a, b) => a - b);
        return values[Math.floor(values.length / 2)];
    };
    const color = [middle(0), middle(1), middle(2)];
    const far = (at: number) =>
        Math.hypot(data[at * 4] - color[0], data[at * 4 + 1] - color[1], data[at * 4 + 2] - color[2]);
    if (edge.filter((at) => far(at) < NEAR).length < edge.length * 0.7) return false;

    const seen = new Uint8Array(width * height);
    const queue = edge.filter((at) => far(at) < NEAR);
    queue.forEach((at) => (seen[at] = 1));
    while (queue.length > 0) {
        const at = queue.pop()!;
        data[at * 4 + 3] = 0;
        const x = at % width;
        for (const next of [x > 0 ? at - 1 : -1, x < width - 1 ? at + 1 : -1, at - width, at + width]) {
            if (next < 0 || next >= seen.length || seen[next]) continue;
            seen[next] = 1;
            const distance = far(next);
            if (distance < NEAR) queue.push(next);
            // The rim is half see-through, so no hard fringe is left.
            else if (distance < NEAR * 2.5) data[next * 4 + 3] = Math.round(((distance - NEAR) / (NEAR * 1.5)) * 255);
        }
    }
    return true;
}
