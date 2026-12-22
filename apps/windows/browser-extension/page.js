// Only this fixed function runs in the tab's isolated scripting world.
// The model supplies field values and snapshot references, never JavaScript.
function inspectPage(operation, target, value, generation) {
  const clean = (s) => (s || '').replace(/\s+/g, ' ').trim().slice(0, 112);
  // Older Chromium builds lack checkVisibility or only understand its original options.
  function visible(el) {
    if (!el.getClientRects().length || getComputedStyle(el).visibility !== 'visible') return false;
    if (
      typeof el.checkVisibility === 'function' &&
      !el.checkVisibility({ checkVisibilityCSS: true, checkOpacity: true })
    )
      return false;
    for (let node = el; node; node = node.parentElement) {
      const style = getComputedStyle(node);
      if (style.opacity === '0' || style.contentVisibility === 'hidden') return false;
    }
    return true;
  }
  if (operation === 'snapshot') {
    const refs = new Map();
    globalThis.atdSnapshot = refs;
    const elements = [];
    const selector =
      'a[href],button,input,textarea,select,summary,[contenteditable=true],[role=button],[role=link],[role=checkbox],[role=tab],[role=menuitem],[role=option],[role=combobox]';
    for (const el of document.querySelectorAll(selector)) {
      if (el.type === 'hidden' || !visible(el)) continue;
      const ref = generation + '-' + (refs.size + 1);
      const role = el.getAttribute('role') || el.type || el.tagName.toLowerCase();
      const name = clean(
        el.getAttribute('aria-label') ||
          el.labels?.[0]?.innerText ||
          el.placeholder ||
          el.innerText ||
          el.title ||
          el.alt,
      );
      const box = el.getBoundingClientRect();
      if (box.bottom < 0 || box.top > innerHeight || box.right < 0 || box.left > innerWidth)
        continue;
      refs.set(ref, el);
      elements.push({
        ref,
        role,
        name,
        disabled: !!el.disabled,
        ...(el.tagName === 'SELECT'
          ? {
              options: Array.from(el.options)
                .slice(0, 32)
                .map((o) => clean(o.label)),
            }
          : {}),
      });
      if (refs.size >= 100) break;
    }
    return {
      title: clean(document.title),
      url: (location.origin + location.pathname).slice(0, 1500),
      scrollY,
      viewport: [innerWidth, innerHeight],
      elements,
      text: (document.body?.innerText || '').slice(0, 2200),
    };
  }
  if (operation === 'read') {
    const start = value ?? 0;
    const text = document.body?.innerText || '';
    if (!Number.isSafeInteger(start) || start < 0 || start > text.length)
      throw Error('请检查正文起始位置');
    let end = Math.min(start + 3600, text.length);
    if (end < text.length && /[\uD800-\uDBFF]/.test(text[end - 1])) end--;
    return (
      text.slice(start, end) +
      (end < text.length ? '\n[Continue with read offset=' + end + ']' : '')
    );
  }
  const el = globalThis.atdSnapshot?.get(target);
  if (!el?.isConnected || el.disabled || !visible(el)) throw Error('控件已变化，请重新查看网页');
  if (
    el.matches(
      'input[type=password],input[type=file],[autocomplete*=password],[autocomplete^=cc-],[autocomplete=one-time-code]',
    )
  )
    throw Error('敏感字段和文件选择请手动处理');
  if (operation !== 'drag')
    el.scrollIntoView({ block: 'center', inline: 'nearest', behavior: 'instant' });
  const rect = el.getBoundingClientRect();
  const x = rect.left + rect.width / 2,
    y = rect.top + rect.height / 2;
  const hit = document.elementFromPoint(x, y);
  if (!hit || !(hit === el || el.contains(hit))) throw Error('控件已被遮挡，请重新查看网页');
  if (operation === 'fill') {
    if (
      !(
        el.isContentEditable ||
        el.matches('textarea,input:not([type=checkbox],[type=radio],[type=button],[type=submit])')
      ) ||
      el.readOnly
    )
      throw Error('此控件不能填写');
    el.focus();
    if (document.activeElement !== el) throw Error('无法聚焦控件');
    if (el.isContentEditable) {
      const range = new Range();
      range.selectNodeContents(el);
      getSelection().removeAllRanges();
      getSelection().addRange(range);
    } else if (typeof el.select === 'function') el.select();
  }
  if (operation === 'select') {
    if (!(el instanceof HTMLSelectElement)) throw Error('请选择下拉菜单');
    const option = Array.from(el.options).find((o) => o.label === value || o.value === value);
    if (!option || option.disabled) throw Error('没有可选的匹配项');
    el.selectedIndex = option.index;
    el.dispatchEvent(new Event('input', { bubbles: true }));
    el.dispatchEvent(new Event('change', { bubbles: true }));
  }
  return { x, y };
}

