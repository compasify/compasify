import { router } from '@inertiajs/react';
import { useState } from 'react';
import { toast } from 'sonner';
import { useTranslation } from '@/i18n';
import { docsIndexUrl, docsRequest } from '@/lib/docsApi';
import type { CreatedPageResponse, DocsSpace, PageContentType, TipTapDoc } from '@/types/docs';

export type CreatePageOptions = {
    parentId?: number | null;
    templateId?: number | null;
    templateInputs?: Record<string, string>;
    title?: string;
    contentJson?: TipTapDoc | null;
    contentType?: PageContentType;
    spaceId?: number | null;
    spaceKey?: string | null;
    navigate?: boolean;
};

export function useCreatePage(space: DocsSpace) {
    const { t } = useTranslation();
    const [creating, setCreating] = useState(false);

    const createPage = async (options: CreatePageOptions = {}): Promise<CreatedPageResponse | null> => {
        setCreating(true);
        const body: Record<string, unknown> = {};
        if (options.parentId) body.parent_id = options.parentId;
        if (options.templateId) body.template_id = options.templateId;
        if (options.templateInputs && Object.keys(options.templateInputs).length > 0) {
            body.template_inputs = options.templateInputs;
        }
        if (options.title) body.title = options.title;
        if (options.contentJson) body.content_json = options.contentJson;
        if (options.contentType) body.content_type = options.contentType;
        const effectiveSpaceId = options.spaceId ?? space.id;
        const effectiveSpaceKey = options.spaceKey ?? space.key;
        if (effectiveSpaceId) body.space_id = effectiveSpaceId;
        if (effectiveSpaceKey) body.space_key = effectiveSpaceKey;

        const res = await docsRequest<CreatedPageResponse>(
            'POST',
            docsIndexUrl(space.scope, space.project?.id ?? null),
            body,
        );
        setCreating(false);
        if (!res.ok || !res.data) {
            toast.error(res.message ?? t('docs.errors.createFailed'));
            return null;
        }
        if (options.navigate !== false) {
            router.visit(res.data.url);
        }
        return res.data;
    };

    return { createPage, creating };
}
