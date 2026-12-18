import { json } from './client'

export type StoragePolicy = {
  auto_clean: boolean
  sweep_interval_min: number
  min_free_gb: number
  max_total_gb: number
  max_age_days: number
  keep_newest: number
  keep_iq_newest: number
  purge_iq_after_hours: number
  keep_live: number
  clean_shm: boolean
  tmp_max_age_hours?: number
  prune_ephemeris_days?: number
  keep_ephemeris?: number
}

export type StorageDisk = {
  path: string
  total_gb: number
  used_gb: number
  free_gb: number
  percent: number
}

export type StorageJobEntry = {
  id: string
  dir: string
  path: string
  kind: 'job' | 'live' | 'stray'
  name: string
  mode: string
  state: string
  created_at: string
  age_hours: number
  size_bytes: number
  iq_bytes: number
  meta_bytes: number
  files: number
  has_iq: boolean
  has_truth?: boolean
  iq_purged: boolean
  protected: boolean
  artifacts: string[]
  params: { duration_s?: number | null; fs?: number | null; quick?: boolean }
}

export type StorageCategory = {
  key: string
  label: string
  path: string
  bytes: number
  entries: number
}

export type CleanupAction = {
  action: string
  id: string
  path: string
  bytes: number
  reason: string
}

export type CleanupResult = {
  dry_run: boolean
  freed_bytes: number
  actions: CleanupAction[]
  disk: StorageDisk
  free_gb_after: number
  policy: StoragePolicy
}

export type StorageReport = {
  scanned_at: string
  layout?: { version: number; root: string; tmp: string; archive: string; runs: string }
  disk: StorageDisk
  shm: StorageDisk & { orphans: { path: string; bytes: number }[] }
  categories: StorageCategory[]
  totals: {
    jobs_bytes: number
    iq_bytes: number
    meta_bytes: number
    data_out_bytes: number
    archive_bytes?: number
    tmp_bytes?: number
    logs_bytes: number
  }
  jobs: StorageJobEntry[]
  policy: StoragePolicy
  warnings: string[]
  plan?: CleanupResult
}

export async function getStorageReport(): Promise<StorageReport> {
  return json(await fetch('/api/v1/storage', { cache: 'no-store' }))
}

export async function getStoragePolicy(): Promise<StoragePolicy> {
  return json(await fetch('/api/v1/storage/policy', { cache: 'no-store' }))
}

export async function saveStoragePolicy(
  patch: Partial<StoragePolicy>,
): Promise<StoragePolicy> {
  return json(
    await fetch('/api/v1/storage/policy', {
      method: 'PUT',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(patch),
    }),
  )
}

export async function runStorageCleanup(dry_run: boolean): Promise<CleanupResult> {
  return json(
    await fetch('/api/v1/storage/cleanup', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ dry_run }),
    }),
  )
}

export async function deleteStorageJob(
  id: string,
): Promise<{ id: string; removed: boolean; freed_bytes: number }> {
  return json(await fetch(`/api/v1/storage/jobs/${encodeURIComponent(id)}`, { method: 'DELETE' }))
}

export async function purgeStorageIq(
  id: string,
): Promise<{ id: string; freed_bytes: number; entry: StorageJobEntry | null }> {
  return json(
    await fetch(`/api/v1/storage/jobs/${encodeURIComponent(id)}/iq`, { method: 'POST' }),
  )
}
