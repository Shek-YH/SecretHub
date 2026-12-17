import { invoke as tauriInvoke } from '@tauri-apps/api/core';
import type { EffectiveModels } from '../providers';

/** Dispatched on window whenever a backend call fails because the vault auto-locked. */
export const AUTO_LOCK_EVENT = 'secrethub:auto-locked';

export function isAutoLockError(error: unknown): boolean {
  return String(error).includes('auto-locked');
}

async function invoke<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await tauriInvoke<T>(command, args);
  } catch (error) {
    if (isAutoLockError(error)) window.dispatchEvent(new Event(AUTO_LOCK_EVENT));
    throw error;
  }
}

export type BackendSecret = { id: string; name: string; provider_id: string; env_key: string; description: string; tags: string[]; status: string; value_type: string; category: string; scope: string; favorite: boolean; archived: boolean; model_id: string; model_env_key: string; endpoint_url: string; endpoint_env_key: string; models_synced_at: number; models_sync_status: string; created_at: number; updated_at: number; validated_at: number; subtitle?: string; dev_use?: boolean; ai_values?: boolean };
/** Create/update payloads of typed items. `fields` carries only what the user typed; secrets are never read back. */
export type ItemCreateRequest = { itemType: string; name: string; fields: Record<string, string>; tags: string[]; favorite: boolean; devUse?: boolean; envKey?: string };
export type ItemUpdateRequest = { name: string; fields: Record<string, string>; clear: string[]; tags: string[]; favorite: boolean; devUse?: boolean; envKey?: string };
/** Config groups: `value` is set for plain variables only; secret values never reach the web view. */
export type GroupPublic = { variables: Array<{ name: string; secret: boolean; value?: string; description?: string }>; hasNotes: boolean; aiValues: boolean };
export type GroupCreateRequest = { name: string; category: string; variables: Array<{ name: string; value: string; secret: boolean; description?: string }>; notes: string; tags: string[]; favorite: boolean; aiValues: boolean };
/** `variables` is the full target list; a secret variable without `value` keeps its stored value (looked up under `from`). */
export type GroupUpdateRequest = { name: string; category: string; variables: Array<{ name: string; secret: boolean; value?: string; from?: string; description?: string }>; notes?: string; tags: string[]; favorite: boolean; aiValues: boolean };
export type ExportSelection = { secretId: string; variables?: string[] };
export type ExportRow = { key: string; secretId: string; sourceName: string; secret: boolean; display: string; status: 'new' | 'overwrite' | 'conflict' };
export type ExportRequestV2 = { directory: string; selections: ExportSelection[]; skipKeys: string[] };
export type ExportOutcomeV2 = { written: string[]; skipped: string[] };
/** Variable subsets of config groups by secret id; a group without an entry means every variable. */
export type ProfileVariables = Record<string, string[]>;
export type BackendProfile = { id: string; name: string; description: string; secret_ids: string[]; variables?: ProfileVariables };
/** Value-free review of a local import scan: names, flags and choices only. */
export type ImportDedupe = { state: 'new' | 'same' | 'differs'; options: string[]; default: string; added: string[]; changed: string[]; missing: string[] };
export type ImportReviewVar = { name: string; secret: boolean; values: number; pick: number; conflict: boolean; apiKeyItem?: string };
export type ImportReviewItem = { id: string; kind: 'group' | 'api_key' | 'login' | 'bank_card' | 'note'; source: string; name: string; variables: ImportReviewVar[]; hasNotes: boolean; dedupe: ImportDedupe; splitFrom?: string; provider?: string; fields?: string[] };
export type ImportReview = { sessionId: string; requestId?: string; items: ImportReviewItem[]; skipped: Array<{ name: string; reason: string }> };
export type ImportItemDecision = { id: string; include: boolean; action?: string; split?: boolean; picks?: Record<string, number>; secrets?: Record<string, boolean> };
export type ImportApplyOutcome = { added: string[]; updated: string[]; skipped: string[]; apiKeyIds: string[] };
export type PendingImportRequest = { requestId: string; paths: string[]; createdAt: string };
export type ImportPreviewRow = { label: string; generic: boolean; keys: string[] };
export type ImportOutcome = { ids: string[]; apiKeyIds: string[] };
export type BackendSettings = { locale: string; theme: string; auto_lock_minutes: number; clipboard_timeout_seconds: number; require_auth_before_export: boolean; require_auth_before_reveal: boolean };
export type VaultStatus = { initialized: boolean; unlocked: boolean };
export type PendingPlan = { request_id: string; kind: string; project_path: string; secret_ids: string[]; version?: number; bindings?: unknown[]; created_at: string };
export type PlanPreviewEntry = { key: string; secretName?: string; kind: 'api_key' | 'base_url' | 'model' | 'group_var' | 'v1'; display: string; capability?: string; conflict: boolean; warnings: string[] };
export type PlanPreview = { requestId: string; projectPath: string; version: number; entries: PlanPreviewEntry[]; errors: Array<{ code: string; message: string }> };
export type CapabilitySuggestion = { modelId: string; capabilities: string[]; evidenceUrl?: string; current?: { capabilities: string[]; source: string } };
export type CapabilitySuggestionBatch = { requestId: string; providerId: string; createdAt: string; suggestions: CapabilitySuggestion[] };
export type BackendAuditEvent = { id: string; operation: string; secret_id?: string | null; result: string; created_at: number };
export type BackendValidationResult = { id: string; status: string; models_sync_status: string };
export type BackendModel = { model_id: string; display_name: string; input: string[]; output: string[]; capabilities: string[]; capability_source: string; synced_at: number };
export type CapabilityModelRow = { capability: string; model_id: string; env_key: string };
export type PendingSyncRequest = { requestId: string; secretCount: number | null; createdAt: string };
export type PendingOrganizeRequest = { requestId: string; itemCount: number; createdAt: string };
export type AiImportNotice = { batchId: string; createdAt: number; createdGroups: number; addedVars: number; savedSeparately: number; otherItems: number; secretIds?: string[] };
export type AiImportUndo = { removedItems: number; removedVariables: number };
export type CaptureStatus = { state: 'idle' | 'waiting' | 'captured' | 'timeout' | 'cancelled'; providerId: string | null; remainingSeconds: number; secretId: string | null; validation: string | null };
export type CaptureRequest = { requestId: string; providerId: string; providerName: string; createdAt: string };
export type InputField = { key: string; label: string; type: 'text' | 'password' | 'select'; value: string; options: string[]; required: boolean; role?: 'api_key' | 'base_url' | 'model' };
export type InputRequest = { requestId: string; createdAt: string; title: string; hint: string; itemType: 'login' | 'api_key' | 'env_group'; name: string; providerId?: string; providerName?: string; fields: InputField[]; verify: { type: 'none' | 'login' | 'llm'; host?: string; auth?: 'bearer' | 'x-api-key' } };
export type InputError = { code: string; httpStatus?: number; field?: string };
export type InputSaved = { itemId: string; itemType: string };
export type MediaAsset = { id: string; kind: string; filename: string; stored_path: string; sha256: string; size_bytes: number; mime: string; width: number | null; height: number | null; duration_ms: number | null; description: string; tags: string[]; source: string; created_at: number };
export type MediaListing = { assets: MediaAsset[]; count: number; usage_bytes: number; ffprobe: boolean };
export type MediaImportItem = { path: string; ok: boolean; id: string | null; duplicate: boolean; error: string | null };
export type MediaRequest = { requestId: string; path: string; filename: string; sizeBytes: number | null; problem: string | null; description: string; tags: string[]; createdAt: string };
export type BackendModelSync = { id: string; status: string; count: number };
export type ProjectEnvEntry = {
  original_key: string; key: string; value: string;
  source: 'managed' | 'manual' | 'existing' | 'ambiguous';
  secret_id?: string | null;
  candidates?: { id: string; name: string }[];
};

