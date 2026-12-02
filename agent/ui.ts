/**
 * MaxxUI v0: a small A2UI-shaped surface protocol for Maxx.
 *
 * The agent sends validated JSON; Rune owns pixels and behavior. This module is
 * the schema and validation layer only. It deliberately has no renderer, no
 * HTML/CSS/JS, no functions, and no third-party catalogs.
 */

export const MAXXUI_VERSION = '1.0' as const;
export const MAXXUI_CATALOG_ID = 'maxx://catalogs/maxxui/v1/catalog.json';

export const MAXXUI_LIMITS = {
  maxComponents: 200,
  maxDepth: 12,
  maxText: 4000,
  maxTitle: 80,
  maxDataBytes: 64 * 1024,
  maxComponentBytes: 128 * 1024,
  maxActionContextBytes: 8 * 1024,
  maxActionMessage: 500,
  maxId: 64,
  maxListItems: 200,
} as const;

export type Json =
  | null
  | boolean
  | number
  | string
  | Json[]
  | { [key: string]: Json };

export interface UiBinding {
  '@path': string;
}

export type UiValue = Json | UiBinding;

export interface UiComponent {
  id: string;
  component: string;
  [key: string]: unknown;
}

export interface UiSurface {
  surfaceId: string;
  catalogId: string;
  title: string;
  revision: number;
  components: UiComponent[];
  data: Record<string, unknown>;
  createdAt: number;
  updatedAt: number;
}

export interface UiAction {
  name: string;
  surfaceId: string;
  sourceComponentId: string;
  revision: number;
  timestamp?: string;
  userMessage?: string;
  context?: unknown;
  sessionId?: string;
}

export interface UiError {
  path: string;
  message: string;
}

export class UiValidationError extends Error {
  readonly errors: UiError[];

  constructor(errors: UiError[]) {
    super(errors.map(error => `${error.path}: ${error.message}`).join('; '));
    this.name = 'UiValidationError';
    this.errors = errors;
  }
}

type ErrorList = UiError[];

function fail(errors: ErrorList, path: string, message: string): void {
  errors.push({ path, message });
}

export function isBinding(value: unknown): value is UiBinding {
  return Boolean(
    value
    && typeof value === 'object'
    && !Array.isArray(value)
    && Object.keys(value as Record<string, unknown>).length === 1
    && typeof (value as Record<string, unknown>)['@path'] === 'string',
  );
}

const ID_PATTERN = /^[A-Za-z][A-Za-z0-9_-]{0,63}$/;
const SURFACE_ID_PATTERN = /^[A-Za-z0-9][A-Za-z0-9_-]{0,63}$/;
const ACTION_PATTERN = /^[A-Za-z][A-Za-z0-9_.-]{0,63}$/;

function validId(value: unknown): value is string {
  return typeof value === 'string' && value.length <= MAXXUI_LIMITS.maxId && ID_PATTERN.test(value);
}

function validSurfaceId(value: unknown): value is string {
  return typeof value === 'string' && value.length <= MAXXUI_LIMITS.maxId && SURFACE_ID_PATTERN.test(value);
}

function isPlainObject(value: unknown): value is Record<string, unknown> {
  return Boolean(value && typeof value === 'object' && !Array.isArray(value));
}

const SECRET_PATTERNS = [
  /-----BEGIN [A-Z ]*PRIVATE KEY-----[\s\S]*?-----END [A-Z ]*PRIVATE KEY-----/g,
  /\b(?:sk|rk|pk)-[A-Za-z0-9_-]{16,}\b/g,
  /\bgh[pousr]_[A-Za-z0-9]{20,}\b/g,
  /\bxox[baprs]-[A-Za-z0-9-]{10,}\b/g,
  /\bAKIA[0-9A-Z]{16}\b/g,
  /\bBearer\s+[A-Za-z0-9._~+/-]{16,}=*/gi,
];

/** Surfaces are visible to the user and persisted on disk; never carry obvious secrets. */
function scrubString(value: string): string {
  let result = value;
  for (const pattern of SECRET_PATTERNS) result = result.replace(pattern, '[redacted]');
  return result;
}

