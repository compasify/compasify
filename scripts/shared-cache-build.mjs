import { execFileSync, spawn } from 'node:child_process';

const LOCK_WAIT = /waiting for file lock on (?:build|artifact) directory/i;

// On Windows `cargo` is a rustup proxy, so killing it alone would leave the real Cargo waiting.
function killTree(child) {
    if (process.platform !== 'win32') {
        child.kill();
        return;
    }
    try {
        execFileSync('taskkill', ['/PID', String(child.pid), '/T', '/F'], { stdio: 'ignore' });
    } catch {}
}

/**
 * Build the app in the cache that tests use. Resolves to false, without waiting, when another
 * session is compiling there; rejects when the build itself fails.
 */
export function buildInSharedCache(targetDir, args, options = {}) {
    return new Promise((resolve, reject) => {
        const color = process.stderr.isTTY ? { CARGO_TERM_COLOR: 'always' } : {};
        const child = spawn('cargo', ['build', '--target-dir', targetDir, ...args], {
            ...options,
            env: { ...process.env, ...color },
            stdio: ['inherit', 'inherit', 'pipe'],
        });
        let busy = false;
        let recent = '';
        child.stderr.on('data', (chunk) => {
            if (busy) return;
            recent = (recent + chunk).slice(-4096);
            if (LOCK_WAIT.test(recent)) {
                busy = true;
                killTree(child);
                return;
            }
            process.stderr.write(chunk);
        });
        child.on('error', reject);
        child.on('close', (code) => {
            if (busy) resolve(false);
            else if (code === 0) resolve(true);
            else reject(new Error(`cargo build failed with exit code ${code}`));
        });
    });
}
