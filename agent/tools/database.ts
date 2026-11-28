/** SQLite schema, read-only query, explain, write and migration tools. */
import { promises as fs } from 'node:fs';
import path from 'node:path';
import { Database } from 'bun:sqlite';
import { ToolSpec } from '@fractal-solutions/qflow/tool-spec';
import { clip, positiveInt, relativePath, resolvePath, walkFiles, type ToolContext } from '../tool_support';

const MAX_ROWS = 500;

function jsonSafe(value: any): any {
  if (typeof value === 'bigint') return value.toString();
  if (value instanceof Date) return value.toISOString();
  if (Array.isArray(value)) return value.map(jsonSafe);
  if (value && typeof value === 'object') {
    return Object.fromEntries(Object.entries(value).map(([key, item]) => [key, jsonSafe(item)]));
  }
  return value;
}

function quoteIdent(value: string): string {
  return `"${value.replace(/"/g, '""')}"`;
}

function cleanSql(sql: string): string {
  return sql
    .replace(/--[^\n]*/g, ' ')
    .replace(/\/\*[\s\S]*?\*\//g, ' ')
    .replace(/'(?:''|[^'])*'/g, "''")
    .replace(/"(?:[^"]|"")*"/g, '""')
    .replace(/`(?:[^`]|``)*`/g, '``')
    .replace(/;+\s*$/, '')
    .trim();
}

function isReadOnlySql(sql: string): boolean {
  const cleaned = cleanSql(sql);
  if (!cleaned || cleaned.includes(';')) return false;
  if (!/^(?:select|with|pragma|explain)\b/i.test(cleaned)) return false;
  return !/\b(?:insert|update|delete|drop|alter|create|replace|vacuum|attach|detach|reindex|analyze)\b|\bpragma\s+[\w"]+\s*=/i.test(cleaned);
}

function isDangerousWrite(sql: string): boolean {
  const cleaned = cleanSql(sql);
  return /\bdrop\b/i.test(cleaned)
    || /\b(?:delete|update)\b(?![\s\S]*\bwhere\b)/i.test(cleaned)
    || /\btruncate\b/i.test(cleaned)
    || /\balter\s+table\b[\s\S]*\bdrop\b/i.test(cleaned);
}

async function openDatabase(
  context: ToolContext,
  input: string,
  readonly: boolean,
  create = false,
): Promise<{ db: Database; path: string }> {
  const cwd = context.config().cwd;
  const target = resolvePath(cwd, String(input ?? ''));
  if (!readonly && !create && await fs.stat(target).catch(() => null) === null) {
    throw new Error(`Database not found: ${relativePath(cwd, target)}`);
  }
  if (!readonly && create) await fs.mkdir(path.dirname(target), { recursive: true });
  const db = new Database(target, readonly ? { readonly: true } : { create });
  db.exec('PRAGMA busy_timeout = 5000');
  if (!readonly) db.exec('PRAGMA foreign_keys = ON');
  return { db, path: relativePath(cwd, target) };
}

function paramsOf(value: unknown): any[] {
  if (!Array.isArray(value)) return [];
  return value.map(item => {
    if (item === null || typeof item === 'string' || typeof item === 'number') return item;
    if (typeof item === 'boolean') return item ? 1 : 0;
    return String(item);
  });
}

export function databaseTools(context: ToolContext): ToolSpec[] {
  return [
    new ToolSpec({
      name: 'db_schema',
      description: 'Inspect SQLite tables, columns, indexes, foreign keys and triggers.',
      parameters: {
        type: 'object',
        properties: { path: { type: 'string', description: 'Workspace-relative .db/.sqlite path.' } },
        required: ['path'],
      },
      capabilities: ['read'],
      sideEffect: 'read',
      execute: async ({ path: input }) => {
        const { db, path: rel } = await openDatabase(context, String(input ?? ''), true);
        try {
          const objects = db.query("SELECT type, name, tbl_name, sql FROM sqlite_master WHERE name NOT LIKE 'sqlite_%' ORDER BY type, name").all() as any[];
          const tables = objects.filter(row => row.type === 'table');
          const details: any[] = [];
          for (const table of tables) {
            const columns = db.query(`PRAGMA table_info(${quoteIdent(table.name)})`).all() as any[];
            const foreignKeys = db.query(`PRAGMA foreign_key_list(${quoteIdent(table.name)})`).all() as any[];
            details.push({
              name: table.name,
              columns: columns.map(column => ({ name: column.name, type: column.type, notNull: Boolean(column.notnull), primaryKey: Boolean(column.pk) })),
              foreignKeys: foreignKeys.map(key => ({ column: key.from, table: key.table, references: key.to })),
              sql: table.sql ?? '',
            });
          }
          return {
            path: rel,
            tables: details,
            indexes: objects.filter(row => row.type === 'index').map(row => ({ name: row.name, table: row.tbl_name, sql: row.sql ?? '' })),
            views: objects.filter(row => row.type === 'view').map(row => row.name),
            triggers: objects.filter(row => row.type === 'trigger').map(row => row.name),
          };
        } finally {
          db.close();
        }
      },
    }),

    new ToolSpec({
      name: 'db_query',
      description: 'Run a bounded read-only SQLite SELECT, PRAGMA, WITH or EXPLAIN query.',
      parameters: {
        type: 'object',
        properties: {
          path: { type: 'string', description: 'Workspace-relative database path.' },
          sql: { type: 'string', description: 'Read-only SQL. One statement only.' },
          params: { type: 'array', description: 'Positional parameters.' },
          limit: { type: 'number', description: 'Maximum rows returned (default 500).' },
        },
        required: ['path', 'sql'],
      },
      capabilities: ['read'],
      sideEffect: 'read',
      execute: async ({ path: input, sql, params, limit }) => {
        const statement = String(sql ?? '').trim();
        if (!isReadOnlySql(statement)) {
          throw new Error('db_query is read-only. Use SELECT/WITH/PRAGMA/EXPLAIN, one statement, no writes.');
        }
        const cap = positiveInt(limit, MAX_ROWS, 5000);
        const { db, path: rel } = await openDatabase(context, String(input ?? ''), true);
        try {
          const started = Date.now();
          const query = db.query(statement);
          const rows = query.all(...paramsOf(params)) as any[];
          return {
            path: rel,
            sql: statement,
            columns: rows.length ? Object.keys(rows[0]) : [],
            count: rows.length,
            truncated: rows.length > cap,
            rows: jsonSafe(rows.slice(0, cap)),
            durationMs: Date.now() - started,
          };
        } finally {
          db.close();
        }
      },
    }),

    new ToolSpec({
      name: 'db_explain',
      description: 'Show EXPLAIN QUERY PLAN for a read-only SQLite query.',
      parameters: {
        type: 'object',
        properties: {
          path: { type: 'string', description: 'Workspace-relative database path.' },
          sql: { type: 'string', description: 'SELECT/WITH query to explain.' },
        },
        required: ['path', 'sql'],
      },
      capabilities: ['read'],
      sideEffect: 'read',
      execute: async ({ path: input, sql }) => {
        const statement = String(sql ?? '').trim();
        if (!isReadOnlySql(statement) || !/^(?:select|with)\b/i.test(cleanSql(statement))) {
          throw new Error('db_explain only accepts a SELECT or WITH query.');
        }
        const { db, path: rel } = await openDatabase(context, String(input ?? ''), true);
        try {
          const rows = db.query(`EXPLAIN QUERY PLAN ${statement}`).all() as any[];
          return { path: rel, sql: statement, plan: jsonSafe(rows.map(row => row.detail ?? JSON.stringify(row))) };
        } finally {
          db.close();
        }
      },
    }),

    new ToolSpec({
      name: 'db_execute',
      description: 'Run SQLite DDL/DML with positional parameters. Requires approval; destructive SQL always prompts.',
      parameters: {
        type: 'object',
        properties: {
          path: { type: 'string', description: 'Workspace-relative database path.' },
          sql: { type: 'string', description: 'One INSERT/UPDATE/DELETE/DDL statement.' },
          params: { type: 'array', description: 'Positional parameters.' },
          create: { type: 'boolean', description: 'Create the database file if missing (default false).' },
        },
        required: ['path', 'sql'],
      },
      capabilities: ['write'],
      permissions: ['internal'],
      sideEffect: 'write',
      execute: async ({ path: input, sql, params, create }) => {
        const statement = String(sql ?? '').trim();
        if (!statement) throw new Error('SQL cannot be empty.');
        const cleaned = cleanSql(statement);
        if (cleaned.includes(';')) throw new Error('db_execute accepts one statement at a time.');
        const rel = relativePath(context.config().cwd, resolvePath(context.config().cwd, String(input ?? '')));
        const dangerous = isDangerousWrite(statement);
        await context.approve('db_execute', { path: rel, sql: statement }, dangerous ? 'Destructive database change' : 'Change database', clip(statement, 2000), {
          dangerous,
          key: `${rel}:${cleaned.toLowerCase()}`,
        });
        const { db, path: opened } = await openDatabase(context, String(input ?? ''), false, create === true);
        try {
          const info = db.query(statement).run(...paramsOf(params));
          return {
            ok: true,
            path: opened,
            sql: statement,
            changes: Number(info.changes),
            lastInsertRowid: info.lastInsertRowid === null ? null : String(info.lastInsertRowid),
          };
        } finally {
          db.close();
        }
      },
    }),

    new ToolSpec({
      name: 'db_migrate_status',
      description: 'Compare .sql migration files with an applied-migrations table.',
      parameters: {
        type: 'object',
        properties: {
          path: { type: 'string', description: 'Workspace-relative database path.' },
          dir: { type: 'string', description: 'Migration folder (default: migrations).' },
          table: { type: 'string', description: 'Applied-migrations table (default: schema_migrations).' },
        },
        required: ['path'],
      },
      capabilities: ['read'],
      sideEffect: 'read',
      execute: async ({ path: input, dir, table }) => {
        const cwd = context.config().cwd;
        const root = resolvePath(cwd, String(dir ?? 'migrations'));
        const tableParam = String(table ?? 'schema_migrations');
        const files = (await walkFiles(root, 5000))
          .filter(file => file.toLowerCase().endsWith('.sql'))
          .map(file => ({ file, name: path.basename(file, '.sql') }))
          .sort((a, b) => a.name.localeCompare(b.name));
        const { db, path: rel } = await openDatabase(context, String(input ?? ''), true);
        try {
          const exists = db.query("SELECT name FROM sqlite_master WHERE type = 'table' AND name = ?").get(tableParam) as any;
          const appliedRows = exists
            ? db.query(`SELECT * FROM ${quoteIdent(tableParam)}`).all() as any[]
            : [];
          const applied = new Set(appliedRows.map(row => String(row.version ?? row.name ?? row.id ?? '')));
          return {
            path: rel,
            migrationDir: relativePath(cwd, root),
            table: tableParam,
            trackingTableExists: Boolean(exists),
            applied: files.filter(item => applied.has(item.name)).map(item => item.name),
            pending: files.filter(item => !applied.has(item.name)).map(item => ({ name: item.name, file: relativePath(cwd, item.file) })),
          };
        } finally {
          db.close();
        }
      },
    }),
  ];
}
