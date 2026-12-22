import { debuggerCall, operate } from './page.js';

const owned = new Set();
let current = null;
let port = null;
let ready = false;
let problem = '';
let session = '';
const origin = 'com.junerdd.atd.windows';

function web(value) {
  const url = new URL(value);
  if (!['http:', 'https:'].includes(url.protocol) || url.username || url.password)
    throw Error('只支持普通 HTTP 或 HTTPS 页面');
  return url;
}

async function stop() {
  const ids = [...owned];
  owned.clear();
  current = null;
  const previous = port;
  port = null;
  ready = false;
  previous?.disconnect();
  await Promise.all(ids.map((tabId) => debuggerCall('detach', { tabId }).catch(() => {})));
  await chrome.action.setBadgeText({ text: '' });
}
function remove(tabId) {
  if (!owned.delete(tabId)) return;
  if (current === tabId) current = owned.values().next().value;
}
chrome.debugger.onDetach.addListener(({ tabId }) => remove(tabId));
chrome.tabs.onRemoved.addListener(remove);

async function connect() {
  if (port) return;
  const link = chrome.runtime.connectNative(origin);
  session = crypto.randomUUID();
  port = link;
  await new Promise((resolve, reject) => {
    const timer = setTimeout(() => reject(Error('连接超时，请检查 Windows 客户端安装。')), 5000);
    link.onDisconnect.addListener(() => {
      const error = chrome.runtime.lastError;
      if (port !== link) return;
      clearTimeout(timer);
      problem = error ? '无法连接，正在自动重试。若持续失败，请修复 Piu。' : '连接已断开';
      const wasConnected = ready;
      void stop().then(() => {
        if (wasConnected) void ensureConnected();
      });
      reject(Error(problem));
    });
    link.onMessage.addListener(async (msg) => {
      if (port !== link) return;
      if (msg.ready) {
        clearTimeout(timer);
        ready = true;
        clearTimeout(retryTimer);
        retryDelay = 2000;
        void chrome.alarms.clear('reconnect');
        problem = '';
        resolve();
        return;
      }
      if (!Number.isSafeInteger(msg.id)) return;
      let response;
      try {
        response = { id: msg.id, ok: true, result: await perform(msg) };
      } catch (error) {
        response = { id: msg.id, ok: false, error: String(error.message).slice(0, 420) };
      }
      if (port === link) {
        // Keep oversized tab lists or page output from terminating the native host.
        if (new TextEncoder().encode(JSON.stringify(response)).length > 960 * 1024)
          response = { id: msg.id, ok: false, error: '网页结果过大，请缩小读取范围' };
        link.postMessage(response);
        if (msg.disconnect && response.ok) await stop();
        if (msg.args?.action === 'close' && response.ok) await chrome.tabs.remove(msg.bound.tab);
      }
    });
    link.postMessage({ version: 1, session });
  }).catch(async (e) => {
    if (port === link) await stop();
    throw e;
  });
}
async function attach(tabId) {
  if (!owned.has(tabId)) {
    await debuggerCall('attach', { tabId }, '1.3');
    owned.add(tabId);
  }
  current = tabId;
  await chrome.action.setBadgeText({ text: 'ON' });
  await chrome.action.setBadgeBackgroundColor({ color: '#166446' });
}
async function pages() {
  return (await chrome.tabs.query({ url: ['http://*/*', 'https://*/*'] })).filter(
    (page) => !page.incognito && !page.discarded && !page.pendingUrl,
  );
}

