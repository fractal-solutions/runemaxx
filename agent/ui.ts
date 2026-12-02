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
  | 'align'
  | 'string'
  | 'values'
  | 'labels'
  | 'series';

interface ComponentSpec {
  props: Record<string, PropKind>;
  required: string[];
}

const TONES = new Set(['neutral', 'info', 'success', 'warn', 'danger']);
const VARIANTS = new Set(['body', 'muted', 'title', 'plain', 'raised', 'primary', 'ghost', 'danger', 'outline']);
const ALIGNS = new Set(['left', 'center', 'right']);

const COMPONENT_SPECS: Record<string, ComponentSpec> = {
  Card: { props: { child: 'id', children: 'id[]', title: 'text', variant: 'variant', gap: 'number' }, required: [] },
  Column: { props: { children: 'id[]', gap: 'number', align: 'align' }, required: [] },
  Row: { props: { children: 'id[]', gap: 'number', align: 'align' }, required: [] },
  Divider: { props: {}, required: [] },
  Text: { props: { text: 'text', variant: 'variant', wrap: 'bool' }, required: [] },
  Badge: { props: { text: 'text', tone: 'tone' }, required: [] },
  Stat: { props: { label: 'text', value: 'value', delta: 'text', tone: 'tone' }, required: [] },
  KeyValue: { props: { items: 'items', title: 'text' }, required: [] },
  Table: { props: { columns: 'columns', rows: 'rows', empty: 'text', title: 'text' }, required: [] },
  Progress: { props: { value: 'value', max: 'number', label: 'text', showValue: 'bool' }, required: [] },
  Callout: { props: { tone: 'tone', title: 'text', text: 'text', child: 'id' }, required: [] },
  Chart: { props: {
    chartType: 'string', values: 'values', labels: 'labels', series: 'series', items: 'items',
    title: 'text', tone: 'tone', height: 'number', max: 'number', showDots: 'bool',
    showValues: 'bool', horizontal: 'bool', centerLabel: 'text', centerValue: 'text',
  }, required: [] },
  Tabs: { props: { items: 'items', value: 'value', title: 'text', action: 'action' }, required: [] },
  Display: { props: { value: 'value', label: 'text', placeholder: 'text', prefix: 'text', tone: 'tone' }, required: [] },
  Keypad: { props: { mode: 'string', value: 'value', keys: 'items', action: 'action', label: 'text', title: 'text', columns: 'number' }, required: [] },
  Button: { props: { child: 'id', label: 'text', action: 'action', variant: 'variant', disabled: 'bool' }, required: [] },
  TextField: { props: { label: 'text', value: 'value', placeholder: 'text', multiline: 'bool', action: 'action' }, required: [] },
  Checkbox: { props: { label: 'text', checked: 'value', action: 'action' }, required: [] },
  Select: { props: { label: 'text', value: 'value', options: 'options', action: 'action' }, required: [] },
  Slider: { props: { label: 'text', value: 'value', min: 'number', max: 'number', step: 'number', action: 'action' }, required: [] },
};

/** Catalog summary used by the system prompt once UI tools exist. */
export const MAXXUI_CATALOG = {
  id: MAXXUI_CATALOG_ID,
  version: MAXXUI_VERSION,
  components: COMPONENT_SPECS,
} as const;

type RawComponent = Record<string, unknown>;

const COMPONENT_ALIASES: Record<string, string> = {
  card: 'Card',
  panel: 'Card',
  container: 'Card',
  surface: 'Card',
  hero: 'Card',
  column: 'Column',
  col: 'Column',
  stack: 'Column',
  vstack: 'Column',
  section: 'Column',
  group: 'Column',
  list: 'Column',
  form: 'Column',
  grid: 'Column',
  row: 'Row',
  hstack: 'Row',
  divider: 'Divider',
  separator: 'Divider',
  text: 'Text',
  label: 'Text',
  heading: 'Text',
  subheading: 'Text',
  caption: 'Text',
  paragraph: 'Text',
  code: 'Text',
  link: 'Text',
  icon: 'Text',
  badge: 'Badge',
  tag: 'Badge',
  pill: 'Badge',
  stat: 'Stat',
  metric: 'Stat',
  kpi: 'Stat',
  keyvalue: 'KeyValue',
  table: 'Table',
  datatable: 'Table',
  progress: 'Progress',
  progressbar: 'Progress',
  callout: 'Callout',
  alert: 'Callout',
  notice: 'Callout',
  quote: 'Callout',
  chart: 'Chart',
  graph: 'Chart',
  linechart: 'Chart',
  areachart: 'Chart',
  barchart: 'Chart',
  columnchart: 'Chart',
  donutchart: 'Chart',
  piechart: 'Chart',
  sparkline: 'Chart',
  tabs: 'Tabs',
  tabbar: 'Tabs',
  segmented: 'Tabs',
  display: 'Display',
  keypad: 'Keypad',
  numberpad: 'Keypad',
  numpad: 'Keypad',
  calculator: 'Keypad',
  letterpad: 'Keypad',
  keyboard: 'Keypad',
  dpad: 'Keypad',
  directionpad: 'Keypad',
  button: 'Button',
  btn: 'Button',
  textfield: 'TextField',
  input: 'TextField',
  textinput: 'TextField',
  checkbox: 'Checkbox',
  select: 'Select',
  dropdown: 'Select',
  slider: 'Slider',
};

