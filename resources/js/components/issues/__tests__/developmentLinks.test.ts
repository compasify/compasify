import { describe, expect, it } from 'vitest';
import { commitMessage, suggestedBranchName } from '../development-links';

describe('development link suggestions', () => {
    it('puts the issue key and a readable summary in the branch name', () => {
        expect(suggestedBranchName('PROJ-12', 'Sửa lỗi đăng nhập!')).toBe('feat/proj-12-sua-loi-dang-nhap');
        expect(suggestedBranchName('PROJ-12', 'Login fails', true)).toBe('fix/proj-12-login-fails');
        expect(suggestedBranchName('PROJ-12', '???')).toBe('feat/proj-12');
    });

    it('never starts a commit message with a Git comment mark', () => {
        expect(commitMessage('PROJ-12', ' Sửa lỗi ')).toBe('PROJ-12: Sửa lỗi');
    });
});
