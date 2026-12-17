import { readFileSync } from 'node:fs';
import { DatabaseSync } from 'node:sqlite';
import { aiVisibleCondition } from './visibility.js';
import { bundledProvidersJson } from './providers-data.js';

export type CatalogSecret = {
  id: string;
  name: string;
  provider: string;
  envKey: string;
  status: string;
  tags: string[];
  hasValue: boolean;
  valueType?: string;
  category?: string;
  scope?: string;
  favorite?: boolean;
  archived?: boolean;
  modelId?: string;
  modelEnvKey?: string;
  endpointUrl?: string;
  endpointEnvKey?: string;
  /** Config groups only. `value` is present for plain variables of groups that allow AI values. */
  variables?: GroupVariable[];
  aiValues?: boolean;
};

export type GroupVariable = { name: string; secret: boolean; value?: string; description?: string };
export type GroupVariablePage = { found: boolean; id: string; total: number; count: number; offset: number; items: GroupVariable[]; hasMore: boolean; nextOffset?: number };

/** `variables` lists the variable subset of config groups in the profile; a group without an entry means every variable. */
export type CatalogProfile = { id: string; name: string; description: string; secretIds: string[]; variables?: Record<string, string[]> };
export type CatalogProject = { id: string; path: string; displayName: string; lastUsedAt: number };
export type CatalogSeed = { secrets: CatalogSecret[]; profiles: CatalogProfile[]; projects: CatalogProject[] };

export type CatalogStore = {
  list(input: { query?: string; limit: number; offset: number }): { total: number; count: number; offset: number; items: CatalogSecret[]; hasMore: boolean; nextOffset?: number };
  get(id: string): CatalogSecret | undefined;
  groupVariables(id: string, input: { limit: number; offset: number }): GroupVariablePage;
  availableEnvKeys(keys: string[]): string[];
  profiles(): CatalogProfile[];
  profile(id: string): CatalogProfile | undefined;
  projects(): CatalogProject[];
};

function copyProfile(profile: CatalogProfile): CatalogProfile {
  const { variables, ...rest } = profile;
  return { ...rest, secretIds: [...profile.secretIds], ...(variables ? { variables: Object.fromEntries(Object.entries(variables).map(([id, names]) => [id, [...names]])) } : {}) };
}

export function createCatalogStore(seed: CatalogSeed): CatalogStore {
  const secrets = seed.secrets.map((secret) => ({ ...secret, tags: [...secret.tags], valueType: secret.valueType ?? 'api_key', category: secret.category ?? 'other', scope: secret.scope ?? 'global', favorite: secret.favorite ?? false, archived: secret.archived ?? false, modelId: secret.modelId ?? '', modelEnvKey: secret.modelEnvKey ?? '', endpointUrl: secret.endpointUrl ?? '', endpointEnvKey: secret.endpointEnvKey ?? '' }));
  return {
    list({ query, limit, offset }) {
      const normalized = query?.trim().toLowerCase();
      const filtered = normalized ? secrets.filter((secret) => `${secret.name} ${secret.provider} ${secret.envKey} ${secret.tags.join(' ')}`.toLowerCase().includes(normalized)) : secrets;
      const items = filtered.slice(offset, offset + limit);
      const hasMore = offset + items.length < filtered.length;
      return { total: filtered.length, count: items.length, offset, items, hasMore, ...(hasMore ? { nextOffset: offset + items.length } : {}) };
    },
    get(id) { return secrets.find((secret) => secret.id === id); },
    groupVariables(id, { limit, offset }) {
      const group = secrets.find((secret) => secret.id === id && secret.valueType === 'env_group');
      const all = group?.variables ?? [];
      const items = all.slice(offset, offset + limit).map((item) => {
        const { value, ...metadata } = item;
        return group?.aiValues && !item.secret ? { ...metadata, ...(value !== undefined ? { value } : {}) } : metadata;
      });
      const hasMore = offset + items.length < all.length;
      return { found: Boolean(group), id, total: group ? all.length : 0, count: items.length, offset, items, hasMore, ...(hasMore ? { nextOffset: offset + items.length } : {}) };
    },
    availableEnvKeys(keys) { const requested = new Set(keys); return [...new Set(secrets.filter((secret) => requested.has(secret.envKey)).map((secret) => secret.envKey))]; },
    profiles() { return seed.profiles.map(copyProfile); },
    profile(id) { const profile = seed.profiles.find((item) => item.id === id); return profile ? copyProfile(profile) : undefined; },
    projects() { return seed.projects.map((project) => ({ ...project })); },
  };
}

// Re-reads the vault on every call so edits made in SecretHub Desktop are visible
// without restarting the MCP server.
export function openCatalogStore(path: string): CatalogStore {
  const current = () => createCatalogStore(readCatalogSeed(path));
  return {
    list: (input) => current().list(input),
    get: (id) => readCatalogSecret(path, id),
    groupVariables: (id, input) => readGroupVariables(path, id, input),
    availableEnvKeys: (keys) => readAvailableEnvKeys(path, keys),
    profiles: () => current().profiles(),
    profile: (id) => current().profile(id),
    projects: () => current().projects(),
  };
}