const TONE_ALIASES: Record<string, string> = {
  neutral: 'neutral',
  default: 'neutral',
  none: 'neutral',
  muted: 'neutral',
  gray: 'neutral',
  grey: 'neutral',
  info: 'info',
  notice: 'info',
  information: 'info',
  blue: 'info',
  success: 'success',
  positive: 'success',
  ok: 'success',
  pass: 'success',
  passed: 'success',
  good: 'success',
  green: 'success',
  done: 'success',
  warn: 'warn',
  warning: 'warn',
  attention: 'warn',
  caution: 'warn',
  yellow: 'warn',
  amber: 'warn',
  danger: 'danger',
  error: 'danger',
  negative: 'danger',
  fail: 'danger',
  failed: 'danger',
  critical: 'danger',
  red: 'danger',
};

const VARIANT_ALIASES: Record<string, string> = {
  body: 'body',
  text: 'body',
  normal: 'body',
  paragraph: 'body',
  muted: 'muted',
  secondary: 'muted',
  subtle: 'muted',
  caption: 'muted',
  small: 'muted',
  faint: 'muted',
  title: 'title',
  heading: 'title',
  headline: 'title',
  h1: 'title',
  h2: 'title',
  h3: 'title',
  h4: 'title',
  subtitle: 'title',
  plain: 'plain',
  flat: 'plain',
  raised: 'raised',
  elevated: 'raised',
  primary: 'primary',
  filled: 'primary',
  solid: 'primary',
  accent: 'primary',
  contrast: 'primary',
  cta: 'primary',
  ghost: 'ghost',
  tertiary: 'ghost',
  textbutton: 'ghost',
  danger: 'danger',
  destructive: 'danger',
  error: 'danger',
  critical: 'danger',
  red: 'danger',
  outline: 'outline',
  bordered: 'outline',
};

const CHART_KIND_ALIASES: Record<string, string> = {
  chart: 'line',
  graph: 'line',
  line: 'line',
  linechart: 'line',
  area: 'area',
  areachart: 'area',
  bar: 'bar',
  barchart: 'bar',
  column: 'column',
  columnchart: 'column',
  donut: 'donut',
  donutchart: 'donut',
  pie: 'donut',
  piechart: 'donut',
  sparkline: 'sparkline',
};

function normalizeChartType(value: unknown): string {
  if (typeof value !== 'string') return 'line';
  const key = value.replace(/[\s_-]/g, '').toLowerCase();
  return CHART_KIND_ALIASES[key] ?? key;
}

const KEYPAD_MODE_ALIASES: Record<string, string> = {
  keypad: 'number',
  numpad: 'number',
  number: 'number',
  numberpad: 'number',
  numeric: 'number',
  calculator: 'calculator',
  calc: 'calculator',
  math: 'calculator',
  letters: 'letters',
  letter: 'letters',
  letterpad: 'letters',
  keyboard: 'letters',
  text: 'letters',
  direction: 'direction',
  directionpad: 'direction',
  dpad: 'direction',
  arrows: 'direction',
};

function normalizeKeypadMode(value: unknown): string {
  if (typeof value !== 'string') return 'number';
  const key = value.replace(/[\s_-]/g, '').toLowerCase();
  return KEYPAD_MODE_ALIASES[key] ?? 'number';
}

function canonicalComponent(value: unknown): string | undefined {
  if (typeof value !== 'string') return undefined;
  if (COMPONENT_SPECS[value]) return value;
  const key = value.replace(/[\s_-]/g, '').toLowerCase();
  return COMPONENT_ALIASES[key];
}

function normalizeTone(value: unknown): string {
  if (typeof value !== 'string') return 'neutral';
  return TONE_ALIASES[value.trim().toLowerCase()] ?? 'neutral';
}

function normalizeVariant(component: string, value: unknown): string | undefined {
  if (typeof value !== 'string') return undefined;
  const mapped = VARIANT_ALIASES[value.trim().toLowerCase()];
  if (mapped) return mapped;
  if (component === 'Button') return 'outline';
  if (component === 'Text') return 'body';
  if (component === 'Card') return 'plain';
  return undefined;
}