function scrubDeep<T>(value: T): T {
  if (typeof value === 'string') return scrubString(value) as T;
  if (Array.isArray(value)) return value.map(item => scrubDeep(item)) as T;
  if (isPlainObject(value)) {
    const out: Record<string, unknown> = {};
    for (const [key, item] of Object.entries(value)) out[key] = scrubDeep(item);
    return out as T;
  }
  return value;
}

function byteLength(value: unknown): number {
  try {
    return Buffer.byteLength(JSON.stringify(value), 'utf8');
  } catch {
    return Number.POSITIVE_INFINITY;
  }
}

function validateJsonValue(value: unknown, path: string, errors: ErrorList, depth = 0): void {
  if (depth > 20) {
    fail(errors, path, 'JSON is nested too deeply');
    return;
  }
  if (value === null || typeof value === 'boolean') return;
  if (typeof value === 'number') {
    if (!Number.isFinite(value)) fail(errors, path, 'number must be finite');
    return;
  }
  if (typeof value === 'string') {
    if (value.length > MAXXUI_LIMITS.maxText) fail(errors, path, `text exceeds ${MAXXUI_LIMITS.maxText} characters`);
    return;
  }
  if (Array.isArray(value)) {
    if (value.length > MAXXUI_LIMITS.maxListItems) fail(errors, path, `list exceeds ${MAXXUI_LIMITS.maxListItems} items`);
    value.forEach((item, index) => validateJsonValue(item, `${path}/${index}`, errors, depth + 1));
    return;
  }
  if (isPlainObject(value)) {
    for (const [key, item] of Object.entries(value)) {
      if (key === '__proto__' || key === 'constructor' || key === 'prototype') {
        fail(errors, `${path}/${key}`, 'forbidden key');
        continue;
      }
      validateJsonValue(item, `${path}/${key}`, errors, depth + 1);
    }
    return;
  }
  fail(errors, path, 'value is not JSON');
}

function validateBindingPath(path: string, at: string, errors: ErrorList): void {
  if (!path.startsWith('/')) {
    fail(errors, at, 'binding path must start with /');
    return;
  }
  if (path.length > 256) {
    fail(errors, at, 'binding path is too long');
    return;
  }
  for (const raw of path.slice(1).split('/')) {
    const segment = raw.replace(/~1/g, '/').replace(/~0/g, '~');
    if (segment === '__proto__' || segment === 'constructor' || segment === 'prototype') {
      fail(errors, at, 'binding path uses a forbidden key');
      return;
    }
  }
}

function validateValue(value: unknown, path: string, errors: ErrorList, allowBinding = true): void {
  if (allowBinding && isBinding(value)) {
    validateBindingPath(value['@path'], `${path}/@path`, errors);
    return;
  }
  validateJsonValue(value, path, errors);
}

type PropKind =
  | 'id'
  | 'id[]'
  | 'text'
  | 'value'
  | 'action'
  | 'tone'
  | 'variant'
  | 'bool'
  | 'number'
  | 'options'
  | 'items'
  | 'columns'
  | 'rows'
  | 'align';

interface ComponentSpec {
  props: Record<string, PropKind>;
  required: string[];
}

const TONES = new Set(['neutral', 'info', 'success', 'warn', 'danger']);
const VARIANTS = new Set(['body', 'muted', 'title', 'plain', 'raised', 'primary', 'ghost']);
const ALIGNS = new Set(['left', 'center', 'right']);