function readGroupVariables(path: string, id: string, { limit, offset }: { limit: number; offset: number }): GroupVariablePage {
  const empty = (): GroupVariablePage => ({ found: false, id, total: 0, count: 0, offset, items: [], hasMore: false });
  let db: DatabaseSync;
  try { db = new DatabaseSync(path, { readOnly: true }); } catch { return empty(); }
  try {
    const allow = hasColumn(db, 'secrets', 'ai_values') ? 's.ai_values = 1' : '0';
    const group = db.prepare(`SELECT ${allow} AS allowed FROM secrets s WHERE s.id = ? AND s.value_type = 'env_group' AND ${aiVisibleCondition(db)}`).get(id) as Record<string, unknown> | undefined;
    if (!group) return empty();
    if (!hasColumn(db, 'group_variables', 'secret_id')) return { found: true, id, total: 0, count: 0, offset, items: [], hasMore: false };
    const description = hasColumn(db, 'group_variables', 'description') ? 'description' : "''";
    const total = Number((db.prepare('SELECT COUNT(*) AS total FROM group_variables WHERE secret_id = ?').get(id) as Record<string, unknown>).total);
    const rows = db.prepare(`SELECT v.name, v.secret, ${description} AS description,
      CASE WHEN (${allow}) AND v.secret = 0 THEN v.plain_value END AS plain_value
      FROM group_variables v JOIN secrets s ON s.id = v.secret_id
      WHERE v.secret_id = ? AND s.value_type = 'env_group' AND ${aiVisibleCondition(db)}
      ORDER BY v.position LIMIT ? OFFSET ?`).all(id, limit, offset) as Array<Record<string, unknown>>;
    const allowed = group.allowed === 1;
    const items = rows.map((row) => {
      const secret = row.secret !== 0;
      const detail = typeof row.description === 'string' ? row.description.trim() : '';
      return { name: String(row.name), secret, ...(detail ? { description: detail } : {}), ...(!secret && allowed ? { value: String(row.plain_value ?? '') } : {}) };
    });
    const hasMore = offset + items.length < total;
    return { found: true, id, total, count: items.length, offset, items, hasMore, ...(hasMore ? { nextOffset: offset + items.length } : {}) };
  } finally { db.close(); }
}

function readCatalogSecret(path: string, id: string): CatalogSecret | undefined {
  let db: DatabaseSync;
  try { db = new DatabaseSync(path, { readOnly: true }); } catch { return undefined; }
  try {
    const row = db.prepare(`SELECT s.id, s.name, s.provider_id, s.env_key, s.status, s.tags_json, s.value_type, s.category, s.scope, s.favorite, s.archived, s.model_id, s.model_env_key, s.endpoint_url, s.endpoint_env_key, EXISTS(SELECT 1 FROM secret_payloads p WHERE p.secret_id = s.id) AS has_value FROM secrets s WHERE s.id = ? AND ${aiVisibleCondition(db)}`).get(id) as Record<string, unknown> | undefined;
    if (!row) return undefined;
    const secret = catalogSecretFromRow(row);
    attachGroupVariables(db, [secret]);
    return secret;
  } finally { db.close(); }
}

function readAvailableEnvKeys(path: string, keys: string[]): string[] {
  const uniqueKeys = [...new Set(keys)];
  if (uniqueKeys.length === 0) return [];
  let db: DatabaseSync;
  try { db = new DatabaseSync(path, { readOnly: true }); } catch { return []; }
  try {
    const placeholders = uniqueKeys.map(() => '?').join(', ');
    const rows = db.prepare(`SELECT DISTINCT s.env_key FROM secrets s WHERE s.env_key IN (${placeholders}) AND ${aiVisibleCondition(db)}`).all(...uniqueKeys) as Array<Record<string, unknown>>;
    return rows.map((row) => String(row.env_key));
  } finally { db.close(); }
}

