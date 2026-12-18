import { useRef } from 'react'
import { Button, message } from 'antd'
import { UploadOutlined } from '@ant-design/icons'
import { parseTrackText, type ParsedTrack } from '../../lib/trackImport'

export type TrackImportButtonProps = {
  disabled?: boolean
  onImport: (track: ParsedTrack, fileName: string) => void
}

const TRACK_ACCEPT = '.gpx,.kml,.nmea,.txt,.log,application/gpx+xml,application/vnd.google-earth.kml+xml'

/** Compact file picker that parses GPX/KML/NMEA entirely in the browser. */
export default function TrackImportButton({
  disabled = false,
  onImport,
}: TrackImportButtonProps) {
  const inputRef = useRef<HTMLInputElement>(null)

  const handleFile = async (file: File | undefined) => {
    if (!file) return
    try {
      const text = await file.text()
      const track = parseTrackText(text)
      onImport(track, file.name)
      message.success(
        `已导入 ${track.format.toUpperCase()} · ${track.points.length} 点 · ${(track.distanceM / 1000).toFixed(2)} km`,
      )
    } catch (e) {
      message.error(e instanceof Error ? e.message : String(e))
    }
  }

  return (
    <>
      <input
        ref={inputRef}
        type="file"
        accept={TRACK_ACCEPT}
        style={{ display: 'none' }}
        aria-label="导入轨迹文件"
        onChange={(e) => {
          const file = e.target.files?.[0]
          e.target.value = ''
          void handleFile(file)
        }}
      />
      <Button
        size="small"
        icon={<UploadOutlined />}
        disabled={disabled}
        onClick={() => inputRef.current?.click()}
      >
        导入轨迹 (GPX/KML/NMEA)
      </Button>
    </>
  )
}