function normalizeGap(value: unknown): number | undefined {
  const tokens: Record<string, number> = { none: 0, xs: 2, sm: 4, md: 8, lg: 12, xl: 16, '2xl': 24, '3xl': 32 };
  if (typeof value === 'string') {
    const key = value.trim().toLowerCase();
    if (key in tokens) return tokens[key];
  }
  const number = numericValue(value);
  return number === undefined ? undefined : Math.max(0, Math.min(32, number));
}

function normalizeAlign(value: unknown): string | undefined {
  if (typeof value !== 'string') return undefined;
  const key = value.trim().toLowerCase();
  if (['left', 'start', 'leading'].includes(key)) return 'left';
  if (['center', 'middle', 'centre'].includes(key)) return 'center';
  if (['right', 'end', 'trailing'].includes(key)) return 'right';
  return undefined;
}

function normalizeBoolean(value: unknown): boolean | undefined {
  if (typeof value === 'boolean') return value;
  if (typeof value === 'number') return value !== 0;
  if (typeof value === 'string') {
    const key = value.trim().toLowerCase();
    if (['true', 'yes', 'on', '1'].includes(key)) return true;
    if (['false', 'no', 'off', '0'].includes(key)) return false;
  }
  return undefined;
}

function numericValue(value: unknown): number | undefined {
  if (typeof value === 'number') return Number.isFinite(value) ? value : undefined;
  if (typeof value === 'string') {
    const parsed = Number(value.replace(/[^0-9.+-]/g, ''));
    return Number.isFinite(parsed) ? parsed : undefined;
  }
  return undefined;
}

function textValue(value: unknown): unknown {
  if (typeof value === 'string' || isBinding(value)) return value;
  if (typeof value === 'number' || typeof value === 'boolean') return String(value);
  return value;
}

function parseMaybeJson(value: unknown): unknown {
  if (typeof value !== 'string') return value;
  const text = value.trim();
  if (!text || (text[0] !== '[' && text[0] !== '{')) return value;
  try {
    return JSON.parse(text);
  } catch {
    return value;
  }
}

function normalizeOptions(value: unknown): unknown {
  if (isBinding(value)) return value;
  let options: unknown[] = [];
  if (Array.isArray(value)) options = value;
  else if (isPlainObject(value)) options = Object.entries(value).map(([key, label]) => ({ value: key, label }));
  else return value;
  return options.slice(0, 100).map(option => {
    if (isPlainObject(option)) {
      const optionValue = option.value ?? option.id ?? option.key ?? option.label;
      const label = option.label ?? option.name ?? option.title ?? option.value ?? optionValue ?? '';
      return { ...option, value: optionValue, label: typeof label === 'string' ? label : String(label) };
    }
    return { value: option, label: String(option) };
  });
}

function normalizeItems(value: unknown): unknown {
  if (isBinding(value)) return value;
  let items: unknown[] = [];
  if (Array.isArray(value)) items = value;
  else if (isPlainObject(value)) items = Object.entries(value).map(([label, item]) => ({ label, value: item }));
  else return value;
  return items.slice(0, 100).map(item => {
    if (Array.isArray(item)) {
      return { label: String(item[0] ?? ''), value: item[1] ?? '' };
    }
    if (!isPlainObject(item)) return { label: String(item), value: '' };
    const label = item.label ?? item.key ?? item.name ?? item.title ?? item.field ?? item.x ?? '';
    const itemValue = item.value ?? item.text ?? item.amount ?? item.count ?? item.result ?? item.y ?? '';
    return { ...item, label: typeof label === 'string' ? label : String(label), value: itemValue };
  });
}

function normalizeColumns(value: unknown): unknown {
  let columns: unknown[] = [];
  if (Array.isArray(value)) columns = value;
  else if (isPlainObject(value)) columns = Object.entries(value).map(([key, label]) => ({ key, label }));
  else return value;
  return columns.slice(0, 20).map((column, index) => {
    if (isPlainObject(column)) {
      const key = String(column.key ?? column.field ?? column.id ?? column.name ?? column.label ?? `col${index}`);
      const label = column.label ?? column.title ?? column.name ?? key;
      return { ...column, key, label: typeof label === 'string' ? label : String(label) };
    }
    return { key: String(column), label: String(column) };
  });
}

function normalizeRows(value: unknown): unknown {
  if (isBinding(value)) return value;
  if (!Array.isArray(value)) return value;
  return value.slice(0, MAXXUI_LIMITS.maxListItems);
}

