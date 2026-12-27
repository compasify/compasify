import { renderToString } from 'react-dom/server';
import { expect, test, vi } from 'vitest';
import { openSession } from '@/lib/interface-design/session';
import { PublicInterfaceView } from '../PublicInterface';

vi.mock('@open-pencil/core/runtime-assets/install', () => ({}));
vi.mock('@inertiajs/react', async (original) => ({
    ...(await original<typeof import('@inertiajs/react')>()),
    usePage: () => ({ props: { locale: 'en' }, url: '/' }),
}));

test('a design behind a public link shows without the frame of the app', async () => {
    vi.stubGlobal('location', { search: '' });
    vi.stubGlobal('matchMedia', () => ({ matches: false }));
    vi.stubGlobal('addEventListener', () => undefined);
    vi.stubGlobal('removeEventListener', () => undefined);
    vi.stubGlobal('cancelAnimationFrame', () => undefined);
    vi.stubGlobal('window', globalThis);
    const session = await openSession(null, { editable: false, userName: '', fonts: [] });
    const html = renderToString(<PublicInterfaceView session={session} title="Design" onFailed={() => undefined} />);
    expect(html).toContain('data-testid="interface-canvas"');
    session.dispose();
});
