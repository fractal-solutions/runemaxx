/** Workspace project helpers: confined paths, ZIP export, and typed-confirm deletion. */
import { Buffer } from 'node:buffer';
import { promises as fs } from 'node:fs';
import path from 'node:path';
import { listProjects, type ProjectInfo } from './config';
import { createZip, dosDateTime, type ZipEntry } from './zip';

const MAX_EXPORT_BYTES = 1024 * 1024 * 1024;

function samePath(a: string, b: string): boolean {
  return path.resolve(a).toLowerCase() === path.resolve(b).toLowerCase();
}

/** Resolve a project from the UI without ever accepting a sibling, parent, or nested path. */
export async function requireProject(home: string, input: unknown): Promise<ProjectInfo> {
  const raw = typeof input === 'string' ? input.trim() : '';
  if (!raw) throw new Error('Choose a project first.');

  const root = path.resolve(home);
  const target = path.resolve(raw);
  if (path.dirname(target).toLowerCase() !== root.toLowerCase()) {
    throw new Error('Project must be a direct child of MAXX home.');
  }
  const projects = await listProjects(root);
  const project = projects.find(item => samePath(item.path, target));
  if (!project) throw new Error('That project is not in MAXX home.');
  return project;
}

/** ZIP the whole project, preserving its folder name and empty directories. Symlinks are skipped. */
export async function exportProjectZip(project: ProjectInfo): Promise<{ data: Buffer; fileCount: number }> {
  const entries: ZipEntry[] = [];
  const rootStamp = dosDateTime(new Date());
  entries.push({
    name: `${project.name}/`,
    data: Buffer.alloc(0),
    directory: true,
    ...rootStamp,
  });
  let total = 0;
  let fileCount = 0;

  async function walk(directory: string, prefix: string): Promise<void> {
    const children = await fs.readdir(directory, { withFileTypes: true });
    children.sort((a, b) => a.name.localeCompare(b.name));
    for (const child of children) {
      const full = path.join(directory, child.name);
      const name = `${prefix}/${child.name}`;
      if (name.includes('..') || name.startsWith('/') || /^[A-Za-z]:/.test(name)) continue;

      if (child.isSymbolicLink()) continue;
      if (child.isDirectory()) {
        entries.push({ name: `${name}/`, data: Buffer.alloc(0), directory: true, ...rootStamp });
        await walk(full, name);
      } else if (child.isFile()) {
        const stat = await fs.stat(full);
        total += stat.size;
        if (total > MAX_EXPORT_BYTES) {
          throw new Error('Project is larger than the 1 GB ZIP export limit.');
        }
        entries.push({
          name,
          data: await fs.readFile(full),
          ...dosDateTime(stat.mtime),
        });
        fileCount++;
      }
    }
  }

  await walk(project.path, project.name);
  return { data: createZip(entries), fileCount };
}

/** Delete only after an exact typed confirmation. */
export async function deleteProject(project: ProjectInfo, confirm: unknown): Promise<void> {
  const typed = typeof confirm === 'string' ? confirm.trim() : '';
  if (typed !== project.name) {
    throw new Error(`Type "${project.name}" exactly to delete it.`);
  }
  await fs.rm(project.path, { recursive: true, maxRetries: 3, retryDelay: 100 });
}