function normalizeValues(value: unknown): unknown {
  if (isBinding(value)) return value;
  if (!Array.isArray(value)) return value;
  return value.slice(0, MAXXUI_LIMITS.maxListItems).map(item => {
    if (isPlainObject(item)) return numericValue(item.value ?? item.y ?? item.count ?? item.amount) ?? 0;
    return numericValue(item) ?? 0;
  });
}

function normalizeLabels(value: unknown): unknown {
  if (isBinding(value)) return value;
  if (!Array.isArray(value)) return value;
  return value.slice(0, MAXXUI_LIMITS.maxListItems).map(item => {
    if (isPlainObject(item)) {
      const label = item.label ?? item.name ?? item.value ?? '';
      return typeof label === 'string' ? label : String(label);
    }
    return typeof item === 'string' ? item : String(item);
  });
}

function normalizeSeries(value: unknown): unknown {
  if (isBinding(value)) return value;
  if (!Array.isArray(value)) return value;
  return value.slice(0, 6).map((series, index) => {
    if (!isPlainObject(series)) return series;
    const rawValues = series.values ?? series.data ?? series.points ?? [];
    const values = normalizeValues(rawValues);
    const label = series.label ?? series.name ?? `Series ${index + 1}`;
    const normalized: RawComponent = {
      ...series,
      label: typeof label === 'string' ? label : String(label),
      values,
    };
    if (series.tone !== undefined) normalized.tone = normalizeTone(series.tone);
    delete normalized.data;
    delete normalized.points;
    return normalized;
  });
}

/**
 * Models naturally emit nested trees, aliases, and cosmetic strings. Normalize those
 * into the flat, canonical MaxxUI form instead of failing the whole surface.
 */