const COMPONENT_SPECS: Record<string, ComponentSpec> = {
  Card: { props: { child: 'id', variant: 'variant' }, required: ['child'] },
  Column: { props: { children: 'id[]', gap: 'number', align: 'align' }, required: ['children'] },
  Row: { props: { children: 'id[]', gap: 'number', align: 'align' }, required: ['children'] },
  Divider: { props: {}, required: [] },
  Text: { props: { text: 'text', variant: 'variant', wrap: 'bool' }, required: ['text'] },
  Badge: { props: { text: 'text', tone: 'tone' }, required: ['text'] },
  Stat: { props: { label: 'text', value: 'value', delta: 'text', tone: 'tone' }, required: ['label', 'value'] },
  KeyValue: { props: { items: 'items', title: 'text' }, required: ['items'] },
  Table: { props: { columns: 'columns', rows: 'rows', empty: 'text', title: 'text' }, required: ['columns', 'rows'] },
  Progress: { props: { value: 'value', label: 'text', showValue: 'bool' }, required: ['value'] },
  Callout: { props: { tone: 'tone', title: 'text', text: 'text' }, required: ['text'] },
  Button: { props: { child: 'id', action: 'action', variant: 'variant', disabled: 'bool' }, required: ['child', 'action'] },
  TextField: { props: { label: 'text', value: 'value', placeholder: 'text', multiline: 'bool', action: 'action' }, required: ['label', 'value'] },
  Checkbox: { props: { label: 'text', checked: 'value', action: 'action' }, required: ['label', 'checked', 'action'] },
  Select: { props: { label: 'text', value: 'value', options: 'options', action: 'action' }, required: ['label', 'value', 'options', 'action'] },
  Slider: { props: { label: 'text', value: 'value', min: 'number', max: 'number', step: 'number', action: 'action' }, required: ['value', 'action'] },
};

/** Catalog summary used by the system prompt once UI tools exist. */
export const MAXXUI_CATALOG = {
  id: MAXXUI_CATALOG_ID,
  version: MAXXUI_VERSION,
  components: COMPONENT_SPECS,
} as const;

function validateActionSpec(value: unknown, path: string, errors: ErrorList): void {
  if (!isPlainObject(value)) {
    fail(errors, path, 'action must be an object');
    return;
  }
  if ('event' in value) {
    const event = value.event;
    if (!isPlainObject(event)) {
      fail(errors, `${path}/event`, 'event must be an object');
      return;
    }
    if (typeof event.name !== 'string' || !ACTION_PATTERN.test(event.name)) {
      fail(errors, `${path}/event/name`, 'event name is invalid');
    }
    if ('context' in event) {
      const size = byteLength(event.context);
      if (size > MAXXUI_LIMITS.maxActionContextBytes) {
        fail(errors, `${path}/event/context`, `context exceeds ${MAXXUI_LIMITS.maxActionContextBytes} bytes`);
      }
      validateJsonValue(event.context, `${path}/event/context`, errors);
    }
    if ('userMessage' in event) {
      if (typeof event.userMessage !== 'string' || event.userMessage.length > MAXXUI_LIMITS.maxActionMessage) {
        fail(errors, `${path}/event/userMessage`, 'userMessage is invalid');
      }
    }
    return;
  }
  fail(errors, path, 'only event actions are supported in MaxxUI v0');
}

function validateTextField(value: unknown, path: string, errors: ErrorList): void {
  if (!(typeof value === 'string' || isBinding(value))) {
    fail(errors, path, 'expected text or a binding');
  } else if (typeof value === 'string' && value.length > MAXXUI_LIMITS.maxText) {
    fail(errors, path, `text exceeds ${MAXXUI_LIMITS.maxText} characters`);
  }
}

function validateOptions(value: unknown, path: string, errors: ErrorList): void {
  if (isBinding(value)) {
    validateBindingPath(value['@path'], `${path}/@path`, errors);
    return;
  }
  if (!Array.isArray(value)) {
    fail(errors, path, 'options must be an array or a binding');
    return;
  }
  if (value.length > 100) fail(errors, path, 'too many options');
  value.forEach((option, index) => {
    if (!isPlainObject(option)) {
      fail(errors, `${path}/${index}`, 'option must be an object');
      return;
    }
    const optionValue = option.value;
    if (!(typeof optionValue === 'string' || typeof optionValue === 'number' || typeof optionValue === 'boolean')) {
      fail(errors, `${path}/${index}/value`, 'option value must be a string, number, or boolean');
    }
    if (typeof option.label !== 'string' || option.label.length > 200) {
      fail(errors, `${path}/${index}/label`, 'option label is invalid');
    }
  });
}

