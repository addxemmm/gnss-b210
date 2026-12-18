import { json } from './client'
import type { SignalProfile } from './quick'

export type Job = {
  id: string
  name: string
  state: 'queued' | 'running' | 'finished' | 'failed' | 'stopped'
  created_at: string
  started_at?: string | null
  ended_at?: string | null
  exit_code?: number | null
  error?: string | null
  params: Record<string, unknown>
  artifacts: string[]
  progress: number
  disk_bytes?: number
}

export async function getJobs(): Promise<Job[]> {
  const r = await json<{ items: Job[] }>(await fetch('/api/v1/jobs'))
  return r.items
}

export async function getJob(id: string): Promise<Job> {
  return json(await fetch(`/api/v1/jobs/${id}`))
}

export async function createJob(params: Record<string, unknown>): Promise<Job> {
  return json(
    await fetch('/api/v1/jobs', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(params),
    }),
  )
}

export async function startJob(id: string): Promise<Job> {
  return json(await fetch(`/api/v1/jobs/${id}/start`, { method: 'POST' }))
}

export async function stopJob(id: string): Promise<Job> {
  return json(await fetch(`/api/v1/jobs/${id}/stop`, { method: 'POST' }))
}

export async function getJobLogs(id: string, tail = 300): Promise<string> {
  const r = await json<{ log: string }>(await fetch(`/api/v1/jobs/${id}/logs?tail=${tail}`))
  return r.log
}

/** Fetch a text artifact (manifest.json / truth.csv) for inline preview. */
export async function getJobArtifact(id: string, name: string, maxBytes = 240_000): Promise<string> {
  const res = await fetch(`/api/v1/jobs/${id}/artifacts/${encodeURIComponent(name)}`, {
    cache: 'no-store',
  })
  if (!res.ok) throw new Error(`读取 ${name} 失败：HTTP ${res.status}`)
  const text = await res.text()
  return text.length > maxBytes ? text.slice(0, maxBytes) : text
}

export async function deleteJob(id: string): Promise<{ id: string; freed_bytes: number }> {
  return json(await fetch(`/api/v1/jobs/${id}`, { method: 'DELETE' }))
}

export async function renameJob(id: string, name: string): Promise<Job> {
  return json(
    await fetch(`/api/v1/jobs/${id}`, {
      method: 'PATCH',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ name }),
    }),
  )
}

export async function editJob(
  id: string,
  patch: { name?: string; params?: Record<string, unknown> },
): Promise<Job> {
  return json(
    await fetch(`/api/v1/jobs/${id}`, {
      method: 'PATCH',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(patch),
    }),
  )
}

export type BulkDeleteResult = {
  deleted: number
  ids: string[]
  freed_bytes: number
  failures: Array<{ id: string; error: string }>
}

export async function bulkDeleteJobs(body: {
  ids?: string[]
  states?: string[]
  keep_latest?: number
  older_than_hours?: number
}): Promise<BulkDeleteResult> {
  return json(
    await fetch('/api/v1/jobs/bulk-delete', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(body),
    }),
  )
}

export async function updateSignalProfile(
  signal: string,
  patch: Partial<SignalProfile>,
): Promise<SignalProfile> {
  return json(
    await fetch(`/api/v1/gnss/profiles/${encodeURIComponent(signal)}`, {
      method: 'PUT',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(patch),
    }),
  )
}

export async function resetSignalProfile(signal: string): Promise<SignalProfile> {
  return json(
    await fetch(`/api/v1/gnss/profiles/${encodeURIComponent(signal)}`, {
      method: 'DELETE',
    }),
  )
}