function readCatalogSeed(path: string): CatalogSeed {
  let db: DatabaseSync;
  try { db = new DatabaseSync(path, { readOnly: true }); } catch { return { secrets: [], profiles: [], projects: [] }; }
  try {
    const secrets = (db.prepare(`SELECT s.id, s.name, s.provider_id, s.env_key, s.status, s.tags_json, s.value_type, s.category, s.scope, s.favorite, s.archived, s.model_id, s.model_env_key, s.endpoint_url, s.endpoint_env_key, EXISTS(SELECT 1 FROM secret_payloads p WHERE p.secret_id = s.id) AS has_value FROM secrets s WHERE ${aiVisibleCondition(db)} ORDER BY s.updated_at DESC`).all() as Array<Record<string, unknown>>).map(catalogSecretFromRow);
    // Profiles keep their own list, but ids the AI may not see are dropped from it.
    const visible = new Set(secrets.map((secret) => secret.id));
    attachGroupVariables(db, secrets);
    const subsets = hasColumn(db, 'profile_secrets', 'variables_json');
    const profiles = (db.prepare('SELECT id, name, description FROM profiles ORDER BY updated_at DESC').all() as Array<Record<string, unknown>>).map((row) => {
      const members = (db.prepare(`SELECT secret_id${subsets ? ', variables_json' : ''} FROM profile_secrets WHERE profile_id = ? ORDER BY position`).all(String(row.id)) as Array<Record<string, unknown>>).filter((item) => visible.has(String(item.secret_id)));
      const variables: Record<string, string[]> = {};
      for (const item of members) {
        const names = subsets ? parseTags(item.variables_json) : [];
        if (names.length > 0) variables[String(item.secret_id)] = names;
      }
      return { id: String(row.id), name: String(row.name), description: String(row.description), secretIds: members.map((item) => String(item.secret_id)), ...(Object.keys(variables).length > 0 ? { variables } : {}) };
    });
    const projects = (db.prepare('SELECT id, path, display_name, last_used_at FROM projects ORDER BY last_used_at DESC').all() as Array<Record<string, unknown>>).map((row) => ({ id: String(row.id), path: String(row.path), displayName: String(row.display_name), lastUsedAt: Number(row.last_used_at) }));
    return { secrets, profiles, projects };
  } finally { db.close(); }
}

type ProviderDefinition = { id: string; envKeys: string[]; aliases?: string[] };

// Shared with the desktop UI and Rust crates; resolves from both src/ and dist/.
const providerDefinitions: ProviderDefinition[] = JSON.parse(bundledProvidersJson());

export function recommendForStack(stack: string[], store: CatalogStore) {
  const normalized = stack.map((value) => value.toLowerCase());
  const recommended: string[] = [];
  const add = (...keys: string[]) => keys.forEach((key) => { if (!recommended.includes(key)) recommended.push(key); });
  for (const provider of providerDefinitions) {
    const keywords = [provider.id, ...(provider.aliases ?? [])];
    if (normalized.some((value) => keywords.some((keyword) => value.includes(keyword)))) add(...provider.envKeys);
  }
  const availableKeys = new Set(store.availableEnvKeys(recommended));
  const available = recommended.filter((key) => availableKeys.has(key));
  return { recommended, available, missing: recommended.filter((key) => !available.includes(key)) };
}

// Config groups list their variables; secret variables never carry a value, plain ones only when
// the group allows AI to read values. A vault from an older build has neither table nor column.
function attachGroupVariables(db: DatabaseSync, secrets: CatalogSecret[]) {
  const groups = secrets.filter((secret) => secret.valueType === 'env_group');
  if (groups.length === 0) return;
  if (!hasColumn(db, 'group_variables', 'secret_id')) {
    for (const group of groups) {
      group.aiValues = false;
      group.variables = [];
    }
    return;
  }
  const allowed = hasColumn(db, 'secrets', 'ai_values') ? 's.ai_values = 1' : '0';
  const descriptionColumn = hasColumn(db, 'group_variables', 'description') ? 'v.description' : "''";
  const query = db.prepare(`
    SELECT ${allowed} AS allowed, v.name, v.secret, ${descriptionColumn} AS description,
      CASE WHEN (${allowed}) AND v.secret = 0 THEN v.plain_value END AS plain_value
    FROM secrets s LEFT JOIN group_variables v ON v.secret_id = s.id
    WHERE s.id = ? AND s.value_type = 'env_group' ORDER BY v.position`);
  for (const group of groups) {
    const rows = query.all(group.id) as Array<Record<string, unknown>>;
    const allow = rows[0]?.allowed === 1;
    group.aiValues = allow;
    group.variables = rows.filter((row) => row.name != null).map((row) => {
      const secret = row.secret !== 0;
      const description = typeof row.description === 'string' ? row.description.trim() : '';
      return { name: String(row.name), secret, ...(description ? { description } : {}), ...(!secret && allow ? { value: String(row.plain_value) } : {}) };
    });
  }
}

function hasColumn(db: DatabaseSync, table: string, column: string): boolean {
  try { return (db.prepare(`PRAGMA table_info(${table})`).all() as Array<Record<string, unknown>>).some((row) => row.name === column); } catch { return false; }
}

function parseTags(value: unknown): string[] { try { const parsed = JSON.parse(String(value)); return Array.isArray(parsed) ? parsed.map(String) : []; } catch { return []; } }

function catalogSecretFromRow(row: Record<string, unknown>): CatalogSecret {
  return { id: String(row.id), name: String(row.name), provider: String(row.provider_id), envKey: String(row.env_key), status: String(row.status), tags: parseTags(row.tags_json), hasValue: Number(row.has_value) === 1, valueType: String(row.value_type), category: String(row.category), scope: String(row.scope), favorite: Number(row.favorite) === 1, archived: Number(row.archived) === 1, modelId: String(row.model_id), modelEnvKey: String(row.model_env_key), endpointUrl: String(row.endpoint_url), endpointEnvKey: String(row.endpoint_env_key) };
}
