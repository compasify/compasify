import { useCallback, useEffect, useLayoutEffect, useRef, useState } from 'react';
import { Button } from '@/components/ui/button';
import { useTranslation } from '@/i18n';
import { local } from '@/lib/managedApps';
import { makeGate, panelPost, sessionFor, type PanelSession } from '@/lib/testCasesBridge';
import type { Locale } from '@/types/auth';

const now = () => Math.floor(Date.now() / 1000);

function Frame({ session, locale, onFailure }: { session: PanelSession; locale: Locale; onFailure: () => void }) {
    const frame = useRef<HTMLIFrameElement>(null);
    const current = useRef(session);
    useLayoutEffect(() => {
        current.current = session;
    }, [session]);
    const { digest, origin, can_edit: edit } = session;
    useLayoutEffect(() => {
        const element = frame.current;
        const child = element?.contentWindow;
        if (!element || !child) {
            onFailure();
            return;
        }
        const controller = new AbortController();
        const { signal } = controller;
        const nonce = crypto.randomUUID();
        const gate = makeGate(child, origin, nonce, edit);
        const deadline = window.setTimeout(fail, 20_000);
        let initialized = false;
        function fail() {
            if (signal.aborted) return;
            controller.abort();
            onFailure();
        }
        function send(message: unknown) {
            if (!signal.aborted && frame.current?.contentWindow === child) child?.postMessage(message, origin);
        }
        function theme() {
            return document.documentElement.classList.contains('dark') ? 'dark' : 'light';
        }
        const observer = new MutationObserver(() => {
            if (initialized) send({ type: 'cases/theme', nonce, theme: theme() });
        });
        observer.observe(document.documentElement, { attributes: true, attributeFilter: ['class'] });
        element.addEventListener(
            'load',
            () => {
                // A second navigation must never acquire this frame's channel.
                if (initialized || current.current.expires_at <= now()) return fail();
                initialized = true;
                send({ type: 'cases/init', nonce, locale, edit, theme: theme() });
            },
            { signal },
        );
        window.addEventListener(
            'message',
            (event) => {
                if (!initialized || document.hidden || frame.current?.contentWindow !== child) return;
                const command = gate.receive(event, Date.now());
                if (!command) return;
                const { issue_id, installation, generation, nonce: token, expires_at } = current.current;
                if (expires_at <= now()) return fail();
                void panelPost(
                    'invoke',
                    {
                        issue_id,
                        installation,
                        generation,
                        nonce: token,
                        operation_key: crypto.randomUUID(),
                        command,
                    },
                    signal,
                )
                    .then((page) => {
                        if (signal.aborted) return;
                        if (current.current.expires_at <= now() || document.hidden) return fail();
                        window.clearTimeout(deadline);
                        send(gate.complete(page));
                    })
                    .catch(fail);
            },
            { signal },
        );
        return () => {
            controller.abort();
            observer.disconnect();
            window.clearTimeout(deadline);
        };
    }, [digest, origin, edit, locale, onFailure]);
    return (
        <iframe
            ref={frame}
            title={locale === 'vi' ? 'Ca kiểm thử' : 'Test cases'}
            src={origin + '/apps/test-cases/frame/' + digest}
            sandbox="allow-scripts allow-same-origin"
            referrerPolicy="no-referrer"
            className="block h-80 w-full rounded-md border border-[var(--border-subtle)]"
        />
    );
}

type Context = { issue: number; actor: number; canEdit: boolean };

export function TestCasesPanel({ issue, actor, canEdit }: Context) {
    const { locale } = useTranslation();
    const t = local(locale === 'vi');
    const [session, setSession] = useState<PanelSession | null>(null);
    const [attempt, setAttempt] = useState(0);
    const [failed, setFailed] = useState(false);
    const [visible, setVisible] = useState(false);
    const fail = useCallback(() => {
        setSession(null);
        setFailed(true);
    }, []);
    useEffect(() => {
        if (failed) return;
        let request: AbortController | undefined;
        let timer: number | undefined;
        let expiry: number | undefined;
        let open = false;
        function refresh() {
            request?.abort();
            window.clearTimeout(timer);
            if (document.hidden) {
                setVisible(false);
                return;
            }
            request = new AbortController();
            const { signal } = request;
            void panelPost('session', { issue_id: issue }, signal)
                .then((data) => {
                    if (signal.aborted) return;
                    const next = sessionFor(data, issue, actor, window.location.origin, now());
                    window.clearTimeout(expiry);
                    if (!next) {
                        open = false;
                        setSession(null);
                        return;
                    }
                    open = true;
                    setSession({ ...next, can_edit: next.can_edit && canEdit });
                    setVisible(true);
                    expiry = window.setTimeout(fail, next.expires_at * 1000 - Date.now());
                    timer = window.setTimeout(refresh, 30_000);
                })
                .catch(() => {
                    if (!signal.aborted && open) fail();
                });
        }
        refresh();
        document.addEventListener('visibilitychange', refresh);
        return () => {
            request?.abort();
            window.clearTimeout(timer);
            window.clearTimeout(expiry);
            document.removeEventListener('visibilitychange', refresh);
        };
    }, [issue, actor, canEdit, attempt, failed, fail]);

    if (!failed && !session) return null;
    return (
        <section className="space-y-2 border-t border-[var(--border-subtle)] pt-3" data-testid="test-cases-panel">
            <h3 className="text-xs font-semibold">{t('Test cases', 'Ca kiểm thử')}</h3>
            {failed ? (
                <div role="alert" className="space-y-2 text-xs">
                    <p>
                        {t(
                            'Connection lost. Check the latest results before trying again.',
                            'Mất kết nối. Kiểm tra kết quả mới nhất trước khi thử lại.',
                        )}
                    </p>
                    <Button
                        type="button"
                        size="sm"
                        variant="outline"
                        onClick={() => {
                            setFailed(false);
                            setAttempt((n) => n + 1);
                        }}
                    >
                        {t('Reload panel', 'Tải lại khung')}
                    </Button>
                </div>
            ) : (
                session && (
                    <div hidden={!visible}>
                        <Frame
                            key={[
                                session.origin,
                                session.installation,
                                session.generation,
                                session.digest,
                                session.can_edit,
                                locale,
                            ].join(':')}
                            session={session}
                            locale={locale}
                            onFailure={fail}
                        />
                    </div>
                )
            )}
        </section>
    );
}
