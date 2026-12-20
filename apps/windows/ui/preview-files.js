import { createContext } from 'react';
import { find } from 'linkifyjs';
import { fencedDocument, turnAttachments } from './activity-state';

export const htmlFile = (file) => /\.html?$/i.test(file.name);
export const PreviewContext = createContext(null);

export function website(href) {
  if (!/^https?:\/\//i.test(href)) return null;
  try {
    const url = new URL(href);
    if (url.username || url.password) return null;
    return { name: url.hostname, url: url.href };
  } catch {
    return null;
  }
}

export function inputFile(message, index) {
  return { name: message.refs[index], body: message.previews?.[index], input: true };
}

export function inventory(lines) {
  const items = [];
  const attachments = turnAttachments(lines, false);
  const urls = new Set();
  function links(text, input) {
    if (!text) return;
    for (const link of find(text, 'url', { defaultProtocol: 'https' })) {
      const item = website(link.href);
      if (!item || urls.has(item.url)) continue;
      urls.add(item.url);
      items.push({ ...item, input });
    }
  }
  for (const [i, line] of lines.entries()) {
    if (line.streaming) continue;
    const input = line.role === 'user';
    if (input) line.refs?.forEach((_, j) => items.push(inputFile(line, j)));
    const files = attachments.get(i);
    if (files) items.push(...files.docs);
    const pictures = input ? line.pictures : files?.pictures;
    pictures?.forEach((src) => items.push({ src, input, name: input ? '输入图片' : '回复图片' }));
    links(line.material, input);
    if (!line.text || line.role === 'tool') continue;
    const doc = !input && fencedDocument(line.text);
    if (doc) items.push(doc);
    else links(line.text, input);
  }
  return items;
}