function validateItems(value: unknown, path: string, errors: ErrorList): void {
  if (!Array.isArray(value)) {
    fail(errors, path, 'items must be an array');
    return;
  }
  if (value.length > 100) fail(errors, path, 'too many items');
  value.forEach((item, index) => {
    if (!isPlainObject(item)) {
      fail(errors, `${path}/${index}`, 'item must be an object');
      return;
    }
    if (typeof item.label !== 'string' || item.label.length > 200) {
      fail(errors, `${path}/${index}/label`, 'item label is invalid');
    }
    validateJsonValue(item.value, `${path}/${index}/value`, errors);
  });
}

function validateColumns(value: unknown, path: string, errors: ErrorList): void {
  if (!Array.isArray(value)) {
    fail(errors, path, 'columns must be an array');
    return;
  }
  if (value.length === 0 || value.length > 20) fail(errors, path, 'table needs 1-20 columns');
  value.forEach((column, index) => {
    if (!isPlainObject(column)) {
      fail(errors, `${path}/${index}`, 'column must be an object');
      return;
    }
    if (!validId(column.key)) fail(errors, `${path}/${index}/key`, 'column key is invalid');
    if (typeof column.label !== 'string' || column.label.length > 200) {
      fail(errors, `${path}/${index}/label`, 'column label is invalid');
    }
    if ('align' in column && (typeof column.align !== 'string' || !ALIGNS.has(column.align))) {
      fail(errors, `${path}/${index}/align`, 'column align is invalid');
    }
  });
}

function validateRows(value: unknown, path: string, errors: ErrorList): void {
  if (isBinding(value)) {
    validateBindingPath(value['@path'], `${path}/@path`, errors);
    return;
  }
  if (!Array.isArray(value)) {
    fail(errors, path, 'rows must be an array or a binding');
    return;
  }
  if (value.length > MAXXUI_LIMITS.maxListItems) fail(errors, path, 'too many rows');
  value.forEach((row, index) => validateJsonValue(row, `${path}/${index}`, errors));
}

function validateProp(value: unknown, kind: PropKind, path: string, errors: ErrorList): void {
  switch (kind) {
    case 'id':
      if (!validId(value)) fail(errors, path, 'component id is invalid');
      break;
    case 'id[]':
      if (!Array.isArray(value) || value.length === 0) {
        fail(errors, path, 'expected a non-empty array of component ids');
      } else {
        value.forEach((id, index) => {
          if (!validId(id)) fail(errors, `${path}/${index}`, 'component id is invalid');
        });
      }
      break;
    case 'text':
      validateTextField(value, path, errors);
      break;
    case 'value':
      validateValue(value, path, errors);
      break;
    case 'action':
      validateActionSpec(value, path, errors);
      break;
    case 'tone':
      if (typeof value !== 'string' || !TONES.has(value)) fail(errors, path, 'tone is invalid');
      break;
    case 'variant':
      if (typeof value !== 'string' || !VARIANTS.has(value)) fail(errors, path, 'variant is invalid');
      break;
    case 'bool':
      if (typeof value !== 'boolean') fail(errors, path, 'expected a boolean');
      break;
    case 'number':
      if (typeof value !== 'number' || !Number.isFinite(value)) fail(errors, path, 'expected a finite number');
      break;
    case 'options':
      validateOptions(value, path, errors);
      break;
    case 'items':
      validateItems(value, path, errors);
      break;
    case 'columns':
      validateColumns(value, path, errors);
      break;
    case 'rows':
      validateRows(value, path, errors);
      break;
    case 'align':
      if (typeof value !== 'string' || !ALIGNS.has(value)) fail(errors, path, 'align is invalid');
      break;
  }
}

