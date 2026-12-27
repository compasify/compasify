import { useEffect, useState } from 'react';
import { InterfaceEditor } from '@/components/interface-design/InterfaceEditor';
import { Skeleton } from '@/components/ui/skeleton';
import { TooltipProvider } from '@/components/ui/tooltip';
import { useTranslation } from '@/i18n';
import { type InterfaceSession, openSession } from '@/lib/interface-design/session';
import type { PublicDocsShowPayload } from '@/types/docs';

/** An interface design behind a public link: to look at and to play, not to change. */
export function PublicInterface({
    design,
    title,
}: {
    design: NonNullable<PublicDocsShowPayload['interface']>;
    title: string;
}) {
    const { t } = useTranslation();
    const { file_url: fileUrl, fonts } = design;
    const [session, setSession] = useState<InterfaceSession | null>(null);
    const [failed, setFailed] = useState(false);

    useEffect(() => {
        if (!fileUrl) return;
        let made: InterfaceSession | null = null;
        let active = true;
        const open = async () => {
            const answer = await fetch(fileUrl, { credentials: 'same-origin' });
            if (!answer.ok) throw new Error(`The design answered ${answer.status}`);
            const file = new File([await answer.blob()], 'design.fig');
            made = await openSession(file, { editable: false, userName: '', fonts });
            if (active) setSession(made);
            else made.dispose();
        };
        open().catch((reason: unknown) => {
            console.error(reason);
            if (active) setFailed(true);
        });
        return () => {
            active = false;
            made?.dispose();
        };
    }, [fileUrl, fonts]);

    const message = design.is_waiting
        ? t('design.waitsForApproval')
        : !fileUrl
          ? t('interface.public.empty')
          : failed
            ? t('interface.file.openFailed')
            : null;
    if (message) return <p className="m-auto p-6 text-center text-sm text-[var(--text-secondary)]">{message}</p>;
    if (!session) return <Skeleton className="min-h-0 w-full flex-1 rounded-none" />;
    return (
        <PublicInterfaceView
            session={session}
            title={title}
            onFailed={(reason) => {
                console.error(reason);
                setFailed(true);
            }}
        />
    );
}

export function PublicInterfaceView({
    session,
    title,
    onFailed,
}: {
    session: InterfaceSession;
    title: string;
    onFailed: (reason: unknown) => void;
}) {
    return (
        // Public pages have none of the app's own frame, which provides this elsewhere.
        <TooltipProvider>
            <InterfaceEditor
                session={session}
                title={title}
                editable={false}
                playsAtOnce={new URLSearchParams(window.location.search).has('play')}
                onFailed={onFailed}
            />
        </TooltipProvider>
    );
}
