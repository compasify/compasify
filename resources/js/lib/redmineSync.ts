import { request } from '@/lib/sync';

export const modes = ['mirror', 'bidirectional', 'paused'] as const;
export const strategies = ['queue', 'source_wins', 'compasify_wins', 'last_write_wins'] as const;
export type Mode = (typeof modes)[number];
export type Strategy = (typeof strategies)[number];
export type Side = 'source' | 'compasify';
export type Conflict = {
    id: string;
    issue_key: string;
    field: 'subject' | 'status';
    source: string;
    local: string;
    seal: string;
};
export type SyncStatus = {
    available: boolean;
    transport?: 'sandbox' | 'live';
    mode: Mode;
    strategy: Strategy;
    generation: string;
    pending: number;
    uncertain: number;
    blocked: number;
    conflicts: Conflict[];
};
export type Command =
    | { action: 'mode'; mode: Mode; strategy: Strategy }
    | { action: 'cycle' }
    | { action: 'resolve'; id: string; choice: Side };

function token(value: string) {
    return typeof value === 'string' && value.length > 0;
}

// The server filters by permission. Never retain a diff for an unsupported
// mode, an unresolved write, or a field that this UI cannot review.
function snapshot(data: SyncStatus): SyncStatus {
    const { available, mode, strategy, generation, pending, uncertain, blocked } = data;
    if (
        !modes.includes(mode) ||
        !strategies.includes(strategy) ||
        !token(generation) ||
        !/^(0|[1-9]\d*)$/.test(generation) ||
        ![pending, uncertain, blocked].every((n) => Number.isSafeInteger(n) && n >= 0)
    ) {
        throw new Error('Invalid sync status');
    }
    const conflicts: Conflict[] = [];
    if (available === true && mode === 'bidirectional' && !uncertain) {
        const seen = new Set<string>();
        for (const { id, issue_key, field, source, local, seal } of data.conflicts) {
            if (
                !token(id) ||
                !/^[1-9]\d*$/.test(id) ||
                seen.has(id) ||
                !token(issue_key) ||
                !token(seal) ||
                !/^[a-f0-9]{64}$/.test(seal) ||
                (field !== 'subject' && field !== 'status') ||
                typeof source !== 'string' ||
                typeof local !== 'string'
            ) {
                throw new Error('Invalid conflict');
            }
            seen.add(id);
            conflicts.push({ id, issue_key, field, source, local, seal });
        }
    }
    return {
        available: available === true,
        transport: data.transport === 'live' ? 'live' : 'sandbox',
        mode,
        strategy,
        generation,
        pending,
        uncertain,
        blocked,
        conflicts,
    };
}

function payload(status: SyncStatus, command: Command) {
    const { generation, available, uncertain, mode } = status;
    if (
        !available &&
        mode !== 'mirror' &&
        generation !== '0' &&
        !uncertain &&
        command.action === 'mode' &&
        command.mode === 'mirror'
    ) {
        return { mode: 'mirror', strategy: status.strategy, generation };
    }
    if (available === true) {
        if (command.action === 'mode' && !uncertain) {
            return { mode: command.mode, strategy: command.strategy, generation };
        }
        if (mode === 'bidirectional') {
            if (command.action === 'cycle') return { generation };
            if (command.action === 'resolve' && !uncertain) {
                const conflict = status.conflicts.find(({ id }) => id === command.id);
                if (conflict) return { id: conflict.id, seal: conflict.seal, choice: command.choice, generation };
            }
        }
    }
    throw new Error('Action unavailable');
}

export async function redmineSync(connection: number, mutation?: { status: SyncStatus; command: Command }) {
    const base = `redmine/${connection}/`;
    if (mutation) {
        const { status, command } = mutation;
        try {
            const result = await request<SyncStatus>(base + command.action, payload(status, command));
            return { status: snapshot(result), stale: false };
        } catch (code) {
            // Another reviewer, a changed issue or an unconfirmed write.
            // Refresh once, never retry the mutation with a new seal.
            if (code !== 409) throw code;
        }
    }
    return { status: snapshot(await request<SyncStatus>(base + 'conflicts')), stale: Boolean(mutation) };
}
