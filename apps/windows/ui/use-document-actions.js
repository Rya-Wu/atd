import { useState } from 'react';
import caretCoordinates from 'textarea-caret';
import { previewTarget } from './document-preview';

function atCaret(input, offset) {
  const point = caretCoordinates(input, offset);
  const box = input.getBoundingClientRect();
  return new DOMRect(box.left + point.left, box.top + point.top - input.scrollTop, 1, point.height);
}

function paragraph(body, selection) {
  const [start, end] = selection;
  if (start !== end) return { start, end };
  const next = body.indexOf('\n', end);
  return {
    start: start ? body.lastIndexOf('\n', start - 1) + 1 : 0,
    end: next < 0 ? body.length : next,
  };
}

function anchorAt(element, rect) {
  const bounds = element.getBoundingClientRect();
  const x = rect.left - bounds.left + Math.min(rect.width / 2, bounds.width / 2);
  const y = Math.max(0, Math.min(bounds.height, rect.bottom - bounds.top));
  return {
    current: {
      contextElement: element,
      getBoundingClientRect() {
        const box = element.getBoundingClientRect();
        return new DOMRect(box.left + x, box.top + y, 1, 0);
      },
    },
  };
}

export function useDocumentActions(page, editor, comment) {
  const [tool, display] = useState(null);
  const { annotation, body, revision = 0, id, reading } = page;
  const { patch, input, previewProps } = editor;
  const active =
    tool?.docId === id && tool.revision === revision && tool.reading === reading ? tool : null;

  function open(target, element, prompt = false) {
    if (!target) return display(null);
    const rect = target.rect || element.getBoundingClientRect();
    const location = {
      anchor: anchorAt(element, rect),
      boundary: element.closest('[data-document]'),
      docId: id,
      revision,
      reading,
      inline: target.inline,
      nativeSelection: target.nativeSelection,
    };
    if (target.unsupported || target.kind === 'unsupported') {
      display({ ...location, kind: 'unsupported' });
      return;
    }
    const { start, end } = target;
    if (!prompt && !body.slice(start, end).trim()) return display(null);
    display({ ...location, start, end, kind: prompt ? 'prompt' : 'actions' });
  }

  function selectText(e) {
    const field = e.currentTarget;
    const { selectionStart: start, selectionEnd: end } = field;
    if (start === end) return display(null);
    const rect =
      e.type === 'pointerup'
        ? new DOMRect(e.clientX, e.clientY, 1, 0)
        : atCaret(field, field.selectionDirection === 'backward' ? start : end);
    open({ start, end, rect }, field);
  }

  function selectPreview(e) {
    if (e.target.closest('button')) return;
    open(previewTarget(e.currentTarget, e.target, body), e.currentTarget);
  }

  function begin(event) {
    const field = input.ref.current;
    const preview = previewProps.viewportRef.current;
    if (annotation?.note && annotation.revision === revision) {
      open(annotation, event.currentTarget, true);
    } else if (field) {
      const target = paragraph(body, [field.selectionStart, field.selectionEnd]);
      open({ ...target, rect: atCaret(field, field.selectionEnd) }, field, true);
    } else if (preview) {
      const target = previewTarget(preview, event.target, body);
      open(target || active || { start: 0, end: body.length }, event.currentTarget, true);
    }
  }

  function shortcut(e) {
    if (e.nativeEvent.isComposing || e.keyCode === 229) return;
    if (e.key.toLowerCase() === 'k' && e.ctrlKey && !e.altKey) {
      e.preventDefault();
      begin(e);
    }
  }

  function write(note) {
    patch({
      annotation: { start: active.start, end: active.end, revision, note, inline: active.inline },
    });
  }

  function send() {
    const { start, end } = active;
    const note = annotation.note.trim();
    const prompt =
      (start === end
        ? '按要求写作，只返回要插入的正文。'
        : '按要求改写所选内容，保留原有 Markdown 格式。只返回替换后的正文，不要解释或添加代码围栏。') +
      '\n' +
      note;
    display(null);
    comment(prompt, {
      docId: id,
      revision,
      start,
      end,
      source: body,
      note,
      inline: reading && active.inline,
    });
  }

  function revise(event) {
    const { start, end, note, inline } = editor.review;
    editor.patch({ annotation: { start, end, revision, note, inline } });
    const header = event.currentTarget.closest('[data-document]').querySelector('header');
    open({ start, end, inline }, header, true);
  }

  const different =
    annotation?.note &&
    active &&
    (annotation.revision !== revision ||
      active.start !== annotation.start ||
      active.end !== annotation.end);
  return {
    begin,
    revise,
    field: {
      onKeyDown: (e) => {
        shortcut(e);
        input.onKeyDown(e);
      },
      onPointerUp: (e) => {
        if (e.button === 0) selectText(e);
      },
      onKeyUp: (e) => {
        if (e.shiftKey || (e.ctrlKey && e.key.toLowerCase() === 'a')) selectText(e);
      },
      onScroll: (e) => {
        input.onScroll(e);
        if (active?.kind === 'actions') display(null);
      },
    },
    preview: {
      onScroll: (event) => {
        previewProps.viewportProps.onScroll(event);
        if (active?.kind === 'actions') display(null);
      },
      onPointerUp: (e) => {
        if (e.button === 0) selectPreview(e);
      },
      onKeyDown: (e) => {
        shortcut(e);
        previewProps.viewportProps.onKeyDown(e);
      },
    },
    mark: active?.kind === 'actions' && active.nativeSelection ? null : active,
    popup: active && {
      target: active,
      different,
      text: body.slice(active.start, active.end),
      note: annotation?.note || '',
      write,
      send,
      dismiss: () => display(null),
      clear: () => {
        patch({ annotation: null });
        display(null);
      },
      compose: (preset) => {
        if (preset) write(preset);
        display({ ...active, kind: 'prompt' });
      },
      source: () => {
        display(null);
        patch({ reading: false });
      },
    },
  };
}
