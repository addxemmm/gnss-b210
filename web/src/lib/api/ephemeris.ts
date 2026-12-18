import { json } from './client'

export type EphemerisMeta = {
  id: string
  filename: string
  path: string
  sha256: string
  uploaded_at: string
  rinex_version: string
  records_approx: number
  size_bytes: number
  first_epoch?: string | null
  last_epoch?: string | null
}

export async function getEphemeris(): Promise<EphemerisMeta[]> {
  const r = await json<{ items: EphemerisMeta[] }>(await fetch('/api/v1/ephemeris'))
  return r.items
}

export async function uploadEphemeris(file: File): Promise<EphemerisMeta> {
  const form = new FormData()
  form.append('file', file)
  return json(await fetch('/api/v1/ephemeris/upload', { method: 'POST', body: form }))
}

export async function fetchLatestEphemeris(): Promise<EphemerisMeta> {
  return json(await fetch('/api/v1/ephemeris/fetch-latest', { method: 'POST' }))
}

export async function deleteEphemeris(id: string): Promise<void> {
  await json(await fetch(`/api/v1/ephemeris/${id}`, { method: 'DELETE' }))
}