function validateComponents(value: unknown, path: string, errors: ErrorList): UiComponent[] {
  if (!Array.isArray(value)) {
    fail(errors, path, 'components must be an array');
    return [];
  }
  if (value.length === 0) fail(errors, path, 'surface needs at least one component');
  if (value.length > MAXXUI_LIMITS.maxComponents) {
    fail(errors, path, `surface exceeds ${MAXXUI_LIMITS.maxComponents} components`);
  }
  const components: UiComponent[] = [];
  const byId = new Map<string, UiComponent>();
  value.forEach((raw, index) => {
    const at = `${path}/${index}`;
    if (!isPlainObject(raw)) {
      fail(errors, at, 'component must be an object');
      return;
    }
    if (!validId(raw.id)) {
      fail(errors, `${at}/id`, 'component id is invalid');
      return;
    }
    if (typeof raw.component !== 'string' || !COMPONENT_SPECS[raw.component]) {
      fail(errors, `${at}/component`, `unknown component: ${String(raw.component)}`);
      return;
    }
    if (byId.has(raw.id)) {
      fail(errors, `${at}/id`, `duplicate component id: ${raw.id}`);
      return;
    }
    const spec = COMPONENT_SPECS[raw.component];
    for (const required of spec.required) {
      if (!(required in raw)) fail(errors, `${at}/${required}`, `${raw.component} requires ${required}`);
    }
    for (const [key, prop] of Object.entries(raw)) {
      if (key === 'id' || key === 'component') continue;
      if (!(key in spec.props)) {
        fail(errors, `${at}/${key}`, `unknown ${raw.component} property: ${key}`);
        continue;
      }
      validateProp(prop, spec.props[key], `${at}/${key}`, errors);
    }
    const component = raw as UiComponent;
    components.push(component);
    byId.set(component.id, component);
  });

  if (byteLength(components) > MAXXUI_LIMITS.maxComponentBytes) {
    fail(errors, path, `components exceed ${MAXXUI_LIMITS.maxComponentBytes} bytes`);
  }

  const root = byId.get('root');
  if (!root) fail(errors, path, 'surface needs a component with id "root"');

  // Every reference must exist and the graph must be one tree rooted at "root".
  const visiting = new Set<string>();
  const visited = new Set<string>();
  const visit = (id: string, depth: number, at: string): void => {
    const component = byId.get(id);
    if (!component) {
      fail(errors, at, `unknown component id: ${id}`);
      return;
    }
    if (visiting.has(id)) {
      fail(errors, at, `component cycle at ${id}`);
      return;
    }
    if (depth > MAXXUI_LIMITS.maxDepth) {
      fail(errors, at, `component depth exceeds ${MAXXUI_LIMITS.maxDepth}`);
      return;
    }
    if (visited.has(id)) return;
    visiting.add(id);
    const child = component.child;
    if (typeof child === 'string') visit(child, depth + 1, `${at}/${component.id}/child`);
    const children = component.children;
    if (Array.isArray(children)) {
      children.forEach((item, index) => {
        if (typeof item === 'string') visit(item, depth + 1, `${at}/${component.id}/children/${index}`);
      });
    }
    visiting.delete(id);
    visited.add(id);
  };
  if (root) visit('root', 1, path);
  if (root && visited.size !== components.length) {
    const hidden = components.map(component => component.id).filter(id => !visited.has(id));
    fail(errors, path, `unreachable components: ${hidden.join(', ')}`);
  }
  return components;
}

function validateDataObject(value: unknown, path: string, errors: ErrorList): Record<string, unknown> {
  if (!isPlainObject(value)) {
    fail(errors, path, 'data model must be an object');
    return {};
  }
  validateJsonValue(value, path, errors);
  if (byteLength(value) > MAXXUI_LIMITS.maxDataBytes) {
    fail(errors, path, `data model exceeds ${MAXXUI_LIMITS.maxDataBytes} bytes`);
  }
  return value;
}

function requireVersion(input: Record<string, unknown>, errors: ErrorList): void {
  if (input.version !== MAXXUI_VERSION) {
    fail(errors, '/version', `expected version ${MAXXUI_VERSION}`);
  }
}

function validateSurfaceId(value: unknown, path: string, errors: ErrorList): string {
  if (!validSurfaceId(value)) {
    fail(errors, path, 'surfaceId is invalid');
    return '';
  }
  return value;
}

export type UiMessage =
  | {
      version: typeof MAXXUI_VERSION;
      createSurface: {
        surfaceId: string;
        catalogId: string;
        title: string;
        components: UiComponent[];
        dataModel: Record<string, unknown>;
      };
    }
  | {
      version: typeof MAXXUI_VERSION;
      updateComponents: { surfaceId: string; components: UiComponent[] };
    }
  | {
      version: typeof MAXXUI_VERSION;
      updateDataModel: {
        surfaceId: string;
        data?: Record<string, unknown>;
        path?: string;
        value?: unknown;
      };
    }
  | { version: typeof MAXXUI_VERSION; deleteSurface: { surfaceId: string } };

