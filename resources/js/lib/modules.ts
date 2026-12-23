/** The optional module behind the last part of a menu address, or behind a project tab. */
const MODULE_BY_NAME: Record<string, string> = {
    crm: 'crm',
    goals: 'goals',
    'resource-planner': 'resources',
    capacity: 'resources',
    financials: 'financials',
    governance: 'governance',
    blueprints: 'governance',
    'governance-bundles': 'governance',
    discovery: 'discovery',
    health: 'health',
    'mission-control': 'health',
};

/** Whether a menu address or project tab should be offered; the server hides the rest as well. */
export function isModuleEnabled(enabled: string[] | undefined, hrefOrTab: string): boolean {
    const name = hrefOrTab.split('?')[0].split('/').pop() ?? '';
    const module = Object.hasOwn(MODULE_BY_NAME, name) ? MODULE_BY_NAME[name] : undefined;
    return module === undefined || (enabled ?? []).includes(module);
}
