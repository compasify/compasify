import type { ReactNode } from 'react';

export interface ProjectSpaceArtwork {
    key: string;
    label: string;
    bg: string;
    render: () => ReactNode;
}

export const PROJECT_SPACE_ARTWORKS: readonly ProjectSpaceArtwork[] = [
    {
        key: 'ufo',
        label: 'UFO',
        bg: '#1EBED7',
        render: () => (
            <svg viewBox="0 0 40 40" className="h-full w-full" aria-hidden="true">
                <rect width="40" height="40" fill="#1EBED7" />
                <ellipse cx="20" cy="33" rx="8" ry="2.2" fill="#0E8DA3" opacity="0.45" />
                <path d="M12 20c0-5.2 3.6-9.5 8-9.5s8 4.3 8 9.5" fill="#CCF4FA" />
                <path d="M16 19.5c0-3 1.8-5.5 4-5.5s4 2.5 4 5.5" fill="#6554C0" />
                <circle cx="20" cy="16.8" r="2.2" fill="#FFFFFF" />
                <circle cx="20" cy="16.8" r="1.1" fill="#172B4D" />
                <ellipse cx="20" cy="22" rx="13" ry="4.5" fill="#6554C0" />
                <ellipse cx="20" cy="21" rx="11.5" ry="3" fill="#8777D9" />
                <circle cx="12.5" cy="22" r="1.4" fill="#FFDD57" />
                <circle cx="20" cy="23.2" r="1.4" fill="#FFDD57" />
                <circle cx="27.5" cy="22" r="1.4" fill="#FFDD57" />
                <path d="M15 25.5h10l-1.5 3h-7l-1.5-3Z" fill="#403294" />
            </svg>
        ),
    },
    {
        key: 'parrot',
        label: 'Parrot',
        bg: '#6554C0',
        render: () => (
            <svg viewBox="0 0 40 40" className="h-full w-full" aria-hidden="true">
                <rect width="40" height="40" fill="#6554C0" />
                <circle cx="20" cy="20" r="13" fill="#2684FF" />
                <path d="M20 7a13 13 0 0 1 13 13c0 7.2-5.8 13-13 13V7Z" fill="#F7C631" />
                <path d="M20 12c-5 0-9 3.8-9 8.5S15 29 20 29V12Z" fill="#FFFFFF" />
                <path d="M20 15c4.5 0 8.2 3.2 8.2 7.5 0 1.4-.4 2.7-1.1 3.8-2.2-.8-4.5-1.3-7.1-1.3V15Z" fill="#FF8B00" />
                <path d="M20 22.5c2.8 0 5.3.6 7.1 1.7-1.3 2.8-4 4.8-7.1 4.8v-6.5Z" fill="#DE350B" />
                <circle cx="15.8" cy="18.5" r="2.2" fill="#172B4D" />
                <circle cx="16.4" cy="17.8" r="0.7" fill="#FFFFFF" />
                <path d="M12 10.5c2.2-2.2 5.2-3.5 8-3.5v4.5c-2.5 0-5.4.6-8-1Z" fill="#00C7E6" />
            </svg>
        ),
    },
    {
        key: 'cloud',
        label: 'Cloud',
        bg: '#2684FF',
        render: () => (
            <svg viewBox="0 0 40 40" className="h-full w-full" aria-hidden="true">
                <rect width="40" height="40" fill="#2684FF" />
                <path
                    d="M11.5 29h17.5a6 6 0 0 0 1.1-11.9A7.8 7.8 0 0 0 15 15.2a5.5 5.5 0 0 0-3.5 13.8Z"
                    fill="#FFFFFF"
                />
                <circle cx="16.5" cy="22" r="1.3" fill="#172B4D" />
                <circle cx="23.5" cy="22" r="1.3" fill="#172B4D" />
                <ellipse cx="14.2" cy="23.8" rx="1.6" ry="0.9" fill="#FF8F73" opacity="0.85" />
                <ellipse cx="25.8" cy="23.8" rx="1.6" ry="0.9" fill="#FF8F73" opacity="0.85" />
                <path
                    d="M18.4 23.6c.8 1 2.4 1 3.2 0"
                    stroke="#172B4D"
                    strokeWidth="1.3"
                    strokeLinecap="round"
                    fill="none"
                />
            </svg>
        ),
    },
    {
        key: 'disc',
        label: 'Vinyl',
        bg: '#F25C3B',
        render: () => (
            <svg viewBox="0 0 40 40" className="h-full w-full" aria-hidden="true">
                <rect width="40" height="40" fill="#F25C3B" />
                <circle cx="20" cy="20" r="13.5" fill="#172B4D" />
                <circle cx="20" cy="20" r="10.2" fill="none" stroke="#2C3E5D" strokeWidth="1.2" />
                <path d="M11 12.5A12 12 0 0 1 18.5 8.2L19.5 15A5 5 0 0 0 16 17Z" fill="#FFFFFF" opacity="0.9" />
                <path d="M29 27.5A12 12 0 0 1 21.5 31.8L20.5 25A5 5 0 0 0 24 23Z" fill="#FFFFFF" opacity="0.9" />
                <circle cx="20" cy="20" r="5" fill="#00C7E6" />
                <circle cx="20" cy="20" r="2" fill="#172B4D" />
            </svg>
        ),
    },
    {
        key: 'code',
        label: 'Code',
        bg: '#F25C3B',
        render: () => (
            <svg viewBox="0 0 40 40" className="h-full w-full" aria-hidden="true">
                <rect width="40" height="40" fill="#F25C3B" />
                <rect x="8" y="9" width="26" height="24" rx="3" fill="#1D2B45" />
                <rect x="8" y="9" width="26" height="5.5" rx="2" fill="#E9EDF2" />
                <circle cx="11.5" cy="11.8" r="1.1" fill="#F25C3B" />
                <circle cx="15" cy="11.8" r="1.1" fill="#F7C631" />
                <circle cx="18.5" cy="11.8" r="1.1" fill="#36B37E" />
                <rect x="11" y="18" width="8" height="2.2" rx="1.1" fill="#4C9AFF" />
                <rect x="21" y="18" width="9" height="2.2" rx="1.1" fill="#FFDD57" />
                <rect x="14" y="22.5" width="12" height="2.2" rx="1.1" fill="#FFFFFF" />
                <rect x="11" y="27" width="6" height="2.2" rx="1.1" fill="#FF8F73" />
                <rect x="19" y="27" width="8" height="2.2" rx="1.1" fill="#79F2C0" />
            </svg>
        ),
    },
    {
        key: 'coffee',
        label: 'Coffee',
        bg: '#1EBED7',
        render: () => (
            <svg viewBox="0 0 40 40" className="h-full w-full" aria-hidden="true">
                <rect width="40" height="40" fill="#1EBED7" />
                <path
                    d="M13.5 14h13l-1.8 18.5a1.5 1.5 0 0 1-1.5 1.3h-6.4a1.5 1.5 0 0 1-1.5-1.3L13.5 14Z"
                    fill="#FFFFFF"
                />
                <path d="M14.3 20h11.4l-.8 8.2H15.1L14.3 20Z" fill="#F25C3B" />
                <circle cx="20" cy="24.1" r="2.2" fill="#FFFFFF" />
                <rect x="11.5" y="11" width="17" height="3.2" rx="1.4" fill="#1D2B45" />
                <path d="M14 8.5h12l1 2.8H13l1-2.8Z" fill="#2C3E5D" />
            </svg>
        ),
    },
    {
        key: 'easel',
        label: 'Design',
        bg: '#F7C631',
        render: () => (
            <svg viewBox="0 0 40 40" className="h-full w-full" aria-hidden="true">
                <rect width="40" height="40" fill="#F7C631" />
                <path d="M19 6h2v27h-2zM14 27l-3 7h2.5l2.8-7zm12 0 3 7h-2.5l-2.8-7z" fill="#253858" />
                <rect x="9.5" y="10" width="21" height="16" rx="2" fill="#FFFFFF" />
                <rect x="11.5" y="12" width="17" height="12" rx="1" fill="#DEEBFF" />
                <circle cx="24" cy="15.2" r="2" fill="#F7C631" />
                <path d="M11.5 24l5.2-6.5 4.2 4.5 2.6-2.8 5 4.8h-17Z" fill="#00A3BF" />
                <rect x="8.5" y="25.5" width="23" height="2.4" rx="1.2" fill="#172B4D" />
            </svg>
        ),
    },
    {
        key: 'drill',
        label: 'Build',
        bg: '#6554C0',
        render: () => (
            <svg viewBox="0 0 40 40" className="h-full w-full" aria-hidden="true">
                <rect width="40" height="40" fill="#6554C0" />
                <rect x="7" y="16" width="6" height="3" rx="1" fill="#DFE1E6" />
                <rect x="12" y="14" width="3.5" height="7" rx="1" fill="#172B4D" />
                <path d="M15.5 12h13.5a3 3 0 0 1 3 3v5a3 3 0 0 1-3 3h-13.5V12Z" fill="#F7C631" />
                <rect x="18" y="14.5" width="7" height="2" rx="1" fill="#FF8B00" />
                <rect x="18" y="18" width="7" height="2" rx="1" fill="#FF8B00" />
                <path d="M22.5 23h6.5l2 9.5a2 2 0 0 1-2 2.5h-5.5a1.5 1.5 0 0 1-1.5-1.8L22.5 23Z" fill="#F7C631" />
                <rect x="21.5" y="30" width="9.5" height="4.5" rx="1.5" fill="#172B4D" />
                <path d="M20 23h3v3.5l-2.5.5-.5-4Z" fill="#172B4D" />
            </svg>
        ),
    },
    {
        key: 'hotdog',
        label: 'Snack',
        bg: '#F7C631',
        render: () => (
            <svg viewBox="0 0 40 40" className="h-full w-full" aria-hidden="true">
                <rect width="40" height="40" fill="#F7C631" />
                <g transform="rotate(-38 20 20)">
                    <rect x="5" y="12.5" width="30" height="15" rx="7.5" fill="#FFAB00" />
                    <rect x="7" y="13.5" width="26" height="13" rx="6.5" fill="#FFE380" />
                    <rect x="4" y="16.5" width="32" height="7" rx="3.5" fill="#DE350B" />
                    <path
                        d="M8.5 20c1.5-2 3-2 4.5 0s3 2 4.5 0 3-2 4.5 0 3 2 4.5 0 3-2 4.5 0"
                        stroke="#FFDD57"
                        strokeWidth="2.1"
                        strokeLinecap="round"
                        fill="none"
                    />
                </g>
            </svg>
        ),
    },
    {
        key: 'koala',
        label: 'Koala',
        bg: '#2684FF',
        render: () => (
            <svg viewBox="0 0 40 40" className="h-full w-full" aria-hidden="true">
                <rect width="40" height="40" fill="#2684FF" />
                <circle cx="11" cy="17.5" r="5.5" fill="#B3D4FF" />
                <circle cx="11" cy="17.5" r="3" fill="#E9F2FF" />
                <circle cx="29" cy="17.5" r="5.5" fill="#B3D4FF" />
                <circle cx="29" cy="17.5" r="3" fill="#E9F2FF" />
                <ellipse cx="20" cy="21" rx="10" ry="9.5" fill="#C7DDFB" />
                <ellipse cx="20" cy="22.2" rx="2.6" ry="3.8" fill="#172B4D" />
                <circle cx="15" cy="19.8" r="1.4" fill="#172B4D" />
                <circle cx="25" cy="19.8" r="1.4" fill="#172B4D" />
                <path d="M25.5 27.5c2.2-1.8 5.2-1.8 6.8-.5-1.5 2.5-4.3 3.2-6.8.5Z" fill="#36B37E" />
            </svg>
        ),
    },
    {
        key: 'phone',
        label: 'Mobile',
        bg: '#2684FF',
        render: () => (
            <svg viewBox="0 0 40 40" className="h-full w-full" aria-hidden="true">
                <rect width="40" height="40" fill="#2684FF" />
                <path
                    d="M8.5 16c-1.4 2.4-1.4 5.6 0 8M31.5 16c1.4 2.4 1.4 5.6 0 8"
                    stroke="#FFFFFF"
                    strokeWidth="1.8"
                    strokeLinecap="round"
                    fill="none"
                />
                <rect x="12" y="7" width="16" height="26" rx="3" fill="#172B4D" />
                <rect x="13.8" y="9.5" width="12.4" height="21" rx="1.5" fill="#FFFFFF" />
                <circle cx="20" cy="17.5" r="4.8" fill="#FFBDAD" />
                <circle cx="18.3" cy="17" r="0.9" fill="#172B4D" />
                <circle cx="21.7" cy="17" r="0.9" fill="#172B4D" />
                <path
                    d="M18.6 19.3c.7.7 2.1.7 2.8 0"
                    stroke="#172B4D"
                    strokeWidth="1.1"
                    strokeLinecap="round"
                    fill="none"
                />
                <rect x="15.5" y="25" width="4" height="3.5" rx="0.8" fill="#4C9AFF" />
                <rect x="20.5" y="25" width="4" height="3.5" rx="0.8" fill="#F25C3B" />
            </svg>
        ),
    },
    {
        key: 'wallet',
        label: 'Finance',
        bg: '#F7C631',
        render: () => (
            <svg viewBox="0 0 40 40" className="h-full w-full" aria-hidden="true">
                <rect width="40" height="40" fill="#F7C631" />
                <path d="M11 14l14-4.5 3.5 9.5H11v-5Z" fill="#00C7E6" />
                <path d="M15 15l12-3 2 6H15v-3Z" fill="#79E2F2" />
                <rect x="8.5" y="14.5" width="23" height="16.5" rx="3.5" fill="#1D2B45" />
                <rect x="23" y="20" width="9.5" height="6" rx="2.5" fill="#2C3E5D" />
                <circle cx="26.2" cy="23" r="1.6" fill="#F7C631" />
            </svg>
        ),
    },
    {
        key: 'browser',
        label: 'Web App',
        bg: '#F25C3B',
        render: () => (
            <svg viewBox="0 0 40 40" className="h-full w-full" aria-hidden="true">
                <rect width="40" height="40" fill="#F25C3B" />
                <rect x="7" y="10" width="26" height="20" rx="3" fill="#1D2B45" />
                <rect x="7" y="10" width="26" height="5.5" rx="2" fill="#FFFFFF" />
                <circle cx="10.5" cy="12.7" r="1.1" fill="#F25C3B" />
                <circle cx="14" cy="12.7" r="1.1" fill="#F7C631" />
                <circle cx="17.5" cy="12.7" r="1.1" fill="#36B37E" />
                <path d="M21.2 17.5 16.5 23h3.4l-1.1 5 4.7-5.6h-3.4l1.1-4.9Z" fill="#FFFFFF" />
            </svg>
        ),
    },
    {
        key: 'mountain',
        label: 'Summit',
        bg: '#2684FF',
        render: () => (
            <svg viewBox="0 0 40 40" className="h-full w-full" aria-hidden="true">
                <rect width="40" height="40" fill="#2684FF" />
                <circle cx="22.5" cy="14" r="3.5" fill="#F7C631" />
                <path d="M4 35 16.5 14 29 35H4Z" fill="#FFFFFF" />
                <path d="M16.5 14 29 35H19.5L16.5 14Z" fill="#B3D4FF" />
                <path d="M18 35 28 19.5 38 35H18Z" fill="#E9F2FF" />
                <path d="M28 19.5 38 35h-6.5L28 19.5Z" fill="#85B8FF" />
            </svg>
        ),
    },
    {
        key: 'notepad',
        label: 'Notes',
        bg: '#1EBED7',
        render: () => (
            <svg viewBox="0 0 40 40" className="h-full w-full" aria-hidden="true">
                <rect width="40" height="40" fill="#1EBED7" />
                <rect x="10" y="9" width="18" height="23" rx="2.2" fill="#FFFFFF" />
                <rect x="8.5" y="13" width="3.5" height="2" rx="1" fill="#1D2B45" />
                <rect x="8.5" y="18.5" width="3.5" height="2" rx="1" fill="#1D2B45" />
                <rect x="8.5" y="24" width="3.5" height="2" rx="1" fill="#1D2B45" />
                <rect x="14" y="14" width="10" height="1.8" rx="0.9" fill="#B3D4FF" />
                <rect x="14" y="18.5" width="8" height="1.8" rx="0.9" fill="#B3D4FF" />
                <rect x="14" y="23" width="6" height="1.8" rx="0.9" fill="#B3D4FF" />
                <g transform="rotate(35 27 21)">
                    <rect x="24.5" y="11" width="5" height="15" rx="1" fill="#F7C631" />
                    <rect x="24.5" y="9.5" width="5" height="2.8" rx="1" fill="#F25C3B" />
                    <path d="M24.5 26h5l-2.5 4.2L24.5 26Z" fill="#FFE380" />
                    <path d="M26 28.5h2l-1 1.7-1-1.7Z" fill="#172B4D" />
                </g>
            </svg>
        ),
    },
    {
        key: 'plane',
        label: 'Launch',
        bg: '#1EBED7',
        render: () => (
            <svg viewBox="0 0 40 40" className="h-full w-full" aria-hidden="true">
                <rect width="40" height="40" fill="#1EBED7" />
                <path
                    d="M31.5 9.5c-1.5-1.5-4.3-.6-6.5 1.6l-3.6 3.6-12.4-2.5-2.2 2.2 10 5.3-4.6 4.6-4.2-.8-1.8 1.8 4.9 2.6 2.6 4.9 1.8-1.8-.8-4.2 4.6-4.6 5.3 10 2.2-2.2-2.5-12.4 3.6-3.6c2.2-2.2 3.1-5 1.6-6.5Z"
                    fill="#FFFFFF"
                />
                <path d="M26.8 11.4a3 3 0 0 1 2.2 2.2l-1.8 1.8-2.2-2.2 1.8-1.8Z" fill="#1D2B45" />
                <path d="M16.8 20.5 21.8 25.5l1.4-4.2-3.5-3.5-2.9 2.7Z" fill="#B3D4FF" />
            </svg>
        ),
    },
    {
        key: 'battery',
        label: 'Energy',
        bg: '#1EBED7',
        render: () => (
            <svg viewBox="0 0 40 40" className="h-full w-full" aria-hidden="true">
                <rect width="40" height="40" fill="#1EBED7" />
                <rect x="7" y="13.5" width="23" height="13" rx="2.8" fill="#403294" />
                <rect x="30" y="17.2" width="3" height="5.6" rx="1.2" fill="#FFFFFF" />
                <rect x="20" y="15.2" width="8.5" height="9.6" rx="1.5" fill="#F7C631" />
                <path d="M25.2 17.5v5M22.7 20h5" stroke="#403294" strokeWidth="1.6" strokeLinecap="round" />
            </svg>
        ),
    },
    {
        key: 'flag',
        label: 'Milestone',
        bg: '#F7C631',
        render: () => (
            <svg viewBox="0 0 40 40" className="h-full w-full" aria-hidden="true">
                <rect width="40" height="40" fill="#F7C631" />
                <rect x="11.5" y="8" width="2.8" height="25" rx="1.4" fill="#FFFFFF" />
                <path d="M14.3 9.5h15.5c.8 0 1.3.9.8 1.6l-2.6 4.4 2.6 4.4c.5.7 0 1.6-.8 1.6H14.3v-12Z" fill="#DE350B" />
                <path d="M14.3 9.5h5v12h-5v-12Z" fill="#FF5630" />
            </svg>
        ),
    },
    {
        key: 'sync',
        label: 'Cycle',
        bg: '#6554C0',
        render: () => (
            <svg viewBox="0 0 40 40" className="h-full w-full" aria-hidden="true">
                <rect width="40" height="40" fill="#6554C0" />
                <path
                    d="M29 19a9 9 0 0 0-15.4-6.3"
                    stroke="#FFFFFF"
                    strokeWidth="3.6"
                    strokeLinecap="round"
                    fill="none"
                />
                <path d="M29.8 12.8 31.8 20.5 24 19.5Z" fill="#FFFFFF" />
                <path
                    d="M11 21a9 9 0 0 0 15.4 6.3"
                    stroke="#00C7E6"
                    strokeWidth="3.6"
                    strokeLinecap="round"
                    fill="none"
                />
                <path d="M10.2 27.2 8.2 19.5 16 20.5Z" fill="#00C7E6" />
            </svg>
        ),
    },
    {
        key: 'rocket',
        label: 'Rocket',
        bg: '#253858',
        render: () => (
            <svg viewBox="0 0 40 40" className="h-full w-full" aria-hidden="true">
                <rect width="40" height="40" fill="#253858" />
                <circle cx="10" cy="11" r="1.1" fill="#FFDD57" />
                <circle cx="31" cy="29" r="1.1" fill="#FFFFFF" />
                <circle cx="12" cy="31" r="0.9" fill="#79E2F2" />
                <circle cx="29" cy="10" r="0.9" fill="#FFFFFF" />
                <g transform="rotate(45 20 20)">
                    <path d="M20 7c3.6 3 5.2 7.5 5.2 13.5v4h-10.4v-4C14.8 14.5 16.4 10 20 7Z" fill="#FFFFFF" />
                    <path d="M20 7c3.6 3 5.2 7.5 5.2 13.5v4H20V7Z" fill="#79E2F2" />
                    <path d="M14.8 19.5 10.5 24v3l4.3-2.5v-5Z" fill="#00C7E6" />
                    <path d="M25.2 19.5 29.5 24v3l-4.3-2.5v-5Z" fill="#00A3BF" />
                    <circle cx="20" cy="16.5" r="2.6" fill="#253858" />
                    <circle cx="20" cy="16.5" r="1.4" fill="#4C9AFF" />
                    <path d="M17.5 25.5h5L20 32.5l-2.5-7Z" fill="#FF8B00" />
                    <path d="M18.6 25.5h2.8L20 30l-1.4-4.5Z" fill="#FFDD57" />
                </g>
            </svg>
        ),
    },
    {
        key: 'potion',
        label: 'Lab',
        bg: '#6554C0',
        render: () => (
            <svg viewBox="0 0 40 40" className="h-full w-full" aria-hidden="true">
                <rect width="40" height="40" fill="#6554C0" />
                <rect x="17" y="8" width="6" height="4" rx="1" fill="#FFAB00" />
                <path d="M16 11.5h8v4.2a9.8 9.8 0 1 1-8 0v-4.2Z" fill="#FFFFFF" />
                <path d="M12.2 24.5h15.6a8 8 0 1 1-15.6 0Z" fill="#F25C3B" />
                <ellipse cx="20" cy="24.5" rx="7.8" ry="1.8" fill="#FF8F73" />
                <circle cx="18" cy="28" r="1.5" fill="#FFDD57" />
                <circle cx="22.5" cy="26.5" r="1.1" fill="#FFDD57" />
                <circle cx="20.5" cy="21" r="1.2" fill="#B3D4FF" />
            </svg>
        ),
    },
    {
        key: 'sliders',
        label: 'Controls',
        bg: '#F25C3B',
        render: () => (
            <svg viewBox="0 0 40 40" className="h-full w-full" aria-hidden="true">
                <rect width="40" height="40" fill="#F25C3B" />
                <rect x="11.5" y="9" width="2.6" height="22" rx="1.3" fill="#1D2B45" />
                <rect x="18.7" y="9" width="2.6" height="22" rx="1.3" fill="#1D2B45" />
                <rect x="25.9" y="9" width="2.6" height="22" rx="1.3" fill="#1D2B45" />
                <circle cx="12.8" cy="22.5" r="3.2" fill="#FFFFFF" />
                <circle cx="20" cy="15.5" r="3.2" fill="#FFDD57" />
                <circle cx="27.2" cy="24.5" r="3.2" fill="#FFFFFF" />
            </svg>
        ),
    },
    {
        key: 'wrench',
        label: 'Tools',
        bg: '#F25C3B',
        render: () => (
            <svg viewBox="0 0 40 40" className="h-full w-full" aria-hidden="true">
                <rect width="40" height="40" fill="#F25C3B" />
                <path
                    d="M16.5 23.2V36h7V23.2a8.5 8.5 0 0 0 5-7.7c0-3-1.6-5.7-4-7.2v6.2l-4.5 2.6-4.5-2.6V8.3c-2.4 1.5-4 4.2-4 7.2a8.5 8.5 0 0 0 5 7.7Z"
                    fill="#FFFFFF"
                />
                <path d="M20 23.2V36h3.5V23.2a8.5 8.5 0 0 0 5-7.7c0-3-1.6-5.7-4-7.2v6.2L20 17.1v6.1Z" fill="#DFE1E6" />
                <rect x="18.7" y="25.5" width="2.6" height="6.5" rx="1.3" fill="#B3BAC5" />
            </svg>
        ),
    },
    {
        key: 'storm',
        label: 'Storm',
        bg: '#6554C0',
        render: () => (
            <svg viewBox="0 0 40 40" className="h-full w-full" aria-hidden="true">
                <rect width="40" height="40" fill="#6554C0" />
                <path d="M12 24h16.5a5 5 0 0 0 .9-9.9 6.8 6.8 0 0 0-12.8-1.6A4.7 4.7 0 0 0 12 24Z" fill="#FFFFFF" />
                <path d="M21.5 21.5 16.5 28h3.5l-1.5 5.5 6.5-7.5h-3.6l1.6-4.5h-1.5Z" fill="#FFDD57" />
            </svg>
        ),
    },
    {
        key: 'lifebuoy',
        label: 'Support',
        bg: '#1EBED7',
        render: () => (
            <svg viewBox="0 0 40 40" className="h-full w-full" aria-hidden="true">
                <rect width="40" height="40" fill="#1EBED7" />
                <circle cx="20" cy="20" r="12.2" fill="none" stroke="#FFFFFF" strokeWidth="5.8" />
                <path
                    d="M20 7.8a12.2 12.2 0 0 1 8.6 3.6M32.2 20a12.2 12.2 0 0 1-3.6 8.6M20 32.2a12.2 12.2 0 0 1-8.6-3.6M7.8 20a12.2 12.2 0 0 1 3.6-8.6"
                    stroke="#F25C3B"
                    strokeWidth="5.8"
                    fill="none"
                />
                <circle
                    cx="20"
                    cy="20"
                    r="12.2"
                    fill="none"
                    stroke="#1D2B45"
                    strokeWidth="1"
                    strokeDasharray="3 5.5"
                    opacity="0.5"
                />
                <circle cx="20" cy="20" r="6.8" fill="#1EBED7" />
            </svg>
        ),
    },
    {
        key: 'yeti',
        label: 'Yeti',
        bg: '#2684FF',
        render: () => (
            <svg viewBox="0 0 40 40" className="h-full w-full" aria-hidden="true">
                <rect width="40" height="40" fill="#2684FF" />
                <path d="M9 36c0-7.5 4.8-13 11-13s11 5.5 11 13H9Z" fill="#FFFFFF" />
                <path d="M13 36c0-4 3.1-7 7-7s7 3 7 7H13Z" fill="#FFBDAD" />
                <circle cx="20" cy="18.5" r="9.5" fill="#FFFFFF" />
                <path d="M14 10.5 11 7.5 15.5 9.2ZM26 10.5 29 7.5 24.5 9.2Z" fill="#FFE380" />
                <rect x="13.5" y="14" width="13" height="9" rx="4.5" fill="#FFBDAD" />
                <circle cx="17.2" cy="17.8" r="1.2" fill="#172B4D" />
                <circle cx="22.8" cy="17.8" r="1.2" fill="#172B4D" />
                <rect x="17.2" y="20.4" width="5.6" height="1.5" rx="0.75" fill="#FFFFFF" />
            </svg>
        ),
    },
] as const;

