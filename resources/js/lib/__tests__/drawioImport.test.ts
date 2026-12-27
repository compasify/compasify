import { unzipSync } from 'fflate';
import { describe, expect, it } from 'vite-plus/test';
import { drawioTitleFromFilename, isDrawioFilename, readDrawioFile } from '@/lib/drawio';
import { bundleImportFiles, importBundleProblem } from '@/lib/importBundle';

const XML = '<mxfile><diagram name="A"><mxGraphModel/></diagram></mxfile>';

describe('draw.io files', () => {
    it('reads plain files and refuses others', async () => {
        expect(await readDrawioFile(new File([`<?xml version="1.0"?>\n${XML}\n`], 'a.drawio'))).toEqual({ xml: XML });
        expect(await readDrawioFile(new File(['hello'], 'a.drawio'))).toEqual({ error: 'none' });
    });

    it('recognizes names', () => {
        expect(drawioTitleFromFilename('Net map.drawio.svg')).toBe('Net map');
        expect(isDrawioFilename('a.drawio.png')).toBe(false);
    });
});

describe('importing several files', () => {
    it('packs a document with its files and requires a document', async () => {
        const files = [new File(['# A'], 'a.md'), new File([XML], 'a.drawio')];
        const zip = unzipSync(new Uint8Array(await (await bundleImportFiles(files)).arrayBuffer()));
        expect(Object.keys(zip).sort()).toEqual(['a.drawio', 'a.md']);
        expect(importBundleProblem(files)).toBeNull();
        expect(importBundleProblem(files.slice(1))).toBe('needsDocument');
    });
});
