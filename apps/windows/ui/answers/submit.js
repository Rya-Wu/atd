import { createContext } from 'react';

// Only forms need to update when the conversation can accept another turn.
export const AnswerSubmitContext = createContext(null);

export function answerText(submit, values) {
  // Keep model-provided labels out of the leading command or @bot position.
  const lines = ['【' + submit + '】'];
  for (const { f, value } of values) {
    const text = Array.isArray(value) ? value.join('、') : String(value);
    if (text.trim()) lines.push(f.label + '：' + text);
  }
  return lines.join('\n');
}
