import { afterEach, describe, expect, it, vi } from 'vitest';
import { uploadFile } from '../uploadFile';

const t = (key: string, params?: Record<string, string | number>) =>
    params ? `${key} ${JSON.stringify(params)}` : key;
const upload = (maxBytes?: number) =>
    uploadFile({ url: '/issues/1/attachments', field: 'file', file: new File(['12345'], 'a.txt'), maxBytes, t });

afterEach(() => vi.unstubAllGlobals());

describe('uploadFile', () => {
    it('refuses a file over the limit without sending it', async () => {
        const fetchMock = vi.fn();
        vi.stubGlobal('fetch', fetchMock);

        expect(await upload(4)).toMatchObject({ ok: false, reason: expect.stringContaining('issues.uploadTooLarge') });
        expect(fetchMock).not.toHaveBeenCalled();
    });

    it('passes on the reason the server gives', async () => {
        const body = JSON.stringify({ errors: { file: ['Storage is full.'] } });
        vi.stubGlobal('fetch', vi.fn().mockResolvedValue(new Response(body, { status: 422 })));

        expect(await upload()).toEqual({ ok: false, reason: 'Storage is full.' });
    });

    it('explains a lost connection', async () => {
        vi.stubGlobal('fetch', vi.fn().mockRejectedValue(new TypeError('Failed to fetch')));

        expect(await upload()).toEqual({ ok: false, reason: 'issues.uploadNetworkError' });
    });
});
