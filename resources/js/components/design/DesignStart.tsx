import { RefreshCw, Sparkles } from 'lucide-react';
import { useState } from 'react';
import { Button } from '@/components/ui/button';
import { Textarea } from '@/components/ui/textarea';
import { useTranslation } from '@/i18n';
import { fromUnit } from '@/lib/design/geometry';
import type { PaperSize } from '@/lib/design/presets';
import { useDesignEditor } from './DesignContext';
import { CustomSize, SizeList } from './DesignDialogs';
import { useAssist } from './DesignPanels';

/** The first screen of an empty design: pick a paper size, or say what to make. */
export function DesignStart({ aiEnabled, onDone }: { aiEnabled: boolean; onDone: () => void }) {
    const { t } = useTranslation();
    const { store } = useDesignEditor();
    const { ask, busy } = useAssist();
    const [prompt, setPrompt] = useState('');
    const pick = (size: PaperSize) => {
        const set = {
            width: fromUnit(size.width, size.unit),
            height: fromUnit(size.height, size.unit),
            unit: size.unit,
        };
        store.run([{ op: 'update_design', set }]);
        onDone();
    };
    return (
        <div className="min-h-0 flex-1 overflow-y-auto bg-[var(--bg-canvas)]" data-testid="design-start">
            <div className="mx-auto max-w-4xl space-y-6 px-6 py-8">
                {aiEnabled && (
                    <form
                        className="space-y-2"
                        onSubmit={(event) => {
                            event.preventDefault();
                            void ask(prompt).then((ok) => ok && onDone());
                        }}
                    >
                        <h2 className="text-lg font-semibold">{t('design.start.describe')}</h2>
                        <Textarea
                            value={prompt}
                            rows={3}
                            maxLength={4000}
                            disabled={busy}
                            placeholder={t('design.start.placeholder')}
                            aria-label={t('design.start.describe')}
                            onChange={(event) => setPrompt(event.target.value)}
                        />
                        <Button type="submit" disabled={busy || !prompt.trim()}>
                            {busy ? <RefreshCw className="h-4 w-4 animate-spin" /> : <Sparkles className="h-4 w-4" />}
                            {t(busy ? 'design.ai.working' : 'design.ai.go')}
                        </Button>
                    </form>
                )}
                <div className="space-y-5">
                    <h2 className="text-lg font-semibold">{t('design.start.size')}</h2>
                    <SizeList onPick={pick} />
                    <CustomSize width={794} height={1123} unit="mm" label={t('design.start.go')} onPick={pick} />
                </div>
            </div>
        </div>
    );
}