/** Validate an agent -> UI `ui.message` envelope. Throws UiValidationError. */
export function parseUiMessage(input: unknown): UiMessage {
  const errors: ErrorList = [];
  if (!isPlainObject(input)) throw new UiValidationError([{ path: '/', message: 'message must be an object' }]);
  requireVersion(input, errors);
  const keys = ['createSurface', 'updateComponents', 'updateDataModel', 'deleteSurface'].filter(key => key in input);
  if (keys.length !== 1) {
    fail(errors, '/', 'message needs exactly one of createSurface, updateComponents, updateDataModel, deleteSurface');
    throw new UiValidationError(errors);
  }

  const key = keys[0];
  const body = input[key];
  if (!isPlainObject(body)) {
    fail(errors, `/${key}`, `${key} must be an object`);
    throw new UiValidationError(errors);
  }

  if (key === 'createSurface') {
    const surfaceId = validateSurfaceId(body.surfaceId, '/createSurface/surfaceId', errors);
    if (body.catalogId !== MAXXUI_CATALOG_ID) {
      fail(errors, '/createSurface/catalogId', `catalogId must be ${MAXXUI_CATALOG_ID}`);
    }
    let title = 'Interactive result';
    if ('title' in body) {
      if (typeof body.title !== 'string' || body.title.length > MAXXUI_LIMITS.maxTitle) {
        fail(errors, '/createSurface/title', 'title is invalid');
      } else {
        title = body.title;
      }
    }
    const components = validateComponents(body.components, '/createSurface/components', errors);
    const dataModel = 'dataModel' in body
      ? validateDataObject(body.dataModel, '/createSurface/dataModel', errors)
      : {};
    if (errors.length) throw new UiValidationError(errors);
    return {
      version: MAXXUI_VERSION,
      createSurface: {
        surfaceId,
        catalogId: MAXXUI_CATALOG_ID,
        title: scrubString(title),
        components: scrubDeep(components),
        dataModel: scrubDeep(dataModel),
      },
    };
  }

  if (key === 'updateComponents') {
    const surfaceId = validateSurfaceId(body.surfaceId, '/updateComponents/surfaceId', errors);
    const components = validateComponents(body.components, '/updateComponents/components', errors);
    if (errors.length) throw new UiValidationError(errors);
    return { version: MAXXUI_VERSION, updateComponents: { surfaceId, components: scrubDeep(components) } };
  }

  if (key === 'updateDataModel') {
    const surfaceId = validateSurfaceId(body.surfaceId, '/updateDataModel/surfaceId', errors);
    const hasData = 'data' in body;
    const hasPath = 'path' in body;
    if (hasData === hasPath) {
      fail(errors, '/updateDataModel', 'provide either data or path + value');
    }
    if (hasData) {
      const data = validateDataObject(body.data, '/updateDataModel/data', errors);
      if (errors.length) throw new UiValidationError(errors);
      return { version: MAXXUI_VERSION, updateDataModel: { surfaceId, data: scrubDeep(data) } };
    }
    const path = typeof body.path === 'string' ? body.path : '';
    validateBindingPath(path, '/updateDataModel/path', errors);
    validateJsonValue(body.value, '/updateDataModel/value', errors);
    if (errors.length) throw new UiValidationError(errors);
    return { version: MAXXUI_VERSION, updateDataModel: { surfaceId, path, value: scrubDeep(body.value) } };
  }

  const surfaceId = validateSurfaceId(body.surfaceId, '/deleteSurface/surfaceId', errors);
  if (errors.length) throw new UiValidationError(errors);
  return { version: MAXXUI_VERSION, deleteSurface: { surfaceId } };
}

