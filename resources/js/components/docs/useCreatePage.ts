import { router } from '@inertiajs/react';
import { useState } from 'react';
import { toast } from 'sonner';
import { useTranslation } from '@/i18n';
import { docsIndexUrl, docsRequest } from '@/lib/docsApi';
import type { CreatedPageResponse, DocsSpace, TipTapDoc } from '@/types/docs';

export type CreatePageOptions = {
    parentId?: number | null;
    templateId?: number | null;
    title?: string;
    contentJson?: TipTapDoc | null;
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
        if (options.title) body.title = options.title;
        if (options.contentJson) body.content_json = options.contentJson;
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
