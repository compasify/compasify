import '@/types/auth';

declare module '@/types/auth' {
    interface SharedAuth {
        isGuest?: boolean;
    }
}
