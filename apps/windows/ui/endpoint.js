export function endpoint(value) {
  try {
    const url = new URL(value.trim());
    if (url.username || url.password || url.search || url.hash || /[?#%\\@]/.test(value))
      return null;
    const local =
      url.hostname === 'localhost' ||
      (url.hostname.startsWith('127.') && /^127\.\d+\.\d+\.\d+$/.test(url.hostname)) ||
      url.hostname === '[::1]';
    if (url.protocol !== 'https:' && !(local && url.protocol === 'http:')) return null;
    return {
      local,
      origin: url.origin,
      base: url.origin + url.pathname.replace(/\/+$/, '').replace(/\/chat\/completions$/, ''),
    };
  } catch {
    return null;
  }
}
