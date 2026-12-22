export const bridge = window.chrome?.webview;
export const post = (op, text = '', options = {}) => bridge?.postMessage({ op, text, ...options });

export async function copyText(text) {
  await navigator.clipboard.writeText(text);
  post('clipboardUsed');
}

let serial = 0;
export function query(op, text, receive, task, options) {
  const request = ++serial;
  const clear = () => {
    clearTimeout(timer);
    bridge?.removeEventListener('message', listen);
  };
  function listen({ data }) {
    if (data.type !== 'query' || data.request !== request) return;
    clear();
    receive(data);
  }
  const timer = setTimeout(
    () => {
      clear();
      receive({ error: '读取超时，请重试' });
    },
    op === 'memberChat' ? 180000 : op === 'recommend' ? 30000 : 10000,
  );
  bridge?.addEventListener('message', listen);
  post(op, text, { ...options, request, task });
  return clear;
}
