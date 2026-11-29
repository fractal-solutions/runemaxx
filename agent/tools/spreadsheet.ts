/** Basic spreadsheet IO (CSV/XLSX) with bounded reads and explicit write approvals. */
import { promises as fs } from 'node:fs';
import path from 'node:path';
import { ToolSpec } from '@fractal-solutions/qflow/tool-spec';
import { clip, resolvePath, type ToolContext } from '../tool_support';

type XLSXMod = typeof import('xlsx');
async function getXlsx(): Promise<XLSXMod> {
  try { return await import('xlsx'); } catch { return require('xlsx'); }
}

function sheetRows(sheet: any, XLSX: XLSXMod, maxRows: number): unknown[][] {
  const rows = XLSX.utils.sheet_to_json(sheet, { header: 1, defval: null, blankrows: false }) as unknown[][];
  return rows.slice(0, maxRows);
}

export function spreadsheetTools(context: ToolContext): ToolSpec[] {
  return [
    new ToolSpec({
      name: 'spreadsheet',
      description: 'Basic spreadsheet IO for .xlsx/.xls/.csv. Supports list_sheets, read, read_range, and write (creates/overwrites file with approval). No formatting or structural row/delete edits.',
      parameters: {
        type: 'object',
        properties: {
          action: { type: 'string', enum: ['list_sheets', 'read', 'read_range', 'write'], description: 'Action to perform.' },
          path: { type: 'string', description: 'Workspace-relative file path.' },
          sheet: { type: 'string', description: 'Sheet name. Defaults to first sheet for reads.' },
          range: { type: 'string', description: 'A1 range for read_range, e.g. A1:D20.' },
          data: { type: 'array', description: 'For write: array of row arrays (or objects).', items: {} },
          format: { type: 'string', enum: ['xlsx', 'csv'], description: 'For write: output format (default inferred from path).' },
          maxRows: { type: 'number', description: 'Max rows returned for reads (default 200, max 2000).' },
        },
        required: ['action', 'path'],
      },
      capabilities: ['read', 'write'],
      permissions: ['public'],
      sideEffect: 'write',
      timeoutMs: 60000,
      execute: async ({ action, path: filePath, sheet, range, data, format, maxRows }) => {
        const cwd = context.config().cwd;
        const abs = resolvePath(cwd, String(filePath ?? ''));
        const ext = path.extname(abs).toLowerCase();
        const act = String(action);
        const XLSX = await getXlsx();
        const rowLimit = Math.min(2000, Math.max(1, Number(maxRows) || 200));

        if (act === 'list_sheets' || act === 'read' || act === 'read_range') {
          const buf = await fs.readFile(abs);
          const wb = XLSX.read(buf, { type: 'buffer', dense: false });
          if (act === 'list_sheets') {
            return { path: filePath, sheets: wb.SheetNames, count: wb.SheetNames.length };
          }
          const name = String(sheet ?? wb.SheetNames[0] ?? '');
          const ws = wb.Sheets[name];
          if (!ws) throw new Error(`Sheet not found: ${name}. Available: ${wb.SheetNames.join(', ')}`);
          if (act === 'read_range') {
            if (!range) throw new Error('range is required for read_range (e.g. A1:D20).');
            const scoped = XLSX.utils.sheet_to_json(ws, { header: 1, range: String(range), defval: null, blankrows: false }) as unknown[][];
            return { path: filePath, sheet: name, range, rows: scoped.slice(0, rowLimit), rowCount: scoped.length };
          }
          const rows = sheetRows(ws, XLSX, rowLimit);
          return { path: filePath, sheet: name, sheets: wb.SheetNames, rows, rowCount: rows.length, truncated: rows.length >= rowLimit };
        }

        if (act === 'write') {
          if (!Array.isArray(data)) throw new Error('data (array of rows) is required for write.');
          const outFormat = String(format ?? (ext === '.csv' ? 'csv' : 'xlsx')).toLowerCase();
          if (!['xlsx', 'csv'].includes(outFormat)) throw new Error('format must be xlsx or csv.');
          await context.approve('spreadsheet', { action, path: filePath, format: outFormat, rows: data.length }, `Write spreadsheet ${filePath}`, clip(`Write ${data.length} rows to ${filePath} (${outFormat})`, 300), { dangerous: false });
          const ws = Array.isArray(data[0]) ? XLSX.utils.aoa_to_sheet(data as unknown[][]) : XLSX.utils.json_to_sheet(data as Record<string, unknown>[]);
          if (outFormat === 'csv') {
            const csv = XLSX.utils.sheet_to_csv(ws);
            await fs.mkdir(path.dirname(abs), { recursive: true });
            await fs.writeFile(abs, csv, 'utf8');
            return { ok: true, path: filePath, format: 'csv', rows: data.length };
          }
          const wb = XLSX.utils.book_new();
          XLSX.utils.book_append_sheet(wb, ws, String(sheet ?? 'Sheet1'));
          const out = XLSX.write(wb, { type: 'buffer', bookType: 'xlsx' }) as Buffer;
          await fs.mkdir(path.dirname(abs), { recursive: true });
          await fs.writeFile(abs, out);
          return { ok: true, path: filePath, format: 'xlsx', sheet: String(sheet ?? 'Sheet1'), rows: data.length };
        }

        throw new Error(`Unsupported spreadsheet action: ${act}`);
      },
    }),
  ];
}
