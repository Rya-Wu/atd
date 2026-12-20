import { useRef, useEffect } from 'react';
// Coalesce deltas into a single React update per paint. End must also flush
// while the WebView is hidden and requestAnimationFrame is suspended.
export function useTurnStream(setLines, propose) {
  const frame = useRef(null),
    pending = useRef(null);
  useEffect(() => () => cancelAnimationFrame(frame.current), []);
  function flush() {
    const req = pending.current;
    if (!req) return;
    cancelAnimationFrame(frame.current);
    frame.current = null;
    pending.current = null;
    if (req.edit) {
      propose({ ...req.edit, phase: 'generating', after: req.answer.replace(/\r\n?/g, '\n') });
    }
    const message = {
      name: req.bot,
      model: req.model,
      text: req.answer,
      at: (req.answerAt ??= Date.now() / 1000),
      pictures: req.pictures,
      streaming: true,
    };
    const append = (lines) => [...(lines.at(-1)?.streaming ? lines.slice(0, -1) : lines), message];
    setLines(append);
    return append;
  }
  function delta(req, text) {
    if (req.op === 'open') {
      const message = {
        role: text.startsWith('user: ') ? 'user' : 'assistant',
        name: req.bot,
        text: text.replace(/^(assistant|user): /, '').trimEnd(),
      };
      setLines((lines) => [...lines, message]);
      return;
    }
    req.answer += text;
    pending.current = req;
    if (frame.current === null) frame.current = requestAnimationFrame(flush);
  }
  return { delta, flush };
}