export type CatalogLastCheck = { at: number; result: 'updated' | 'up_to_date' | 'failed'; code?: string | null; detail: string };
export type CatalogStatus = { serial: number; publishedAt: string; source: 'bundled' | 'remote'; urlConfigured: boolean; autoUpdate: boolean; lastCheck?: CatalogLastCheck | null };
export type ConnectItem = { id: string; status: 'connected' | 'skipped' | 'failed'; detail: string };
export type ConnectStatus = { connectedVersion: string | null; appVersion: string; sidecarFound: boolean };
export type UpdateStatus = { readyVersion: string | null; currentVersion: string };
export type UpdateCheckResult = { result: 'up_to_date' | 'ready' | 'busy' | 'failed'; version: string | null; detail: string };
export type CatalogCheckResult = { result: 'updated' | 'up_to_date' | 'not_configured' | 'failed'; detail: string; status: CatalogStatus };

export function isTauriRuntime() { return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window; }

export const backend = {
  status: () => invoke<VaultStatus>('vault_status'),
  setupMaster: (password: string) => invoke<void>('setup_master', { password }),
  unlock: (password: string) => invoke<void>('unlock', { password }),
  lock: () => invoke<void>('lock'),
  touch: () => invoke<void>('vault_touch'),
  list: (query?: string) => invoke<BackendSecret[]>('secret_list', { query }),
  create: (request: { name: string; provider_id: string; env_key: string; description: string; tags: string[]; value: string; value_type: string; category: string; scope: string; favorite: boolean; archived: boolean; model_id: string; model_env_key: string; endpoint_url: string; endpoint_env_key: string }) => invoke<string>('secret_create', { request }),
  update: (id: string, request: { name: string; provider_id: string; env_key: string; description: string; tags: string[]; value: string; value_type: string; category: string; scope: string; favorite: boolean; archived: boolean; model_id: string; model_env_key: string; endpoint_url: string; endpoint_env_key: string }) => invoke<void>('secret_update', { id, request }),
  remove: (id: string) => invoke<boolean>('secret_delete', { id }),
  itemCreate: (request: ItemCreateRequest) => invoke<string>('item_create', { request }),
  itemUpdate: (id: string, request: ItemUpdateRequest) => invoke<void>('item_update', { id, request }),
  itemPublicFields: (id: string) => invoke<Record<string, string>>('item_public_fields', { id }),
  itemSecretFields: (id: string) => invoke<string[]>('item_secret_fields', { id }),
  itemFieldReveal: (id: string, field: string) => invoke<void>('item_field_reveal', { id, field }),
  itemFieldCopy: (id: string, field: string) => invoke<void>('item_field_copy', { id, field }),
  itemNoteBody: (id: string) => invoke<string>('item_note_body', { id }),
  groupCreate: (request: GroupCreateRequest) => invoke<string>('group_create', { request }),
  groupUpdate: (id: string, request: GroupUpdateRequest) => invoke<void>('group_update', { id, request }),
  groupPublic: (id: string) => invoke<GroupPublic>('group_public', { id }),
  groupVarReveal: (id: string, name: string) => invoke<void>('group_var_reveal', { id, name }),
  groupVarCopy: (id: string, name: string) => invoke<void>('group_var_copy', { id, name }),
  groupNotes: (id: string) => invoke<string>('group_notes', { id }),
  groupChooseKeyPath: (suggested: string) => invoke<string | null>('group_choose_key_path', { suggested }),
  groupExportKeyFile: (id: string, name: string, path: string) => invoke<void>('group_export_key_file', { id, name, path }),
  changePassword: (current: string, newPassword: string) => invoke<void>('vault_change_password', { current, newPassword }),
  importPreview: (request: { format: 'env' | 'json'; contents: string; confirmed: false }) => invoke<ImportPreviewRow[]>('secret_import_preview', { request }),
  importSecrets: (request: { format: 'env' | 'json'; contents: string; confirmed: true }) => invoke<ImportOutcome>('secret_import', { request }),
  chooseImportFile: () => invoke<string | null>('choose_import_file'),
  importScan: (paths: string[], requestId?: string) => invoke<ImportReview>('import_scan', { paths, requestId }),
  importApply: (sessionId: string, decisions: { items: ImportItemDecision[] }) => invoke<ImportApplyOutcome>('import_apply', { sessionId, decisions }),
  importScanText: (text: string) => invoke<ImportReview>('import_scan_text', { text }),
  importChooseFiles: () => invoke<string[] | null>('import_choose_files'),
  importSaveBankTemplate: () => invoke<string | null>('import_save_bank_template'),
  importCancel: (sessionId: string) => invoke<void>('import_cancel', { sessionId }),
  pendingImportRequests: () => invoke<PendingImportRequest[]>('mcp_pending_import_requests'),
  importDecline: (requestId: string) => invoke<void>('mcp_import_decline', { requestId }),
  importFilePreview: (path: string) => invoke<ImportPreviewRow[]>('secret_import_file_preview', { path }),
  importFile: (path: string) => invoke<ImportOutcome>('secret_import_file', { path }),
  copy: (id: string) => invoke<void>('secret_copy', { id }),
  copyAll: (id: string) => invoke<void>('secret_copy_all', { id }),
  reveal: (id: string) => invoke<void>('secret_reveal', { id }),
  validate: (id: string) => invoke<string>('secret_validate', { id }),
  validateMany: (onlyStale = false) => invoke<BackendValidationResult[]>('secret_validate_many', { onlyStale }),
  syncModels: (id: string) => invoke<BackendModelSync>('secret_sync_models', { id }),
  models: (id: string) => invoke<BackendModel[]>('secret_models', { id }),
  capabilityModels: (id: string) => invoke<CapabilityModelRow[]>('secret_capability_models', { id }),
  setCapabilityModels: (id: string, rows: CapabilityModelRow[]) => invoke<void>('secret_set_capability_models', { id, rows }),
  openExternalUrl: (url: string) => invoke<void>('open_external_url', { url }),
  preview: (request: { directory: string; secret_ids: string[]; write_example: boolean; replace_existing: boolean; ensure_gitignore: boolean }) => invoke<string>('export_preview', { request }),
  export: (request: { directory: string; secret_ids: string[]; write_example: boolean; replace_existing: boolean; ensure_gitignore: boolean }) => invoke<void>('export_env', { request }),
  conflicts: (request: { directory: string; secret_ids: string[]; write_example: boolean; replace_existing: boolean; ensure_gitignore: boolean }) => invoke<string[]>('export_conflicts', { request }),
  chooseFolder: () => invoke<string | null>('choose_project_directory'),
  exportPreviewV2: (request: ExportRequestV2) => invoke<{ rows: ExportRow[]; revision: string }>('export_preview_v2', { request }),
  exportApplyV2: (request: ExportRequestV2, revision: string) => invoke<ExportOutcomeV2>('export_apply_v2', { request, revision }),
  profiles: () => invoke<BackendProfile[]>('profile_list'),
  saveProfile: (profile: { id: string; name: string; description: string; secret_ids: string[]; variables?: ProfileVariables }) => invoke<void>('profile_save', { request: profile }),
  deleteProfile: (id: string) => invoke<boolean>('profile_delete', { id }),
  projects: () => invoke<Array<{ id: string; path: string; display_name: string; last_used_at: number }>>('project_list'),
  recordProject: (path: string, display_name: string) => invoke<{ id: string; path: string; display_name: string; last_used_at: number }>('project_record', { path, display_name }),
  openProjectDirectory: (path: string) => invoke<void>('open_project_directory', { path }),
  projectEnvPreview: (path: string) => invoke<{ revision: string; entries: ProjectEnvEntry[] }>('project_env_preview', { path }),
  projectEnvSave: (request: { directory: string; revision: string; entries: ProjectEnvEntry[] }) => invoke<void>('project_env_save', { request }),
  tagList: () => invoke<string[]>('tag_list'),
  tagCreate: (name: string) => invoke<string>('tag_create', { name }),
  tagDelete: (name: string) => invoke<boolean>('tag_delete', { name }),
  catalogEffective: () => invoke<EffectiveModels>('catalog_effective'),
  catalogStatus: () => invoke<CatalogStatus>('catalog_status'),
  catalogSetAutoUpdate: (enabled: boolean) => invoke<CatalogStatus>('catalog_set_auto_update', { enabled }),
  catalogCheckNow: () => invoke<CatalogCheckResult>('catalog_check_now'),
  aiConnect: () => invoke<ConnectItem[]>('ai_connect'),
  aiConnectStatus: () => invoke<ConnectStatus>('ai_connect_status'),
  updateStatus: () => invoke<UpdateStatus>('update_status'),
  updateCheckNow: () => invoke<UpdateCheckResult>('update_check_now'),
  updateInstall: () => invoke<void>('update_install'),
  audit: () => invoke<BackendAuditEvent[]>('audit_list'),
  backup: (directory: string) => invoke<string>('backup_export', { directory }),
  chooseBackupFile: () => invoke<string | null>('choose_backup_file'),
  restoreBackup: (path: string, password: string) => invoke<void>('backup_restore', { path, password }),
  settingsGet: () => invoke<BackendSettings>('settings_get'),
  settingsUpdate: (settings: BackendSettings) => invoke<void>('settings_update', { settings }),
  pendingPlans: () => invoke<PendingPlan[]>('mcp_pending_plans'),
  planPreview: (request_id: string) => invoke<PlanPreview>('mcp_plan_preview', { requestId: request_id }),
  pendingCapabilitySuggestions: () => invoke<CapabilitySuggestionBatch[]>('mcp_pending_capability_suggestions'),
  resolveCapabilitySuggestions: (request_id: string, accepted_model_ids: string[]) => invoke<void>('mcp_resolve_capability_suggestions', { requestId: request_id, acceptedModelIds: accepted_model_ids }),
  pendingSyncRequests: () => invoke<PendingSyncRequest[]>('mcp_pending_sync_requests'),
  pendingOrganizeRequests: () => invoke<PendingOrganizeRequest[]>('mcp_pending_organize_requests'),
  aiImportNotices: () => invoke<AiImportNotice[]>('ai_import_notices'),
  aiImportDismiss: (batchId: string) => invoke<void>('ai_import_dismiss', { batchId }),
  aiImportUndo: (batchId: string) => invoke<AiImportUndo>('ai_import_undo', { batchId }),
  captureStart: (providerId: string) => invoke<CaptureStatus>('key_capture_start', { providerId }),
  captureCancel: () => invoke<CaptureStatus>('key_capture_cancel'),
  captureStatus: () => invoke<CaptureStatus>('key_capture_status'),
  pendingCaptureRequests: () => invoke<CaptureRequest[]>('mcp_pending_capture_requests'),
  captureDecision: (requestId: string, accept: boolean) => invoke<CaptureStatus>('mcp_capture_decision', { requestId, accept }),
  pendingInputRequests: () => invoke<InputRequest[]>('mcp_pending_input_requests'),
  inputFetchModels: (requestId: string, values: Record<string, string>) => invoke<string[]>('mcp_input_fetch_models', { requestId, values }),
  inputSubmit: (requestId: string, values: Record<string, string>) => invoke<InputSaved>('mcp_input_submit', { requestId, values }),
  inputCancel: (requestId: string) => invoke<void>('mcp_input_cancel', { requestId }),
  focusMainWindow: () => invoke<void>('focus_main_window'),
  mediaList: () => invoke<MediaListing>('media_list'),
  mediaChooseFiles: () => invoke<string[] | null>('media_choose_files'),
  mediaImport: (paths: string[]) => invoke<MediaImportItem[]>('media_import', { paths }),
  mediaCreateText: (name: string, content: string, description: string, tags: string[]) => invoke<MediaAsset>('media_create_text', { name, content, description, tags }),
  mediaUpdate: (id: string, description: string, tags: string[]) => invoke<boolean>('media_update', { id, description, tags }),
  mediaDelete: (id: string) => invoke<boolean>('media_delete', { id }),
  mediaCopyPath: (id: string) => invoke<void>('media_copy_path', { id }),
  mediaReveal: (id: string) => invoke<void>('media_reveal', { id }),
  mediaThumbnail: (id: string) => invoke<string | null>('media_thumbnail', { id }),
  pendingMediaRequests: () => invoke<MediaRequest[]>('mcp_pending_media_requests'),
  mediaDecision: (requestId: string, accept: boolean) => invoke<void>('mcp_media_decision', { requestId, accept }),
  confirmPlan: (request_id: string, confirmed: boolean, skip_keys?: string[]) => invoke<void>('mcp_confirm_plan', { requestId: request_id, confirmed, skipKeys: skip_keys }),
};
