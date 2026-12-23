import type { ImportedDocDraftDto } from '@/types/enterprise-integrations';

export interface ConfluenceDraftTreeNode {
    draft: ImportedDocDraftDto;
    children: ConfluenceDraftTreeNode[];
    depth: number;
}

const naturalTitleCompare = (a: ImportedDocDraftDto, b: ImportedDocDraftDto): number => {
    const titleCmp = a.title.localeCompare(b.title, undefined, { numeric: true, sensitivity: 'base' });
    if (titleCmp !== 0) return titleCmp;
    return a.id - b.id;
};

/**
 * Builds a cycle-safe, naturally sorted parent-child tree from Confluence imported drafts
 * using `parent_external_id -> external_page_id`. Drafts whose parent is missing or outside
 * the set are placed at the root level.
 */
export function buildConfluenceDraftTree(drafts: ImportedDocDraftDto[]): ConfluenceDraftTreeNode[] {
    if (drafts.length === 0) return [];

    // Prefer the latest draft if the same external_page_id appears more than once in the set
    const byExternalId = new Map<string, ImportedDocDraftDto>();
    for (const draft of drafts) {
        const known = byExternalId.get(draft.external_page_id);
        if (!known || known.id < draft.id) byExternalId.set(draft.external_page_id, draft);
    }

    const childrenByParent = new Map<string, ImportedDocDraftDto[]>();
    const roots: ImportedDocDraftDto[] = [];

    for (const draft of byExternalId.values()) {
        const parentExt = draft.parent_external_id?.trim() || null;
        if (parentExt && parentExt !== draft.external_page_id && byExternalId.has(parentExt)) {
            const list = childrenByParent.get(parentExt) ?? [];
            list.push(draft);
            childrenByParent.set(parentExt, list);
        } else {
            roots.push(draft);
        }
    }

    const visited = new Set<string>();

    const buildNode = (draft: ImportedDocDraftDto, depth: number): ConfluenceDraftTreeNode => {
        visited.add(draft.external_page_id);
        const childDrafts = [...(childrenByParent.get(draft.external_page_id) ?? [])].sort(naturalTitleCompare);
        const children: ConfluenceDraftTreeNode[] = [];
        for (const child of childDrafts) {
            if (!visited.has(child.external_page_id)) {
                children.push(buildNode(child, depth + 1));
            }
        }
        return { draft, children, depth };
    };

    const tree: ConfluenceDraftTreeNode[] = [...roots].sort(naturalTitleCompare).map((root) => buildNode(root, 0));

    // Any remaining nodes formed a cycle; attach them cleanly at root so no draft is ever lost
    const orphans = [...byExternalId.values()]
        .filter((d) => !visited.has(d.external_page_id))
        .sort(naturalTitleCompare);
    for (const orphan of orphans) {
        if (!visited.has(orphan.external_page_id)) {
            tree.push(buildNode(orphan, 0));
        }
    }

    return tree;
}

/**
 * Filters a draft tree by title/id query, keeping any node that matches OR has a matching descendant.
 */
export function filterConfluenceDraftTree(nodes: ConfluenceDraftTreeNode[], query: string): ConfluenceDraftTreeNode[] {
    const trimmed = query.trim().toLowerCase();
    if (!trimmed) return nodes;

    const filterNodes = (list: ConfluenceDraftTreeNode[]): ConfluenceDraftTreeNode[] => {
        const kept: ConfluenceDraftTreeNode[] = [];
        for (const node of list) {
            const filteredChildren = filterNodes(node.children);
            const selfMatches =
                node.draft.title.toLowerCase().includes(trimmed) ||
                node.draft.external_page_id.toLowerCase().includes(trimmed);
            if (selfMatches || filteredChildren.length > 0) {
                kept.push({ ...node, children: filteredChildren });
            }
        }
        return kept;
    };

    return filterNodes(nodes);
}

/**
 * Collects all draft `external_page_id`s that have children (for Expand/Collapse All controls).
 */
export function collectExpandableNodeIds(nodes: ConfluenceDraftTreeNode[]): string[] {
    const ids: string[] = [];
    const walk = (list: ConfluenceDraftTreeNode[]) => {
        for (const node of list) {
            if (node.children.length > 0) {
                ids.push(node.draft.external_page_id);
                walk(node.children);
            }
        }
    };
    walk(nodes);
    return ids;
}
