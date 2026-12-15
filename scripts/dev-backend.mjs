import { spawn, execFileSync } from 'node:child_process';
import { once } from 'node:events';
import { copyFileSync, existsSync, mkdirSync, unwatchFile, watchFile, writeFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { sync } from './native-apps-sync.mjs';

const mode = process.argv[2];
const commands = { server: [], queue: ['queue:work'], reverb: ['reverb:start'], scheduler: ['schedule:work'] };
const roles = mode === 'full' ? Object.keys(commands) : mode === 'default' ? ['server', 'queue'] : [mode];
const suffix = process.platform === 'win32' ? '.exe' : '';
const binary = resolve(`target/debug/compasify${suffix}`);
const runtime = resolve('target/dev-runtime');
const marker = resolve(runtime, 'refresh');

function build() {
    sync(process.cwd(), process.env.NATIVE_APPS);
    execFileSync('cargo', ['build', '--target-dir', 'target', '--bin', 'compasify'], { stdio: 'inherit' });
}

async function serve() {
    if (!Object.hasOwn(commands, roles[0])) throw new Error(`Unknown backend mode: ${mode}`);
    // Cargo is incremental; an earlier failed refresh must never restart a stale registry.
    build();
    let children = [];
    let stopping = false;
    let slot = 0;

    async function stopChildren() {
        const old = children;
        children = [];
        await Promise.all(
            old.map(async (child) => {
                if (child.exitCode !== null || child.signalCode !== null || !child.pid) return;
                const exited = once(child, 'exit');
                child.kill();
                const timeout = setTimeout(() => child.kill('SIGKILL'), 5000);
                await exited;
                clearTimeout(timeout);
            }),
        );
    }

    async function shutdown(code) {
        if (stopping) return;
        stopping = true;
        unwatchFile(marker);
        process.exitCode = code;
        await stopChildren();
    }

    async function restart() {
        if (stopping) return;
        // Stage first: Windows locks running executables. Reuse two slots to bound disk usage.
        const snapshot = resolve(runtime, `${mode}-${slot}${suffix}`);
        copyFileSync(binary, snapshot);
        slot = 1 - slot;
        await stopChildren();
        if (stopping) return;
        console.log(`Starting ${roles.join(', ')}. Run npm run dev:refresh to reload Rust.`);
        for (const role of roles) {
            const child = spawn(snapshot, commands[role], { stdio: 'inherit' });
            children.push(child);
            child.on('error', (error) => {
                console.error(role, error);
                void shutdown(1);
            });
            child.on('exit', (code, signal) => {
                if (!children.includes(child)) return;
                console.error(`${role} exited: ${signal ?? code}`);
                void shutdown(code ?? 1);
            });
        }
    }

    process.on('SIGINT', () => shutdown(0));
    process.on('SIGTERM', () => shutdown(0));
    if (!existsSync(marker)) writeFileSync(marker, '');
    let pending = restart();
    watchFile(marker, { interval: 1000 }, (current, previous) => {
        if (!current.nlink || current.mtimeMs === previous.mtimeMs) return;
        pending = pending.then(restart).catch((error) => console.error('Backend refresh failed:', error));
    });
    await pending;
}

mkdirSync(runtime, { recursive: true });
if (mode === 'refresh') {
    build();
    writeFileSync(marker, String(Date.now()));
    console.log('Build succeeded. Notified local backend sessions.');
} else {
    await serve();
}
