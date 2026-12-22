import { embeddedImage } from './image-source';

export function updateActivity(lines, step) {
  const last = lines.at(-1);
  const steps = last?.steps ? [...last.steps] : [];
  // Call IDs are only unique inside one model response. A later step can
  // legitimately use the same ID, including after a paragraph boundary.
  const i = step.id
    ? steps.findLastIndex(
        (s) =>
          s.name === 'narration' ||
          (s.id === step.id &&
            s.name === step.name &&
            ['working', 'waiting', 'queued'].includes(s.state)),
      )
    : -1;
  if (i < 0 || steps[i].name === 'narration') steps.push(step);
  else steps[i] = step;
  return [...(last?.steps ? lines.slice(0, -1) : lines), { steps }];
}

// Some providers interleave a new public summary with the same text stream.
// Keep one activity record, but place its live preview after the received text.
export function updateLiveActivity(lines, step) {
  const tail = lines.at(-1);
  if (!tail?.streaming) return updateActivity(lines, step);
  const prior = updateActivity(lines.slice(0, -1), step);
  if (step.name !== 'summary') return [...prior, tail];
  const thought =
    step.state === 'working' && tail.text?.trim()
      ? step.output
          .trimEnd()
          .split(/\r?\n/)
          .at(-1)
          .trim()
          .replace(/^【方法摘要】/, '')
      : '';
  return [...prior, { ...tail, thought }];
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
          ['attach_image', 'generate_image', 'edit_image'].includes(step.name) ||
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

// A length-limited answer streams as one message, but replay stores its
// chunks separately. Only join across reasoning summaries in the same turn.
export function joinContinuations(lines) {
  const result = [];
  let prefix = -1;
  for (let line of lines) {
    if (prefix !== -1) {
      if (line.steps) {
        const i = line.steps.findIndex((step) => step.name !== 'summary');
        if (i < 0) {
          result.push(line);
          continue;
        }
        const [part] = result.splice(prefix, 1);
        const steps = [...line.steps];
        const step = steps[i];
        if (step.name === 'narration') steps[i] = { ...step, output: part.text + step.output };
        // A continuation may go straight to a tool call without adding text.
        else steps.splice(i, 0, { id: '', name: 'narration', state: 'done', output: part.text });
        line = { ...line, steps };
      } else if (line.role === 'assistant' && (line.partial || !line.incomplete)) {
        const [part] = result.splice(prefix, 1);
        line = { ...line, text: part.text + line.text, at: part.at, finishedAt: line.at };
      }
    }
    prefix = line.role === 'assistant' && line.partial ? result.length : -1;
    result.push(line);
  }
  return result;
}

// Preserve transcript indexes for text selection and attachment placement.
export function turnActivities(lines, pending) {
  const groups = new Map(),
    continuations = new Set();
  let indexes = [];
  lines.forEach((line, i) => {
    if (line.steps) indexes.push(i);
    const last = i === lines.length - 1;
    if (!last && lines[i + 1].role !== 'user') return;
    if (indexes.length) {
      const steps =
        indexes.length === 1
          ? lines[indexes[0]].steps
          : indexes.flatMap((index) => lines[index].steps);
      const active = last && pending && !line.stopped;
      const answer = indexes.at(-1) < i && !line.graph && (!line.role || line.role === 'assistant');
      if (answer) continuations.add(i);
      const complete =
        answer &&
        !active &&
        !line.streaming &&
        !line.incomplete &&
        !line.stopped &&
        !!line.text?.trim() &&
        !(line.pictures?.length && line.text === '图片已生成');
      const group = { steps, active, complete, streaming: !!line.streaming };
      for (const index of indexes) groups.set(index, index === indexes[0] ? group : null);
    }
    indexes = [];
  });
  return { groups, continuations };
}
