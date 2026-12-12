export function redactNativeUrl(value: string | null | undefined): string {
  if (!value) return ''
  try {
    const url = new URL(value)
    if (!['http:', 'https:'].includes(url.protocol)) return ''
    url.username = ''
    url.password = ''
    url.search = ''
    url.hash = ''
    return url.toString()
  } catch { return '' }
}

export function nativeConnectionLabel(status: { connected: boolean; configured: boolean; connection_state?: string } | null): string {
  if (!status?.configured) return '未连接'
  if (status.connected) return '登录检查通过'
  if (status.connection_state === 'auth_required') return '需要重新登录'
  if (status.connection_state === 'starting') return '正在启动'
  if (status.connection_state === 'unavailable') return '服务异常'
  if (status.connection_state === 'unreachable') return '服务未运行'
  return '连接不可用'
}
