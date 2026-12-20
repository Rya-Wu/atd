export function markSource() {
  return (tree) => {
    function visit(node, block) {
      if (!node.children || ['code', 'pre'].includes(node.tagName)) return;
      if (/^(p|li|h[1-6]|th|td)$/.test(node.tagName)) block = node;
      node.children = node.children.map((child) => {
        if (child.type !== 'text') {
          visit(child, block);
          return child;
        }
        const { start, end } = child.position || {};
        if (!block || !start || !end || !child.value.trim()) return child;
        const first = block.children[0]?.position?.start.offset;
        const last = block.children.at(-1)?.position?.end.offset;
        return {
          type: 'element',
          tagName: 'span',
          properties: {
            'data-md-start': start.offset,
            'data-md-end': end.offset,
            'data-block-start': first,
            'data-block-end': last,
          },
          children: [child],
        };
      });
    }
    visit(tree);
  };
}

export const documentPlugins = [markSource];

function sourcePoint(node, offset, body) {
  const span = node.parentElement?.closest('[data-md-start]');
  if (!span || node.nodeType !== Node.TEXT_NODE) return null;
  const start = Number(span.dataset.mdStart);
  const end = Number(span.dataset.mdEnd);
  if (body.slice(start, end) !== node.data) return null;
  return start + offset;
}

export function previewTarget(viewport, target, body) {
  const selection = window.getSelection();
  if (selection?.rangeCount && !selection.isCollapsed) {
    const range = selection.getRangeAt(0);
    if (!viewport.contains(range.commonAncestorContainer)) return null;
    const start = sourcePoint(range.startContainer, range.startOffset, body);
    const end = sourcePoint(range.endContainer, range.endOffset, body);
    if (start === null || end === null || body.slice(start, end) !== range.toString())
      return { unsupported: true };
    return {
      start,
      end,
      nativeSelection: true,
      rect: range.getBoundingClientRect(),
      inline: range.startContainer === range.endContainer,
    };
  }
  const run = target.closest('[data-block-start]');
  if (!run) return null;
  const start = Number(run.dataset.blockStart);
  const end = Number(run.dataset.blockEnd);
  if (!(start >= 0 && end > start && end <= body.length)) return null;
  return {
    start,
    end,
    rect: run.getBoundingClientRect(),
    inline:
      start === Number(run.dataset.mdStart) &&
      end === Number(run.dataset.mdEnd) &&
      body.slice(start, end) === run.textContent,
  };
}
