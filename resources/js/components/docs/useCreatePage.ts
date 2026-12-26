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
    iconEmoji?: string;
    contentJson?: TipTapDoc | null;
    contentType?: PageContentType;
    externalUrl?: string;
    setAsSpaceHome?: boolean;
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
        // The server only knows an English name for a new data table.
        const title = options.title ?? (options.contentType === 'database' ? t('docs.database.defaultTitle') : null);
        if (title) body.title = title;
        if (options.iconEmoji) body.icon_emoji = options.iconEmoji;
        if (options.contentJson) body.content_json = options.contentJson;
        if (options.contentType) body.content_type = options.contentType;
        if (options.externalUrl) body.external_url = options.externalUrl;
        if (options.setAsSpaceHome) body.set_as_space_home = true;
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
            const isRich =
                !res.data.content_type || res.data.content_type === 'page' || res.data.content_type === 'blog_post';
            const targetUrl = isRich ? `${res.data.url}${res.data.url.includes('?') ? '&' : '?'}edit=1` : res.data.url;
            router.visit(targetUrl);
        }
        return res.data;
    };

    return { createPage, creating };
}
