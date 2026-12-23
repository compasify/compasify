export interface ReverbOverrides {
    host?: string;
    port?: string;
    scheme?: string;
}

export interface ReverbEndpoint {
    wsHost: string;
    wsPort: number;
    wssPort: number;
    forceTLS: boolean;
}

const DEV_SERVER_PORT = 8080;

/**
 * Where the browser reaches Reverb. A built image uses the page's own address, because the reverse
 * proxy serves both; the dev server has no proxy, so Reverb keeps its own port there.
 */
export function resolveReverbEndpoint(
    overrides: ReverbOverrides,
    page: Pick<Location, 'protocol' | 'hostname' | 'port'>,
    isDev: boolean,
): ReverbEndpoint {
    const forceTLS = overrides.scheme ? overrides.scheme === 'https' : page.protocol === 'https:';
    const pagePort = Number(page.port) || (page.protocol === 'https:' ? 443 : 80);
    const port = Number(overrides.port) || (isDev ? DEV_SERVER_PORT : pagePort);

    return { wsHost: overrides.host || page.hostname, wsPort: port, wssPort: port, forceTLS };
}
