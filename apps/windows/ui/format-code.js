// A suggestion should be cheap and conservative. The worker checks syntax
// only after the user asks to format the clipboard.
export function codeLanguage(text) {
  const start = text.trimStart().slice(0, 2048);
  if (/^(?:\{\s*["}/]|\[\s*(?:[\]"{[/\d-]|true\b|false\b|null\b))/.test(start)) return 'json';
  if (/^<(?:!doctype\s+html|[a-z][\w-]*(?:\s[^<>]*)?\/?>)/i.test(start)) return 'html';
  if (
    /^(?:(?:export|declare)\s+)?(?:type\s+\w+\s*=|interface\s+\w+|(?:let|const|var)\s+\w+\s*:)/.test(
      start,
    )
  )
    return 'typescript';
  if (
    /^(?:(?:export\s+)?(?:const|let|var|class|function|async|import)\s+|export\s+(?:default|{)|(?:if|for|while|switch)\s*\(|\/\/|\/\*|[\w$.]+\s*(?:\(|=(?!=))|\([^)]*\)\s*=>)/.test(
      start,
    )
  )
    return 'javascript';
  if (/^(?:@(?:media|supports|keyframes)\b|[#.:*\w-][^{};=]*\{\s*(?:--)?[\w-]+\s*:)/.test(start))
    return 'css';
  return '';
}

export async function formatCode(text) {
  const language = codeLanguage(text);
  if (!language) throw new Error('无法识别代码类型，请检查剪贴板内容。');
  const url = URL.createObjectURL(
    new Blob([process.env.ATD_FORMAT_WORKER], { type: 'text/javascript' }),
  );
  let worker;
  let timer;
  try {
    worker = new Worker(url);
    const result = await new Promise((resolve, reject) => {
      timer = setTimeout(() => reject(new Error('格式化超时，请分段处理。')), 5000);
      worker.onerror = () => reject(new Error('无法启动本地格式化，请重试。'));
      worker.onmessage = ({ data }) => resolve(data);
      worker.postMessage({ text, language });
    });
    if (result.error) throw new Error(result.error);
    // An embedded Markdown example must never break out of the enclosing fence.
    let length = 3;
    for (const run of result.body.matchAll(/`{3,}/g)) length = Math.max(length, run[0].length + 1);
    const fence = '`'.repeat(length);
    return fence + result.language + '\n' + result.body + '\n' + fence;
  } finally {
    clearTimeout(timer);
    worker?.terminate();
    URL.revokeObjectURL(url);
  }
}
