export function webAddress(value) {
  if (!/^https?:\/\/\S+$/i.test(value) || !URL.canParse(value)) return null;
  const parsed = new URL(value);
  return parsed.hostname;
}
export function pasteReference(event, current, quote, preview = false) {
  const data = event.clipboardData;
  if (!data || data.files.length) return false;
  const text = data.getData('text/plain') || data.getData('text/uri-list');
  if (!text.trim()) return false;
  const url = webAddress(text.trim());
  const webpage = !!data.getData('text/html') && text.length >= 100;
  if (!preview && !url && !webpage && text.length < 280 && text.split('\n', 7).length < 7)
    return false;
  event.preventDefault();
  if (current?.text === text) return true;
  const source = url || (webpage ? '网页摘录' : '');
  // Preserve every pasted character, including original indentation and blank lines.
  quote(
    current
      ? { text: current.text + '\n\n' + text, label: '引用内容' }
      : { text, source, label: '粘贴的文本' },
  );
  return true;
}
export function wholeText(message) {
  return [message?.text, message?.material].filter(Boolean).join('\n\n');
}

export function hasFlowchart(text) {
  return /^ {0,3}(?:`{3,}|~{3,})flowchart[ \t]*\r?$/im.test(text);
}