const keys = {
  Enter: 13,
  Tab: 9,
  Escape: 27,
  ArrowDown: 40,
  ArrowUp: 38,
  ArrowLeft: 37,
  ArrowRight: 39,
  PageUp: 33,
  PageDown: 34,
  Home: 36,
  End: 35,
  Space: 32,
  Backspace: 8,
};
// The callback API accepts tab targets on versions before flat sessions.
export function debuggerCall(method, ...args) {
  return new Promise((resolve, reject) => {
    chrome.debugger[method](...args, (result) => {
      const error = chrome.runtime.lastError;
      if (error) reject(Error(error.message));
      else resolve(result);
    });
  });
}
export async function operate(tabId, args) {
  const { action, target, text } = args;
  const cdp = (method, params = {}) => debuggerCall('sendCommand', { tabId }, method, params);
  if (action === 'back' || action === 'forward') {
    const nav = await cdp('Page.getNavigationHistory');
    const next = nav.entries[nav.currentIndex + (action === 'back' ? -1 : 1)];
    if (!next || !/^https?:\/\//i.test(next.url)) throw Error('没有可访问的历史记录');
    await cdp('Page.navigateToHistoryEntry', { entryId: next.id });
  } else if (action === 'reload') await cdp('Page.reload');
  else if (action === 'scroll') {
    if (!Number.isInteger(args.delta) || Math.abs(args.delta) > 6000)
      throw Error('请提供滚动像素数');
    await cdp('Input.dispatchMouseEvent', {
      type: 'mouseWheel',
      x: 160,
      y: 160,
      deltaX: 0,
      deltaY: args.delta,
    });
  } else if (action === 'key') {
    if (!Object.hasOwn(keys, text)) throw Error('不支持该按键');
    for (const type of ['keyDown', 'keyUp'])
      await cdp('Input.dispatchKeyEvent', {
        type,
        key: text === 'Space' ? ' ' : text,
        code: text,
        windowsVirtualKeyCode: keys[text],
        ...(text === 'Enter' && type === 'keyDown' ? { text: '\r' } : {}),
      });
  } else if (action === 'screenshot') {
    const shot = await cdp('Page.captureScreenshot', {
      format: 'jpeg',
      quality: 60,
      captureBeyondViewport: false,
    });
    const prefix = 'data:image/jpeg;base64,';
    if (shot.data.length <= 700000) return prefix + shot.data;
    // Resize the captured frame locally without taking another screenshot.
    const bytes = Uint8Array.from(atob(shot.data), (c) => c.charCodeAt(0));
    const bitmap = await createImageBitmap(new Blob([bytes], { type: 'image/jpeg' }));
    try {
      for (
        let scale = Math.min(0.8, 1600 / bitmap.width);
        scale * bitmap.width >= 320;
        scale *= 0.7
      ) {
        const canvas = new OffscreenCanvas(
          Math.round(bitmap.width * scale),
          Math.max(1, Math.round(bitmap.height * scale)),
        );
        canvas.getContext('2d').drawImage(bitmap, 0, 0, canvas.width, canvas.height);
        const blob = await canvas.convertToBlob({ type: 'image/jpeg', quality: 0.7 });
        if (blob.size > 525000) continue;
        const data = new Uint8Array(await blob.arrayBuffer());
        let binary = '';
        for (let i = 0; i < data.length; i += 16384)
          binary += String.fromCharCode(...data.subarray(i, i + 16384));
        return prefix + btoa(binary);
      }
    } finally {
      bitmap.close();
    }
    throw Error('截图过大，请缩小浏览器窗口');
  } else {
    if (!['read', 'snapshot', 'click', 'hover', 'fill', 'select', 'drag'].includes(action))
      throw Error('不支持该操作');
    const { frameTree } = await cdp('Page.getFrameTree');
    if (!/^https?:\/\//i.test(frameTree.frame.url)) throw Error('仅可操作普通网页');
    const { executionContextId } = await cdp('Page.createIsolatedWorld', {
      frameId: frameTree.frame.id,
      worldName: 'atd-bridge',
    });
    const locate = async (ref) => {
      const params = [
        action,
        ref,
        action === 'read' ? (args.offset ?? 0) : text,
        crypto.randomUUID().slice(0, 8),
      ]
        .map((v) => JSON.stringify(v ?? ''))
        .join(',');
      const { result, exceptionDetails } = await cdp('Runtime.evaluate', {
        contextId: executionContextId,
        expression: '(' + inspectPage.toString() + ')(' + params + ')',
        returnByValue: true,
      });
      if (exceptionDetails)
        throw Error(
          exceptionDetails.exception?.description?.split('\n')[0] || '无法读取页面，请重新查看',
        );
      return result.value;
    };
    const point = await locate(target);
    if (action === 'read' || action === 'snapshot') return point;
    if (action === 'drag') {
      const end = await locate(args.to);
      const mouse = (type, pos, buttons) =>
        cdp('Input.dispatchMouseEvent', { type, ...pos, button: 'left', buttons, clickCount: 1 });
      await mouse('mouseMoved', point, 0);
      await mouse('mousePressed', point, 1);
      try {
        for (let i = 1; i <= 12; i++) {
          await mouse(
            'mouseMoved',
            {
              x: point.x + ((end.x - point.x) * i) / 12,
              y: point.y + ((end.y - point.y) * i) / 12,
            },
            1,
          );
        }
      } finally {
        await mouse('mouseReleased', end, 0);
      }
    }
    if (action === 'fill') {
      if (!text) throw Error('请输入非空文字');
      await cdp('Input.insertText', { text });
    } else if (action === 'click' || action === 'hover') {
      const { x, y } = point;
      await cdp('Input.dispatchMouseEvent', { type: 'mouseMoved', x, y });
      if (action === 'click')
        for (const type of ['mousePressed', 'mouseReleased'])
          await cdp('Input.dispatchMouseEvent', { type, x, y, button: 'left', clickCount: 1 });
    }
  }
  return { completed: action };
}
