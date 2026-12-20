import { embeddedImage } from './image-source';

export function updateActivity(lines, step) {
  const last = lines.at(-1);
  const steps = last?.steps ? [...last.steps] : [];
  const i = step.id ? steps.findIndex((s) => s.id === step.id) : -1;
  if (i < 0) steps.push(step);
  else steps[i] = step;
  return [...(last?.steps ? lines.slice(0, -1) : lines), { steps }];
}

export function argsOf(step) {
  try {
    return JSON.parse(step.input) ?? {};
  } catch {
    return {};
  }
}

export function attachedDocument(step) {
  if (step.state !== 'done' || !['create_document', 'write_file'].includes(step.name)) return null;
  const args = argsOf(step);
  const name = args.title || (typeof args.path === 'string' && args.path.split(/[\\/]/).at(-1));
  if (
    typeof name !== 'string' ||
    !name ||
    typeof args.text !== 'string' ||
    (step.name === 'write_file' && !/\.(md|txt|markdown|html?)$/i.test(name))
  )
    return null;
  return { name: /\.(md|txt|markdown|html?)$/i.test(name) ? name : name + '.md', body: args.text };
}

// Models without tools can still deliver a whole document in a Markdown fence.
export function fencedDocument(text) {
  const html = text?.trim().match(/^```html\s*\n([\s\S]+?)\n```$/i);
  if (html && !/^\s*```/m.test(html[1])) return { name: '生成的网页.html', body: html[1] };
  const match = text?.trim().match(/^```(?:markdown|md|document)\s*\n([\s\S]+?)\n```$/i);
  if (!match || /^\s*```/m.test(match[1])) return null;
  const title = match[1]
    .match(/^#\s+(.+)$/m)?.[1]
    .trim()
    .slice(0, 80);
  return { name: (title || '生成的文档') + '.md', body: match[1] };
}

export function markStopped(lines) {
  return lines.map((line) =>
    line.steps
      ? {
          ...line,
          steps: line.steps.map((step) =>
            step.state === 'working' ? { ...step, state: 'stopped' } : step,
          ),
        }
      : line,
  );
}

// Keep original line indexes for selection, references and earlier history.
const deliveries = new WeakMap();
function documents(steps) {
  if (!deliveries.has(steps)) deliveries.set(steps, steps.map(attachedDocument).filter(Boolean));
  return deliveries.get(steps);
}
export function turnAttachments(lines, pending) {
  const result = new Map();
  let docs = [],
    pictures = [];
  for (let i = 0; i < lines.length; i++) {
    const line = lines[i];
    if (line.role !== 'user' && !line.streaming && line.pictures?.length)
      pictures.push(...line.pictures);
    if (line.steps) {
      docs.push(...documents(line.steps));
      for (const step of line.steps) {
        if (step.state !== 'done' || !embeddedImage(step.output)) continue;
        if (
          step.name === 'attach_image' ||
          (step.name === 'browser' && argsOf(step).action === 'screenshot')
        )
          pictures.push(step.output);
      }
    }
    if (lines[i + 1]?.role === 'user' || i === lines.length - 1) {
      if ((docs.length || pictures.length) && !line.streaming && (i < lines.length - 1 || !pending))
        result.set(i, { docs, pictures: [...new Set(pictures)] });
      docs = [];
      pictures = [];
    }
  }
  return result;
}

// Preserve transcript indexes for text selection and attachment placement.
export function turnActivities(lines, pending) {
  const groups = new Map();
  let indexes = [];
  let started;
  lines.forEach((line, i) => {
    if (line.role === 'user') started = line.at;
    if (line.steps) indexes.push(i);
    const last = i === lines.length - 1;
    if (!last && lines[i + 1].role !== 'user') return;
    if (indexes.length) {
      const steps = indexes.flatMap((index) => lines[index].steps);
      const active = last && pending && !line.stopped;
      const finished =
        indexes.at(-1) < i &&
        !line.streaming &&
        !line.stopped &&
        (line.text?.trim() || line.pictures?.length) &&
        !steps.some((step) => step.state === 'working');
      if (active || finished) {
        const status = !active ? '' : line.streaming ? '正在撰写回复' : '正在处理';
        const end = line.finishedAt ?? line.at;
        const seconds = started > 0 && end >= started ? Math.floor(end - started) : null;
        const group = { steps, status, seconds };
        for (const index of indexes) groups.set(index, index === indexes[0] ? group : null);
      }
    }
    indexes = [];
  });
  return groups;
}