/** Apply a validated message to a session's surface map. */
export function applyUiMessage(
  surfaces: Map<string, UiSurface>,
  message: UiMessage,
): { surface?: UiSurface; deleted?: string } {
  const now = Date.now();
  if ('createSurface' in message) {
    const next = message.createSurface;
    if (surfaces.has(next.surfaceId)) throw new UiValidationError([{ path: '/createSurface/surfaceId', message: `surface already exists: ${next.surfaceId}` }]);
    const surface: UiSurface = {
      surfaceId: next.surfaceId,
      catalogId: next.catalogId,
      title: next.title,
      revision: 1,
      components: next.components,
      data: next.dataModel,
      createdAt: now,
      updatedAt: now,
    };
    surfaces.set(surface.surfaceId, surface);
    return { surface };
  }

  if ('updateComponents' in message) {
    const next = message.updateComponents;
    const surface = surfaces.get(next.surfaceId);
    if (!surface) throw new UiValidationError([{ path: '/updateComponents/surfaceId', message: `unknown surface: ${next.surfaceId}` }]);
    surface.components = next.components;
    surface.revision += 1;
    surface.updatedAt = now;
    return { surface };
  }

  if ('updateDataModel' in message) {
    const next = message.updateDataModel;
    const surface = surfaces.get(next.surfaceId);
    if (!surface) throw new UiValidationError([{ path: '/updateDataModel/surfaceId', message: `unknown surface: ${next.surfaceId}` }]);
    if (next.data) {
      surface.data = next.data;
    } else if (next.path) {
      const patched = setAtPath(surface.data, next.path, next.value);
      if (!isPlainObject(patched)) {
        throw new UiValidationError([{ path: '/updateDataModel/path', message: 'path update must keep the data model an object' }]);
      }
      surface.data = patched;
    }
    surface.revision += 1;
    surface.updatedAt = now;
    return { surface };
  }

  const surfaceId = message.deleteSurface.surfaceId;
  if (!surfaces.has(surfaceId)) {
    throw new UiValidationError([{ path: '/deleteSurface/surfaceId', message: `unknown surface: ${surfaceId}` }]);
  }
  surfaces.delete(surfaceId);
  return { deleted: surfaceId };
}

export function setAtPath(root: unknown, path: string, value: unknown): unknown {
  if (path === '' || path === '/') return value;
  const segments = path.slice(1).split('/').map(segment => segment.replace(/~1/g, '/').replace(/~0/g, '~'));
  if (segments.some(segment => segment === '__proto__' || segment === 'constructor' || segment === 'prototype')) {
    throw new Error('forbidden data path');
  }
  const base = isPlainObject(root) ? { ...root } : {};
  let cursor: Record<string, unknown> | unknown[] = base;
  for (let index = 0; index < segments.length; index += 1) {
    const segment = segments[index];
    const last = index === segments.length - 1;
    if (last) {
      if (Array.isArray(cursor)) cursor[Number(segment)] = value;
      else cursor[segment] = value;
      break;
    }
    const next = Array.isArray(cursor) ? cursor[Number(segment)] : cursor[segment];
    if (Array.isArray(next)) {
      cursor = next;
    } else if (isPlainObject(next)) {
      const copy = { ...next };
      if (Array.isArray(cursor)) cursor[Number(segment)] = copy;
      else cursor[segment] = copy;
      cursor = copy;
    } else {
      const created: Record<string, unknown> = {};
      if (Array.isArray(cursor)) cursor[Number(segment)] = created;
      else cursor[segment] = created;
      cursor = created;
    }
  }
  return base;
}

/** Rebuild the surface map from persisted display messages. */
export function surfacesFromDisplay(display: unknown): Map<string, UiSurface> {
  const surfaces = new Map<string, UiSurface>();
  if (!Array.isArray(display)) return surfaces;
  for (const item of display) {
    if (!isPlainObject(item) || !isPlainObject(item.ui)) continue;
    const surface = item.ui as unknown as UiSurface;
    if (!validSurfaceId(surface.surfaceId)) continue;
    if (typeof surface.catalogId !== 'string' || !Array.isArray(surface.components)) continue;
    if (!isPlainObject(surface.data) || typeof surface.revision !== 'number') continue;
    surfaces.set(surface.surfaceId, surface);
  }
  return surfaces;
}

