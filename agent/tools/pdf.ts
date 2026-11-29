/** PDF text extraction via poppler's pdftotext when installed. */
import { promises as fs } from 'node:fs';
import path from 'node:path';
import { ToolSpec } from '@fractal-solutions/qflow/tool-spec';
import { clip, resolvePath, type ToolContext } from '../tool_support';

async function hasBin(cmd: string): Promise<boolean> {
  const which = process.platform === 'win32' ? 'where' : 'which';
  try {
    const proc = Bun.spawn([which, cmd], { stdout: 'ignore', stderr: 'ignore', windowsHide: true });
    return (await proc.exited) === 0;
  } catch { return false; }
}

export function pdfTools(context: ToolContext): ToolSpec[] {
  return [
    new ToolSpec({
      name: 'pdf_extract',
      description: 'Extract text from a PDF using poppler `pdftotext` (must be installed). Returns bounded plain text. For OCR/scanned PDFs, use specialized tools.',
      parameters: {
        type: 'object',
        properties: {
          path: { type: 'string', description: 'Workspace-relative PDF path.' },
          firstPage: { type: 'number', description: 'Optional first page (1-based).' },
          lastPage: { type: 'number', description: 'Optional last page (1-based).' },
          layout: { type: 'boolean', description: 'Preserve layout with -layout (default true).' },
          maxChars: { type: 'number', description: 'Max characters returned (default 20000, max 120000).' },
        },
        required: ['path'],
      },
      capabilities: ['read', 'execute'],
      permissions: ['public'],
      sideEffect: 'read',
      timeoutMs: 120000,
      execute: async ({ path: filePath, firstPage, lastPage, layout, maxChars }, ctx: any) => {
        if (!(await hasBin('pdftotext'))) {
          throw new Error('pdftotext not found. Install poppler-utils (Linux), `brew install poppler` (macOS), or Poppler for Windows and ensure pdftotext is on PATH.');
        }
        const abs = resolvePath(context.config().cwd, String(filePath ?? ''));
        const ext = path.extname(abs).toLowerCase();
        if (ext !== '.pdf') throw new Error('pdf_extract only supports .pdf files.');
        await fs.stat(abs);

        const args: string[] = [];
        if (layout !== false) args.push('-layout');
        if (firstPage !== undefined) args.push('-f', String(Math.max(1, Math.floor(Number(firstPage)))));
        if (lastPage !== undefined) args.push('-l', String(Math.max(1, Math.floor(Number(lastPage)))));
        args.push(abs, '-');

        const limit = Math.min(120_000, Math.max(1000, Number(maxChars) || 20_000));
        const proc = Bun.spawn(['pdftotext', ...args], { stdout: 'pipe', stderr: 'pipe', windowsHide: true });
        const onAbort = () => { try { proc.kill(); } catch {} };
        ctx?.signal?.addEventListener?.('abort', onAbort, { once: true });
        const timer = setTimeout(() => { try { proc.kill(); } catch {} }, 120_000);
        try {
          const [stdout, stderr, code] = await Promise.all([
            new Response(proc.stdout).text(),
            new Response(proc.stderr).text(),
            proc.exited,
          ]);
          if (ctx?.signal?.aborted) throw new Error('Cancelled by user');
          if (code !== 0) throw new Error(`pdftotext failed (exit ${code}): ${clip(stderr || stdout, 1000)}`);
          const text = stdout || '';
          return {
            ok: true,
            path: filePath,
            chars: text.length,
            truncated: text.length > limit,
            text: clip(text, limit),
          };
        } finally {
          clearTimeout(timer);
          ctx?.signal?.removeEventListener?.('abort', onAbort);
        }
      },
    }),
  ];
}