async function context(action) {
  // Opening a URL must work even if the foreground tab cannot be inspected.
  if (['new_tab', 'new_window', 'tabs'].includes(action))
    return { session, tab: 0, document: 'browser', url: '浏览器' };
  const tabs = await pages();
  const focused = tabs.length ? await chrome.windows.getLastFocused() : null;
  const page =
    tabs.find((t) => t.active && t.windowId === focused?.id) ??
    tabs.find((t) => t.id === current) ??
    tabs.find((t) => t.active) ??
    tabs[0];
  if (!page) {
    throw Error('没有可操作的普通网页，请先用 new_tab 打开网址');
  }
  const tab = page.id;
  await attach(tab);
  const { frameTree } = await debuggerCall('sendCommand', { tabId: tab }, 'Page.getFrameTree');
  const frame = frameTree.frame;
  const url = web(frame.url);
  // A same-document route change can preserve the loader id. Bind approvals to
  // the full location without returning sensitive query strings to the model.
  const digest = await crypto.subtle.digest(
    'SHA-256',
    new TextEncoder().encode(url.href + (frame.urlFragment || '')),
  );
  const route = [...new Uint8Array(digest)].map((b) => b.toString(16).padStart(2, '0')).join('');
  return {
    session,
    tab,
    document: frame.loaderId + '-' + route,
    url: (url.origin + url.pathname).slice(0, 550),
  };
}
async function navigate(tabId, url) {
  const reply = await debuggerCall('sendCommand', { tabId }, 'Page.navigate', { url });
  if (reply.errorText) throw Error(reply.errorText);
  if (!reply.loaderId) return;
  const end = Date.now() + 5500;
  while (Date.now() < end && owned.has(tabId)) {
    const { frameTree } = await debuggerCall('sendCommand', { tabId }, 'Page.getFrameTree');
    if (frameTree.frame.loaderId === reply.loaderId) return;
    await new Promise((resolve) => setTimeout(resolve, 80));
  }
  throw Error('导航未确认，请检查当前网页');
}
async function perform(msg) {
  if (msg.status === true || msg.disconnect === true) return { count: owned.size };
  const state = await context(msg.action ?? msg.args?.action);
  if (msg.inspect === true) return state;
  if (!msg.bound || ['session', 'tab', 'document', 'url'].some((k) => state[k] !== msg.bound[k]))
    throw Error('当前页面有变化，请重新确认操作');
  const args = msg.args;
  const tab = state.tab;
  if (args.action === 'tabs') {
    return (await pages()).map((page) => ({
      tab: page.id,
      window: page.windowId,
      current: page.active,
      title: (page.title || '').slice(0, 200),
    }));
  }
  if (args.action === 'switch') {
    const target = (await pages()).find((t) => t.id === args.tab);
    if (!target) throw Error('此标签页不可用');
    await chrome.windows.update(target.windowId, { focused: true });
    await chrome.tabs.update(target.id, { active: true });
    current = target.id;
    return { tab: current };
  }
  if (args.action === 'new_tab' || args.action === 'new_window') {
    const url = web(args.url).href;
    const page =
      args.action === 'new_window'
        ? (await chrome.windows.create({ url: 'about:blank', focused: true })).tabs?.[0]
        : await chrome.tabs.create({ url: 'about:blank' });
    if (!page?.id) throw Error('未能获取新页面，请检查浏览器窗口');
    try {
      await attach(page.id);
      await navigate(page.id, url);
    } catch (error) {
      await chrome.tabs.remove(page.id).catch(() => {});
      throw error;
    }
    return { tab: page.id };
  }
  if (args.action === 'navigate') {
    await navigate(tab, web(args.url).href);
    return { navigating: true };
  }
  if (args.action === 'close') return { closing: tab };
  return operate(tab, args);
}

let retryTimer;
let retryDelay = 2000;
function retry() {
  clearTimeout(retryTimer);
  if (retryDelay < 30000) retryTimer = setTimeout(ensureConnected, retryDelay);
  retryDelay = Math.min(30000, retryDelay * 2);
  chrome.alarms.create('reconnect', { delayInMinutes: 1 });
}
async function ensureConnected() {
  try {
    await connect();
  } catch (error) {
    problem = error.message;
    retry();
  }
}
chrome.alarms.onAlarm.addListener((alarm) => {
  if (alarm.name === 'reconnect') void ensureConnected();
});
chrome.runtime.onStartup.addListener(ensureConnected);
chrome.runtime.onInstalled.addListener(ensureConnected);
chrome.runtime.onMessage.addListener((message, sender, reply) => {
  if (sender.id !== chrome.runtime.id || sender.url !== chrome.runtime.getURL('popup.html')) return;
  void ensureConnected().then(() => reply({ connected: ready, error: problem }));
  return true;
});
void ensureConnected();