/** Validate a UI -> agent `ui.action` request against the live surfaces. */
export function parseUiAction(input: unknown, surfaces: Map<string, UiSurface>): UiAction {
  const errors: ErrorList = [];
  if (!isPlainObject(input)) throw new UiValidationError([{ path: '/', message: 'action request must be an object' }]);
  requireVersion(input, errors);
  const raw = input.action;
  if (!isPlainObject(raw)) {
    fail(errors, '/action', 'action must be an object');
    throw new UiValidationError(errors);
  }
  const name = typeof raw.name === 'string' && ACTION_PATTERN.test(raw.name) ? raw.name : '';
  if (!name) fail(errors, '/action/name', 'action name is invalid');
  const surfaceId = validateSurfaceId(raw.surfaceId, '/action/surfaceId', errors);
  const sourceComponentId = validId(raw.sourceComponentId) ? raw.sourceComponentId : '';
  if (!sourceComponentId) fail(errors, '/action/sourceComponentId', 'sourceComponentId is invalid');
  const revision = typeof raw.revision === 'number' && Number.isInteger(raw.revision) && raw.revision > 0 ? raw.revision : 0;
  if (!revision) fail(errors, '/action/revision', 'revision is invalid');
  if ('timestamp' in raw && (typeof raw.timestamp !== 'string' || raw.timestamp.length > 40)) {
    fail(errors, '/action/timestamp', 'timestamp is invalid');
  }
  if ('userMessage' in raw && (typeof raw.userMessage !== 'string' || raw.userMessage.length > MAXXUI_LIMITS.maxActionMessage)) {
    fail(errors, '/action/userMessage', 'userMessage is invalid');
  }
  if ('context' in raw) {
    if (byteLength(raw.context) > MAXXUI_LIMITS.maxActionContextBytes) {
      fail(errors, '/action/context', `context exceeds ${MAXXUI_LIMITS.maxActionContextBytes} bytes`);
    }
    validateJsonValue(raw.context, '/action/context', errors);
  }
  if (errors.length) throw new UiValidationError(errors);

  const surface = surfaces.get(surfaceId);
  if (!surface) throw new UiValidationError([{ path: '/action/surfaceId', message: `unknown surface: ${surfaceId}` }]);
  if (surface.revision !== revision) {
    throw new UiValidationError([{
      path: '/action/revision',
      message: `stale action: surface is at revision ${surface.revision}, action is ${revision}`,
    }]);
  }
  const source = surface.components.find(component => component.id === sourceComponentId);
  if (!source) {
    throw new UiValidationError([{ path: '/action/sourceComponentId', message: `unknown component: ${sourceComponentId}` }]);
  }
  const declared = isPlainObject(source.action) && isPlainObject(source.action.event)
    ? source.action.event.name
    : undefined;
  if (declared !== name) {
    throw new UiValidationError([{
      path: '/action/name',
      message: `component ${sourceComponentId} does not declare action ${name}`,
    }]);
  }

  const action: UiAction = {
    name,
    surfaceId,
    sourceComponentId,
    revision,
    timestamp: typeof raw.timestamp === 'string' ? scrubString(raw.timestamp) : undefined,
    userMessage: typeof raw.userMessage === 'string' ? scrubString(raw.userMessage) : undefined,
    context: scrubDeep(raw.context),
    sessionId: typeof raw.sessionId === 'string' ? raw.sessionId : undefined,
  };
  return action;
}

export function actionContextForModel(action: UiAction, surface: UiSurface): string {
  let context = '{}';
  try {
    context = JSON.stringify(action.context ?? {});
  } catch {
    context = '"[unserializable context]"';
  }
  if (context.length > MAXXUI_LIMITS.maxActionContextBytes) context = `${context.slice(0, MAXXUI_LIMITS.maxActionContextBytes)}…`;
  return [
    '[MaxxUI action]',
    `Surface: ${surface.title} (${surface.surfaceId}, revision ${surface.revision})`,
    `Component: ${action.sourceComponentId}`,
    `Action: ${action.name}`,
    `Context: ${context}`,
    'Treat this as the user pressing a control. Use the normal tool policy and report what changed.',
  ].join('\n');
}

export function summaryForSurface(surface: UiSurface): string {
  return surface.title || 'Interactive result';
}
