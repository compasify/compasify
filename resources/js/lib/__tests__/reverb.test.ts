import { describe, expect, it } from 'vite-plus/test';
import { resolveReverbEndpoint } from '@/lib/reverb';

const proxied = { protocol: 'https:', hostname: 'compasify.lan', port: '' };

describe('resolveReverbEndpoint', () => {
    it('uses the address of the page when nothing was set at build time', () => {
        const unset = { host: '', port: '', scheme: '' };

        expect(resolveReverbEndpoint(unset, proxied, false)).toEqual({
            wsHost: 'compasify.lan',
            wsPort: 443,
            wssPort: 443,
            forceTLS: true,
        });
        expect(
            resolveReverbEndpoint({}, { protocol: 'http:', hostname: '10.0.0.5', port: '8000' }, false),
        ).toMatchObject({ wsHost: '10.0.0.5', wsPort: 8000, forceTLS: false });
    });

    it('keeps explicit overrides', () => {
        expect(
            resolveReverbEndpoint({ host: 'ws.example.com', port: '9443', scheme: 'https' }, proxied, false),
        ).toMatchObject({ wsHost: 'ws.example.com', wssPort: 9443, forceTLS: true });
    });

    it('keeps the separate Reverb port on the dev server', () => {
        const page = { protocol: 'http:', hostname: 'localhost', port: '8000' };

        expect(resolveReverbEndpoint({}, page, true)).toMatchObject({ wsHost: 'localhost', wsPort: 8080 });
    });
});
