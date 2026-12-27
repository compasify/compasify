import type { SharedStyleKind } from '@open-pencil/scene-graph';
import { MIXED } from '@open-pencil/vue/controls/node-props';
import { useSharedStyleBinding } from '@open-pencil/vue/controls/shared-style';
import { useTranslation } from '@/i18n';
import { observed, useEngine } from './engine';
import { Choose } from './fields';

const NONE = 'none';

/** The style of the file that a fill, stroke, text or effect follows. Nothing in a file without any. */
export const SharedStyle = observed(function SharedStyle({ kind }: { kind: SharedStyleKind }) {
    const { t } = useTranslation();
    const { styles, styleId, bind, unbind } = useEngine(() => useSharedStyleBinding(kind));
    if (styles.value.length === 0) return null;
    const current = styleId.value;
    return (
        <Choose
            label={t('interface.style.title')}
            value={current === MIXED ? MIXED : (current ?? NONE)}
            options={[[NONE, t('interface.style.none')], ...styles.value.map(({ id, name }) => [id, name] as const)]}
            onChange={(id) => (id === NONE ? unbind() : bind(id))}
        />
    );
});