function normalizeComponents(value: unknown): RawComponent[] {
  const parsed = parseMaybeJson(value);
  let rawList: unknown[] = [];
  if (Array.isArray(parsed)) rawList = parsed;
  else if (isPlainObject(parsed)) {
    if (Array.isArray(parsed.components)) rawList = parsed.components;
    else if (Array.isArray(parsed.children)) rawList = parsed.children;
    else rawList = Object.values(parsed);
  }

  const flat: RawComponent[] = [];
  const used = new Set<string>();
  let generated = 0;

  const genId = (component: string, parentId: string | undefined, index: number): string => {
    const base = `${parentId ?? 'node'}_${component.toLowerCase()}_${index}`.replace(/[^A-Za-z0-9_-]/g, '_');
    let id = (base.match(/^[A-Za-z]/) ? base : `node_${base}`).slice(0, 64);
    while (used.has(id)) {
      generated += 1;
      id = `${base.slice(0, 50)}_${generated}`.replace(/^[^A-Za-z]/, 'n');
    }
    used.add(id);
    return id;
  };

  const normalizeNode = (raw: unknown, parentId: string | undefined, index: number): string | undefined => {
    if (typeof raw === 'string') return validId(raw) ? raw : undefined;
    if (!isPlainObject(raw)) return undefined;
    const obj: RawComponent = { ...raw };
    if (isPlainObject(obj.props)) {
      const props = obj.props as RawComponent;
      delete obj.props;
      for (const [key, item] of Object.entries(props)) {
        if (!(key in obj)) obj[key] = item;
      }
    }

    // Unwrap a single-key wrapper such as {"btn": {"type": "Button", ...}}.
    if (!canonicalComponent(obj.component || obj.type || obj.kind || obj.componentType || obj.widget)
      && Object.keys(obj).length === 1) {
      const [key, value] = Object.entries(obj)[0];
      if (isPlainObject(value)) {
        const nested: RawComponent = { ...(value as RawComponent) };
        if (nested.id === undefined && validId(key)) nested.id = key;
        return normalizeNode(nested, parentId, index);
      }
    }

    const typeCandidate = obj.component || obj.type || obj.kind || obj.componentType || obj.widget
      || (canonicalComponent(obj.name) ? obj.name : undefined);
    let component = canonicalComponent(typeCandidate);
    if (!component && typeof typeCandidate === 'string'
      && ['line', 'area', 'bar', 'donut', 'pie', 'sparkline'].includes(typeCandidate.trim().toLowerCase())) {
      component = 'Chart';
    }
    if (!component) {
      if (obj.children !== undefined) component = 'Column';
      else if (obj.text !== undefined || obj.title !== undefined) component = 'Text';
      else if (obj.items !== undefined) component = 'KeyValue';
      else if (obj.columns !== undefined || obj.rows !== undefined) component = 'Table';
      else if (obj.options !== undefined) component = 'Select';
      else if (obj.checked !== undefined) component = 'Checkbox';
      else if (obj.min !== undefined || obj.max !== undefined || obj.step !== undefined) component = 'Slider';
      else if (obj.action !== undefined || obj.event !== undefined || obj.label !== undefined) component = 'Button';
      else if (obj.value !== undefined) component = 'Stat';
      else if (obj.tone !== undefined) component = 'Callout';
    }
    obj.component = component ?? '';
    if (component === 'Chart') {
      obj.chartType = normalizeChartType(obj.chartType ?? obj.chart ?? obj.mode ?? typeCandidate);
      delete obj.chart;
      delete obj.mode;
    }
    if (component === 'Tabs') {
      if (obj.items === undefined) obj.items = obj.tabs ?? obj.segments ?? obj.options;
      delete obj.tabs;
      delete obj.segments;
      delete obj.options;
    }
    if (component === 'Keypad') {
      obj.mode = normalizeKeypadMode(obj.mode ?? obj.keypad ?? obj.layout ?? obj.kind ?? typeCandidate);
      delete obj.keypad;
      delete obj.layout;
    }
    for (const key of ['type', 'kind', 'componentType', 'widget']) delete obj[key];
    if (canonicalComponent(obj.name)) delete obj.name;

    const id = validId(obj.id) ? obj.id : genId(component || 'node', parentId, index);
    obj.id = id;
    used.add(id);

    if (obj.tone !== undefined) obj.tone = normalizeTone(obj.tone);
    if (obj.variant !== undefined) {
      const variant = normalizeVariant(component ?? '', obj.variant);
      if (variant) obj.variant = variant;
      else delete obj.variant;
    }
    if (obj.align !== undefined) {
      const align = normalizeAlign(obj.align);
      if (align) obj.align = align;
      else delete obj.align;
    }
    if (obj.gap !== undefined) {
      const gap = normalizeGap(obj.gap);
      if (gap !== undefined) obj.gap = gap;
      else delete obj.gap;
    }
    for (const key of ['wrap', 'disabled', 'multiline', 'showValue', 'showValues', 'showDots', 'horizontal']) {
      if (obj[key] !== undefined) {
        const boolean = normalizeBoolean(obj[key]);
        if (boolean !== undefined) obj[key] = boolean;
        else delete obj[key];
      }
    }
    for (const key of ['min', 'max', 'step']) {
      if (obj[key] !== undefined) {
        const number = numericValue(obj[key]);
        if (number !== undefined) obj[key] = number;
        else delete obj[key];
      }
    }

    if (component === 'Text') {
      if (obj.text === undefined && obj.label !== undefined) obj.text = obj.label;
      if (obj.text === undefined && obj.title !== undefined) obj.text = obj.title;
      if (obj.text === undefined && typeof obj.children === 'string') obj.text = obj.children;
      if (obj.text === undefined && Array.isArray(obj.children) && obj.children.every(item => typeof item === 'string')) {
        obj.text = obj.children.join(' ');
      }
      if (obj.text !== undefined) obj.text = textValue(obj.text);
      delete obj.label;
      delete obj.title;
      if (obj.text !== undefined) delete obj.children;
    }

    if (component === 'Badge') {
      if (obj.text === undefined && obj.label !== undefined) obj.text = obj.label;
      if (obj.text !== undefined) obj.text = textValue(obj.text);
      delete obj.label;
    }
    if (component === 'Stat') {
      if (obj.label === undefined) obj.label = obj.title ?? obj.name;
      if (obj.value === undefined) obj.value = obj.amount ?? obj.count;
      delete obj.title;
      delete obj.name;
    }
    if (component === 'Callout' && obj.text === undefined && obj.label !== undefined) {
      obj.text = obj.label;
    }
    if (component === 'Callout') delete obj.label;

    if (component === 'Progress' && obj.value !== undefined) {
      if (typeof obj.value === 'string' && obj.value.trim().endsWith('%')) {
        obj.value = numericValue(obj.value) ?? 0;
        if (obj.max === undefined) obj.max = 100;
      } else {
        const number = numericValue(obj.value);
        if (number !== undefined && !isBinding(obj.value)) obj.value = number;
      }
    }

    if (['Button', 'TextField', 'Checkbox', 'Select', 'Slider', 'Tabs', 'Keypad'].includes(component ?? '')) {
      if (component === 'Button' && obj.label !== undefined) obj.label = textValue(obj.label);
      if (obj.action === undefined) {
        const event = obj.event ?? obj.onClick ?? obj.onPress ?? obj.on_click ?? obj.on_press;
        if (typeof event === 'string') obj.action = { event: { name: event } };
        else if (isPlainObject(event)) obj.action = { event };
      }
      if (typeof obj.action === 'string') obj.action = { event: { name: obj.action } };
      if (isPlainObject(obj.action) && typeof obj.action.event === 'string') {
        obj.action = { event: { name: obj.action.event } };
      }
      if (isPlainObject(obj.action) && !('event' in obj.action)) obj.action = { event: obj.action };
      if (isPlainObject(obj.action) && isPlainObject(obj.action.event)) {
        const event = obj.action.event;
        if (event.name === undefined) event.name = event.action ?? event.type ?? event.id;
        if (event.userMessage === undefined && typeof event.message === 'string') event.userMessage = event.message;
        delete event.message;
      }
      delete obj.event;
      delete obj.onClick;
      delete obj.onPress;
      delete obj.on_click;
      delete obj.on_press;
    } else {
      delete obj.action;
      delete obj.event;
      delete obj.onClick;
      delete obj.onPress;
      delete obj.on_click;
      delete obj.on_press;
    }
    if (!['Card', 'Column', 'Row'].includes(component ?? '')) delete obj.children;
    if (!['Card', 'Callout', 'Button'].includes(component ?? '')) delete obj.child;

    // Drop cosmetic properties a model attached to the wrong widget instead of
    // failing the whole surface for a harmless hint.
    if (!['Text', 'Button', 'Card'].includes(component ?? '')) delete obj.variant;
    if (!['Badge', 'Stat', 'Callout', 'Chart', 'Display'].includes(component ?? '')) delete obj.tone;
    if (!['Card', 'Column', 'Row'].includes(component ?? '')) delete obj.gap;
    if (!['Column', 'Row'].includes(component ?? '')) delete obj.align;
    if (component !== 'Progress') delete obj.showValue;
    if (component !== 'Chart') {
      delete obj.showValues;
      delete obj.showDots;
      delete obj.horizontal;
    }
    if (component !== 'Text') delete obj.wrap;
    if (component !== 'Button') delete obj.disabled;
    if (component !== 'TextField') delete obj.multiline;
    if (!['Stat', 'TextField', 'Checkbox', 'Select', 'Slider', 'Button', 'Progress', 'Display', 'Keypad'].includes(component ?? '')) delete obj.label;
    if (!['Card', 'KeyValue', 'Table', 'Callout', 'Stat', 'Chart', 'Tabs', 'Keypad'].includes(component ?? '')) delete obj.title;

    if (component === 'Checkbox' && obj.checked !== undefined) {
      const checked = normalizeBoolean(obj.checked);
      if (checked !== undefined) obj.checked = checked;
    }
    if (component === 'Chart') {
      if (obj.values !== undefined) obj.values = normalizeValues(parseMaybeJson(obj.values));
      if (obj.labels !== undefined) obj.labels = normalizeLabels(parseMaybeJson(obj.labels));
      if (obj.series !== undefined) obj.series = normalizeSeries(parseMaybeJson(obj.series));
      if (obj.items === undefined && obj.data !== undefined) obj.items = obj.data;
      delete obj.data;
      if (obj.items !== undefined) obj.items = normalizeItems(parseMaybeJson(obj.items));
      if (obj.height !== undefined) {
        const height = numericValue(obj.height);
        if (height !== undefined) obj.height = Math.max(40, Math.min(320, height));
        else delete obj.height;
      }
    }
    if (component === 'Tabs') {
      if (obj.items !== undefined) {
        obj.items = normalizeItems(parseMaybeJson(obj.items));
        if (Array.isArray(obj.items)) {
          obj.items = obj.items.map((item, itemIndex) => {
            if (!isPlainObject(item)) return item;
            const rawPanel = item.child ?? item.content ?? item.panel
              ?? (Array.isArray(item.children) ? item.children : undefined);
            if (rawPanel !== undefined) {
              const panel = Array.isArray(rawPanel)
                ? { id: `${obj.id}_panel_${itemIndex}`, component: 'Column', children: rawPanel }
                : rawPanel;
              if (isPlainObject(panel)) {
                const panelId = normalizeNode(panel, obj.id, itemIndex);
                if (panelId) item.child = panelId;
              } else if (typeof panel === 'string' && validId(panel)) {
                item.child = panel;
              }
            }
            delete item.content;
            delete item.panel;
            delete item.children;
            return item;
          });
        }
      }
    }
    if (component === 'Keypad') {
      if (obj.keys === undefined) obj.keys = obj.buttons ?? obj.pad;
      delete obj.buttons;
      delete obj.pad;
      if (obj.keys !== undefined) {
        let keys: unknown = parseMaybeJson(obj.keys);
        if (Array.isArray(keys)) {
          keys = keys.map(key => typeof key === 'string' ? { label: key, value: key } : key);
        }
        obj.keys = normalizeItems(keys);
      }
      if (obj.columns !== undefined) {
        const columns = numericValue(obj.columns);
        if (columns !== undefined) obj.columns = Math.max(1, Math.min(8, Math.round(columns)));
        else delete obj.columns;
      }
    }
    if (component === 'KeyValue') {
      if (obj.items === undefined) obj.items = obj.rows ?? obj.data;
      delete obj.rows;
      delete obj.data;
      if (obj.items !== undefined) obj.items = normalizeItems(obj.items);
    }
    if (component === 'Select') {
      if (obj.options === undefined) obj.options = obj.choices;
      delete obj.choices;
      if (obj.options !== undefined) obj.options = normalizeOptions(obj.options);
    }
    if (component === 'Table') {
      if (obj.columns === undefined) obj.columns = obj.headers ?? obj.header;
      if (obj.rows === undefined) obj.rows = obj.data ?? obj.items;
      delete obj.headers;
      delete obj.header;
      delete obj.data;
      delete obj.items;
      if (obj.columns !== undefined) obj.columns = normalizeColumns(obj.columns);
      if (obj.rows !== undefined) obj.rows = normalizeRows(obj.rows);
      if (Array.isArray(obj.columns) && obj.columns.length === 0 && Array.isArray(obj.rows)) {
        const first = obj.rows.find(isPlainObject);
        if (first) obj.columns = Object.keys(first).map(key => ({ key, label: key }));
      }
      if (Array.isArray(obj.columns) && Array.isArray(obj.rows) && obj.rows.every(Array.isArray)) {
        const columns = obj.columns as RawComponent[];
        obj.rows = obj.rows.map(row => Object.fromEntries(columns.map((column, columnIndex) => [column.key, row[columnIndex]])));
      }
    }

    flat.push(obj);

    if (obj.child !== undefined) {
      if (typeof obj.child === 'string') {
        if (!validId(obj.child)) delete obj.child;
      } else if (isPlainObject(obj.child)) {
        const childId = normalizeNode(obj.child, id, 0);
        if (childId) obj.child = childId;
        else delete obj.child;
      } else if (Array.isArray(obj.child) && obj.child.length > 0) {
        const first = obj.child[0];
        if (typeof first === 'string' && validId(first)) obj.child = first;
        else if (isPlainObject(first)) {
          const childId = normalizeNode(first, id, 0);
          if (childId) obj.child = childId;
          else delete obj.child;
        } else delete obj.child;
      } else {
        delete obj.child;
      }
    }

    if (obj.children !== undefined) {
      let children: unknown[] = [];
      if (Array.isArray(obj.children)) children = obj.children;
      else if (isPlainObject(obj.children)) children = Object.values(obj.children);
      else if (typeof obj.children === 'string') children = [obj.children];
      const ids: string[] = [];
      children.forEach((child, childIndex) => {
        if (typeof child === 'string') {
          if (validId(child)) ids.push(child);
        } else if (isPlainObject(child)) {
          const childId = normalizeNode(child, id, childIndex);
          if (childId) ids.push(childId);
        }
      });
      obj.children = ids;
    }

    return id;
  };

  rawList.forEach((raw, index) => normalizeNode(raw, undefined, index));

  // Drop dangling references so one missing nested node does not discard the
  // whole surface. The agent can repair it with ui_update on the next step.
  const ids = new Set(flat.map(component => component.id));
  for (const component of flat) {
    if (typeof component.child === 'string' && !ids.has(component.child)) delete component.child;
    if (Array.isArray(component.children)) {
      component.children = component.children.filter(child => typeof child === 'string' && ids.has(child));
    }
  }

  const referenced = new Set<string>();
  for (const component of flat) {
    if (typeof component.child === 'string') referenced.add(component.child);
    if (Array.isArray(component.children)) {
      for (const child of component.children) {
        if (typeof child === 'string') referenced.add(child);
      }
    }
  }
  if (!flat.some(component => component.id === 'root')) {
    const roots = flat.filter(component => !referenced.has(String(component.id)));
    if (roots.length === 1) {
      roots[0].id = 'root';
    } else if (roots.length > 1) {
      flat.unshift({ id: 'root', component: 'Column', children: roots.map(component => component.id), gap: 8 });
    }
  }
  return flat;
}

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
  if (value.length > 20) fail(errors, path, 'table has too many columns');
  value.forEach((column, index) => {
    if (!isPlainObject(column)) {
      fail(errors, `${path}/${index}`, 'column must be an object');
      return;
    }
    if (typeof column.key !== 'string' || !column.key.trim() || column.key.length > 64) {
      fail(errors, `${path}/${index}/key`, 'column key is invalid');
    }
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

function validateValues(value: unknown, path: string, errors: ErrorList): void {
  if (isBinding(value)) {
    validateBindingPath(value['@path'], `${path}/@path`, errors);
    return;
  }
  if (!Array.isArray(value)) {
    fail(errors, path, 'values must be an array of numbers or a binding');
    return;
  }
  if (value.length > MAXXUI_LIMITS.maxListItems) fail(errors, path, 'too many values');
  value.forEach((item, index) => {
    if (typeof item !== 'number' || !Number.isFinite(item)) {
      fail(errors, `${path}/${index}`, 'chart value must be a finite number');
    }
  });
}

function validateLabels(value: unknown, path: string, errors: ErrorList): void {
  if (isBinding(value)) {
    validateBindingPath(value['@path'], `${path}/@path`, errors);
    return;
  }
  if (!Array.isArray(value)) {
    fail(errors, path, 'labels must be an array of strings or a binding');
    return;
  }
  if (value.length > MAXXUI_LIMITS.maxListItems) fail(errors, path, 'too many labels');
  value.forEach((item, index) => {
    if (typeof item !== 'string' || item.length > 200) fail(errors, `${path}/${index}`, 'chart label is invalid');
  });
}

function validateSeries(value: unknown, path: string, errors: ErrorList): void {
  if (isBinding(value)) {
    validateBindingPath(value['@path'], `${path}/@path`, errors);
    return;
  }
  if (!Array.isArray(value)) {
    fail(errors, path, 'series must be an array or a binding');
    return;
  }
  if (value.length > 6) fail(errors, path, 'too many chart series');
  value.forEach((series, index) => {
    if (!isPlainObject(series)) {
      fail(errors, `${path}/${index}`, 'series must be an object');
      return;
    }
    if ('label' in series && typeof series.label !== 'string') {
      fail(errors, `${path}/${index}/label`, 'series label is invalid');
    }
    validateValues(series.values, `${path}/${index}/values`, errors);
    if ('tone' in series && (typeof series.tone !== 'string' || !TONES.has(series.tone))) {
      fail(errors, `${path}/${index}/tone`, 'series tone is invalid');
    }
  });
}

function validateProp(value: unknown, kind: PropKind, path: string, errors: ErrorList): void {
  switch (kind) {
    case 'id':
      if (!validId(value)) fail(errors, path, 'component id is invalid');
      break;
    case 'id[]':
      if (!Array.isArray(value)) {
        fail(errors, path, 'expected an array of component ids');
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
    case 'string':
      if (typeof value !== 'string' || value.length > 80) fail(errors, path, 'expected a short string');
      break;
    case 'values':
      validateValues(value, path, errors);
      break;
    case 'labels':
      validateLabels(value, path, errors);
      break;
    case 'series':
      validateSeries(value, path, errors);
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
    if (typeof raw.component !== 'string' || !raw.component.trim()) {
      fail(errors, `${at}/component`, 'component type is missing (use component or type)');
      return;
    }
    if (!COMPONENT_SPECS[raw.component]) {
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
      // Unknown properties are inert: the renderer never executes data. Ignore
      // them so one stray icon/tooltip hint does not discard a whole surface.
      if (!(key in spec.props)) continue;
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
    if (body.catalogId !== undefined && body.catalogId !== MAXXUI_CATALOG_ID) {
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
    const components = validateComponents(normalizeComponents(body.components), '/createSurface/components', errors);
    const rawData = body.dataModel ?? body.data;
    const dataModel = rawData !== undefined
      ? validateDataObject(parseMaybeJson(rawData), '/createSurface/dataModel', errors)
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
    const components = validateComponents(normalizeComponents(body.components), '/updateComponents/components', errors);
    if (errors.length) throw new UiValidationError(errors);
    return { version: MAXXUI_VERSION, updateComponents: { surfaceId, components: scrubDeep(components) } };
  }

  if (key === 'updateDataModel') {
    const surfaceId = validateSurfaceId(body.surfaceId, '/updateDataModel/surfaceId', errors);
    const rawData = body.data ?? body.dataModel;
    const hasData = rawData !== undefined;
    const hasPath = 'path' in body;
    if (hasData === hasPath) {
      fail(errors, '/updateDataModel', 'provide either data or path + value');
    }
    if (hasData) {
      const data = validateDataObject(parseMaybeJson(rawData), '/updateDataModel/data', errors);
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
    'Treat this as the user pressing a control. If it changes the surface, call ui_update with the new data/components before replying; never claim the value changed without updating it. Use the normal tool policy and report what changed.',
  ].join('\n');
}

export function summaryForSurface(surface: UiSurface): string {
  return surface.title || 'Interactive result';
}
