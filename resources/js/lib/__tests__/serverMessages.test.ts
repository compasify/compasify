import { describe, expect, it } from 'vitest';
import { serverMessage } from '@/i18n/server-messages';

describe('serverMessage', () => {
    it('translates confirmations and keeps the names the server filled in', () => {
        expect(serverMessage('Issue KAN-1 created.', 'vi')).toBe('Đã tạo KAN-1.');
        expect(serverMessage("Sprint 'Giá $& mới' created.", 'vi')).toBe('Đã tạo sprint Giá $& mới.');
        expect(serverMessage('Profile updated.', 'vi')).toBe('Đã cập nhật hồ sơ.');
    });

    it('shows a message it does not know, and English readers, the original text', () => {
        expect(serverMessage('Something new.', 'vi')).toBe('Something new.');
        expect(serverMessage('Issue KAN-1 created.', 'en')).toBe('Issue KAN-1 created.');
    });
});
