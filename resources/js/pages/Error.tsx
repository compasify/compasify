interface Props {
    error: {
        status: number;
        message: string;
    };
}

export default function Error({ error }: Props) {
    return (
        <div className="flex min-h-screen items-center justify-center bg-[var(--bg-canvas)] px-6 text-[var(--text-primary)]">
            <main className="flex items-center gap-4 text-[var(--text-muted)]">
                <span className="border-r border-[var(--border-default)] pr-4 text-lg font-semibold text-[var(--text-primary)]">
                    {error.status}
                </span>
                <p className="text-sm">{error.message}</p>
            </main>
        </div>
    );
}
