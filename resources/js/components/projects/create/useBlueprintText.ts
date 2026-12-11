import { useCallback } from 'react';
import { type TranslationKey, useTranslation } from '@/i18n';
import type { ProjectTemplateBlueprintDto } from '@/types/org';

export function useBlueprintText() {
    const { t } = useTranslation();

    const translate = useCallback(
        (bp: ProjectTemplateBlueprintDto, explicitKey: string, group: string, fallback: string) => {
            if (bp.is_custom) return fallback;
            const candidates = [
                explicitKey && (explicitKey.includes('.') ? explicitKey : `templates.${group}.${explicitKey}`),
                `templates.${group}.${bp.key}`,
            ].filter(Boolean) as string[];
            for (const candidate of candidates) {
                const translated = t(candidate as TranslationKey);
                if (translated !== candidate) return translated;
            }
            return fallback;
        },
        [t],
    );

    const nameOf = useCallback(
        (bp: ProjectTemplateBlueprintDto) => translate(bp, bp.name_key, 'builtInNames', bp.display_name),
        [translate],
    );

    const descriptionOf = useCallback(
        (bp: ProjectTemplateBlueprintDto) =>
            translate(bp, bp.description_key, 'builtInDescriptions', bp.display_description),
        [translate],
    );

    return { nameOf, descriptionOf };
}