export type ProjectSpaceArtworkKey = (typeof PROJECT_SPACE_ARTWORKS)[number]['key'];

export const PROJECT_SPACE_ARTWORK_MAP: Record<string, ProjectSpaceArtwork> = Object.fromEntries(
    PROJECT_SPACE_ARTWORKS.map((art) => [art.key, art]),
);

const LEGACY_ICON_ALIAS: Record<string, ProjectSpaceArtworkKey> = {
    compass: 'lifebuoy',
    target: 'disc',
    layers: 'browser',
    terminal: 'code',
    cpu: 'sliders',
    bug: 'ufo',
    sparkles: 'storm',
    flame: 'rocket',
    zap: 'battery',
    shield: 'lifebuoy',
    globe: 'plane',
    briefcase: 'wallet',
    palette: 'easel',
    book: 'notepad',
    star: 'cloud',
    heart: 'koala',
    leaf: 'parrot',
    puzzle: 'yeti',
    lightbulb: 'potion',
};

export function resolveSpaceArtwork(token?: string | null, projectKey = ''): ProjectSpaceArtwork {
    const clean = token?.trim().toLowerCase();
    if (clean && clean in PROJECT_SPACE_ARTWORK_MAP) {
        return PROJECT_SPACE_ARTWORK_MAP[clean];
    }
    if (clean && clean in LEGACY_ICON_ALIAS) {
        return PROJECT_SPACE_ARTWORK_MAP[LEGACY_ICON_ALIAS[clean]];
    }
    if (!projectKey) {
        return PROJECT_SPACE_ARTWORK_MAP.lifebuoy;
    }
    let hash = 0;
    for (let i = 0; i < projectKey.length; i += 1) {
        hash = (hash * 31 + projectKey.charCodeAt(i)) >>> 0;
    }
    return PROJECT_SPACE_ARTWORKS[hash % PROJECT_SPACE_ARTWORKS.length];
}
