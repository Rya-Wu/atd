import { useEffectEvent, useLayoutEffect, useRef } from 'react';

export function hasUnsavedDocument(page, change) {
  return (
    page.body !== page.saved ||
    !!page.annotation?.note.trim() ||
    !!(change?.docId === page.id && change?.after)
  );
}

function cursor(input) {
  return [input.selectionStart, input.selectionEnd, input.selectionDirection];
}

// The document outlives its textarea when switching to the compact chat.
// Only retain a bounded set of text versions, never the history of each snapshot.
function remember(stack, { body, selection, top }) {
  return [...stack.slice(-9), { body, selection, top }];
}

export function useDocumentEditor(page, setPage, change, propose) {
  const editor = useRef(null);
  const preview = useRef(null);
  const lastTop = useRef(0);
  const lastJump = useRef(page.jump);
  const { id, body, revision = 0, selection = [0, 0], undo = [], redo = [] } = page;
  const review = change?.docId === id ? change : null;
  const stale = review && (review.revision !== revision || review.source !== body);
  const mode = review ? 'review' : page.reading ? 'preview' : 'edit';

  function patch(fields) {
    setPage((p) => (p.id === id ? { ...p, ...fields } : p));
  }

  const restore = useEffectEvent(() => {
    if (editor.current) {
      if (lastJump.current !== page.jump) editor.current.focus({ preventScroll: true });
      editor.current.setSelectionRange(...selection);
      editor.current.scrollTop = page.top || 0;
    }
    if (preview.current) {
      if (lastJump.current !== page.jump) preview.current.focus({ preventScroll: true });
      preview.current.scrollTop = page.previewTop || 0;
    }
    lastJump.current = page.jump;
    lastTop.current = editor.current?.scrollTop ?? preview.current?.scrollTop ?? 0;
  });
  useLayoutEffect(() => {
    restore();
  }, [id, mode, page.jump]);
  // Preserve the scroll position on a view change without rendering the
  // entire workbench for every wheel event.
  useLayoutEffect(() => {
    if (mode === 'review') return;
    const field = mode === 'preview' ? 'previewTop' : 'top';
    return () => {
      const top = lastTop.current;
      setPage((p) => (p.id !== id || (p[field] || 0) === top ? p : { ...p, [field]: top }));
    };
  }, [id, mode, setPage]);

  function onScroll(e) {
    if (e.currentTarget.clientHeight) lastTop.current = e.currentTarget.scrollTop;
  }

  function snapshot(stack) {
    return remember(stack, { body, selection, top: editor.current?.scrollTop ?? page.top });
  }

  function travel(back) {
    const source = back ? undo : redo;
    if (!source.length || review) return;
    patch({
      ...source.at(-1),
      undo: back ? undo.slice(0, -1) : snapshot(undo),
      redo: back ? snapshot(redo) : redo.slice(0, -1),
      reading: !!page.reading && !!source.at(-1).body,
      revision: revision + 1,
      jump: revision + 1,
      typing: null,
    });
  }

  function record(event) {
    const input = event.currentTarget;
    if (input.value === body) return;
    const type = event.nativeEvent.inputType;
    const time = event.timeStamp;
    const group = [
      'insertText',
      'deleteContentBackward',
      'deleteContentForward',
      'insertCompositionText',
    ].includes(type);
    const continuous = group && page.typing?.type === type && time - page.typing.time < 900;
    patch({
      body: input.value,
      top: input.scrollTop,
      selection: cursor(input),
      revision: revision + 1,
      undo: continuous ? undo : snapshot(undo),
      redo: [],
      typing: group ? { time, type } : null,
    });
  }

  function onSelect(event) {
    const next = cursor(event.currentTarget);
    if (!next.every((value, index) => value === selection[index])) {
      patch({ selection: next, typing: null });
    }
  }

  function onKeyDown(event) {
    if (!event.ctrlKey || event.altKey || event.nativeEvent.isComposing || event.keyCode === 229)
      return;
    const key = event.key.toLowerCase();
    if (key !== 'z' && key !== 'y') return;
    event.preventDefault();
    travel(key === 'z' && !event.shiftKey);
  }

  function accept() {
    if (review?.phase !== 'ready' || stale) return;
    const { start, end } = review;
    const after = review.after;
    const caret = start + after.length;
    patch({
      body: body.slice(0, start) + after + body.slice(end),
      revision: revision + 1,
      selection: [caret, caret],
      undo: snapshot(undo),
      redo: [],
      typing: null,
      annotation: null,
      jump: revision + 1,
    });
    propose(null);
  }

  function discard() {
    patch({ annotation: null, selection: [selection[1], selection[1]] });
    propose(null);
  }

  return {
    patch,
    review,
    stale,
    accept,
    discard,
    travel,
    canUndo: !review && undo.length > 0,
    canRedo: !review && redo.length > 0,
    input: {
      ref: editor,
      value: body,
      onChange: record,
      onSelect,
      onKeyDown,
      onScroll,
    },
    previewProps: {
      viewportRef: preview,
      viewportProps: { onScroll, onKeyDown },
    },
  };
}
