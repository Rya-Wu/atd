import { FlowEditor } from './flow-editor';
import { useBotWork } from './use-bot-work';
import { conversationTitle } from './conversation-title';
import { PreviewContext, inventory, htmlFile } from './preview-files';
import { PreviewPane } from './preview-pane';
import { updateActivity, markStopped } from './activity-state';
import { formatCode } from './format-code';
import { hasUnsavedDocument } from './document-state';
import { Sheet, SheetContent, SheetTitle, SheetDescription } from '@atd/ui/components/sheet';
import { Question } from './question';
import { endpoint } from './endpoint';
import { useTurnStream } from './use-turn-stream';
import { usePaste } from './paste';
import { WorkspacePicker } from './workspace-picker';
import { WindowBar } from './window';
import { Group, Panel, Separator as Split } from 'react-resizable-panels';
import {
  useMemo,
  useCallback,
  useState,
  useRef,
  useEffect,
  useEffectEvent,
  useLayoutEffect,
} from 'react';
import { TooltipProvider } from '@atd/ui/components/tooltip';
import { createRoot } from 'react-dom/client';
import { DocumentPane } from './document';
import { Panels, Sidebar } from './panels';
import { Composer } from './composer';
import { Approval, Transcript } from './transcript';
import { bridge, post } from './bridge';

import { useLocalShortcuts } from './shortcuts';
function paintBackground(value, commit = false) {
  post('opacity', '', { value, commit });
}

const base = { name: '自动分配', id: '' };
export function App() {
  const work = useBotWork();
  const [flows, setFlows] = useState([]);
  const [designer, design] = useState(undefined);
  const [raw, configText] = useState('{}'),
    [bots, updateBots] = useState([]),
    [jobs, recent] = useState([]),
    [task, select] = useState(''),
    [active, activate] = useState('');
  const [imageAdvice, advise] = useState(null);
  const [result, setResult] = useState(null);
  const [lines, setLines] = useState([]),
    [draft, setDraft] = useState(''),
    [activity, run] = useState(null),
    [info, notice] = useState(''),
    [approval, review] = useState('');
  const [modal, setModal] = useState(''),
    [railOpen, setRail] = useState(false),
    [popup, menu] = useState('');
  const [asset, setAsset] = useState(null);
  const listFiles = useCallback(() => inventory(lines), [lines]);
  const [doc, preview] = useState(false),
    [wide, enlarge] = useState(false),
    [width, measure] = useState(innerWidth),
    [sizes, setSizes] = useState(),
    [away, setAway] = useState(false);
  const [folder, setFolder] = useState(''),
    [files, attach] = useState([]),
    [page, setPage] = useState({ id: 0, name: '未命名文档.md', body: '', saved: '' }),
    [change, propose] = useState(null),
    [background, tint] = useState({ value: 0 });

  const [picking, pick] = useState('');
  const folderReply = useRef(null);
  const [collapsed, collapse] = useState({});
  const [spaces, setSpaces] = useState({ selected: '', items: [], hints: true });
  const [archivedJobs, setArchivedJobs] = useState([]);
  const [hint, setHint] = useState('');
  const suggestionFor = useRef('');
  const [progress, updateProgress] = useState(null);
  const [pendingNotes, showNotes] = useState([]);
  const waitingNotes = useRef([]);
  const submitting = useRef(null);
  function queueNotes(notes) {
    waitingNotes.current = notes;
    showNotes(notes);
    if (!notes.length) submitting.current = null;
  }
  function restoreNotes(failed) {
    const notes = waitingNotes.current;
    const index = failed ? notes.lastIndexOf(failed) : -1;
    const draftNotes = failed ? (index < 0 ? [] : [failed]) : notes;
    if (draftNotes.length) edit((old) => [...draftNotes, old].filter(Boolean).join('\n'));
    queueNotes(failed ? (index < 0 ? notes : notes.toSpliced(index, 1)) : []);
    submitting.current = null;
  }
  const [ocrState, recognition] = useState('');
  const [listing, list] = useState('');
  const [material, quote] = useState(null);
  const [returnTo, setReturn] = useState(null);
  const [picture, pictureFile] = useState(null);
  const [earlier, cursor] = useState('');
  const [owner, setOwner] = useState('');
  const [recovery, recover] = useState(null);
  const [failure, setFailure] = useState('');
  const [drawer, setDrawer] = useState(false);
  const [revision, setRevision] = useState(0);
  const [servers, setServers] = useState(null);
  const [clipboard, setClipboard] = useState(true);
  const [lastView, rememberView] = useState('compact');
  const busy = !!activity;
  const parked = useRef(new Map());
  const navigation = useRef(null);
  const [turnStates, setTurnStates] = useState({});
  const canPark =
    !!task && !!activity?.accepted && !activity.editing && !activity.detached && !approval;

  function markTurn(id, state) {
    setTurnStates((old) => {
      const next = { ...old };
      if (state) next[id] = state;
      else delete next[id];
      return next;
    });
  }
  function open(name) {
    if (name !== '快捷处理') pictureFile(null);
    setModal(name);
  }
  const slot = useRef(0),
    saving = useRef(null),
    scrollDelta = useRef(null),
    waitingImage = useRef(null),
    selectionSend = useRef(null),
    formatJob = useRef(null),
    latestQuick = useRef(0),
    ocrImage = useRef(null),
    pendingEdit = useRef(null),
    current = useRef(null),
    viewportRef = useRef(null),
    reading = useRef(0),
    input = useRef(),
    following = useRef(true),
    drafts = useRef(new Map());
  const [question, ask] = useState(null);
  const { delta, flush } = useTurnStream(setLines, propose);
  const [view, setView] = useState('launcher'),
    [quick, setQuick] = useState(0),
    [shortcuts, setShortcuts] = useState(null),
    [skills, setSkills] = useState([]),
    [userCommands, setUserCommands] = useState([]),
    [selection, setSelection] = useState('');
  const [selectedFile, setSelectedFile] = useState('');
  useLayoutEffect(() => paintBackground(background.value), [background, view]);
  const [context, setContext] = useState({ used: 0, limit: 0 });
  const {
    image,
    preview: setImage,
    paste,
    pasteFile,
    pasting,
    wait,
    active: media,
  } = usePaste({ busy, approval, notice, post, task });
  useEffect(() => {
    if (!image) return;
    if (pasting || revision === null || result || imageAdvice?.revision === revision) return;
    post('imageHint', '', { revision });
  }, [image, pasting, revision, result, imageAdvice]);
  const data = useMemo(() => JSON.parse(raw), [raw]),
    profile = data.profiles?.[data.selected],
    model = profile?.model || '选择模型';
  const route = data.connections?.[data.selected]?.id || data.selected || '';
  const draftKey = JSON.stringify([route, task, !!returnTo && !task]);
  const locked = !!owner && owner !== route;
  const dirty = hasUnsavedDocument(page, change);
  useEffect(() => post('documentDirty', '', { dirty }), [dirty]);
  const bot = bots.find((b) => b.id === active) || base,
    id = jobs.findIndex((j) => j[1] === task),
    rawTitle = jobs[id]?.[0] || archivedJobs.find((j) => j[1] === task)?.[0] || '新对话';
  const { title } = conversationTitle(rawTitle, task, spaces);
  const large = view === 'expand',
    launcher = view === 'launcher';
  const split = doc && !wide && width >= 660;
  const home = !task && !lines.length && !approval && !(busy && activity?.op === 'send');
  const small = !large || width < 640 || split;
  const blocked = busy || !!approval || pasting;
  const canBrowse = canPark || (!!approval && !busy && !pasting && !change);
  const denied = locked
    ? '此对话属于其他连接，仅可查看。切回原连接或新建对话后继续。'
    : !flows.some((f) => draft.trimStart().split(/\s/, 1)[0] === '/' + f.cmd) &&
        bot.id &&
        ((image && !bot.caps.includes('image')) || (files.length && !bot.caps.includes('files')))
      ? '此 Bot 无权读取当前附件。请移除附件、切换 Bot 或在管理 Bot 中授权。'
      : '';
  function startSpace(operation, id = '', value = '') {
    if (blocked) return;
    if (operation === 'rename') return spaceAction(operation, id, value);
    if (operation === 'delete') {
      return ask({
        title: '删除工作区「' + value + '」？',
        text: '对话将移入普通对话，归档状态不变。本机文件和目录会保留。',
        action: '删除',
        answer: (ok) => {
          if (ok) spaceAction(operation, id);
        },
      });
    }
    if (operation === 'add' && !value) return pick('recent');
    request('space', operation, { id, value }, () => {
      setDrawer(false);
      if (task || returnTo) move('');
      else input.current?.focus();
    });
  }
  function spaceAction(operation, id = '', value = '') {
    if (operation === 'add' && !value) return pick('settings');
    request('space', operation, { id, value });
  }
  function historyAction(operation, id, value = '') {
    request('historyEdit', operation, { id, value });
  }
  async function quickAction(action, language = 'auto') {
    if (blocked || current.current) return;
    notice('');
    if (action === 'format' && material) {
      const job = material;
      if (formatJob.current === job) return;
      formatJob.current = job;
      try {
        const text = await formatCode(job.text);
        if (formatJob.current !== job || current.current) return;
        setResult({ action, text });
        notice('');
      } catch (error) {
        if (formatJob.current === job) notice(error.message);
      } finally {
        if (formatJob.current === job) formatJob.current = null;
      }
      return;
    }
    if (action === 'ocr') {
      ocrImage.current = image;
      return post('ocr', '', { language });
    }
    if (action === 'cancelOcr') return post('cancelOcr');
    if (denied) return notice(denied);
    if (!profile?.model) return show('模型设置');
    if (files.length || folder) return notice('请移除其他附件后再使用快捷处理。');
    setResult({
      action,
      pending: true,
      picture: !!image,
      fromOcr: !!image && data.connections?.[data.selected]?.vision === false,
    });
    request('quickResult', action, {
      revision,
      task,
      config: raw,
      material: material?.text || '',
      hasImage: !!image,
    });
  }
  function clearProgress() {
    suggestionFor.current = '';
    setHint('');
    updateProgress(null);
    queueNotes([]);
    recognition('');
  }
  function dismissHint() {
    setHint('');
    suggestionFor.current = '';
  }
  function edit(value) {
    dismissHint();
    setDraft(value);
  }
  useLocalShortcuts({
    shortcuts,
    enabled: !picking && !modal && !popup && !question && !drawer,
    onAction(action) {
      if (document.querySelector('[role="dialog"][data-state="open"]')) return;
      if (action === 'toggle') {
        workspace(!large);
        return;
      }
      if (action === 'new') return go(-1);
      if (blocked && !canBrowse) return;
      if (!large) workspace(true);
      setRail(true);
      if (width < (doc ? 1024 : 640) || wide) setDrawer(true);
      requestAnimationFrame(() => document.getElementById('atd-search')?.focus());
    },
  });
  const workspace = useCallback(
    (value) => {
      setDrawer(false);
      setView(value ? 'expand' : 'compact');
      setRail(value);
      if (!value) {
        preview(false);
        enlarge(false);
      }
      menu('');
      post('window', value ? 'expand' : 'compact', { request: quick });
    },
    [quick],
  );
  function resumeView(sending = false) {
    if (sending) enlarge(false);
    workspace(doc || lastView === 'expand');
  }
  const openDocument = useCallback(() => {
    setAsset(null);
    if (!large) workspace(true);
    preview(true);
    enlarge(false);
  }, [large, workspace]);
  const viewAttachment = useCallback(
    (document) => {
      if (document.src || document.url || document.input || htmlFile(document)) {
        if (!large) workspace(true);
        setAsset((previous) => ({ ...document, sequence: (previous?.sequence ?? 0) + 1 }));
        preview(true);
        return;
      }
      if (page.original === document.body && page.originalName === document.name)
        return openDocument();
      if (page.name === document.name && page.body === document.body) return openDocument();
      function view() {
        propose(null);
        setPage((old) => ({
          id: old.id + 1,
          ...document,
          original: document.body,
          originalName: document.name,
          saved: document.body,
          reading: true,
        }));
        openDocument();
      }
      if (dirty)
        ask({
          title: '打开另一份文档？',
          text: '当前文档的未保存修改会丢失。',
          action: '放弃修改并打开',
          answer: (yes) => {
            if (yes) view();
          },
        });
      else view();
    },
    [page.name, page.body, page.original, page.originalName, dirty, openDocument, large, workspace],
  );
  function startSelection(text, source, file) {
    if (returnTo && !task && (draft || material || image || files.length || folder)) {
      ask({
        title: '替换当前临时任务？',
        text: '未发送的临时草稿和附件将被替换，原对话不受影响。',
        action: '替换',
        answer: (ok) => {
          if (ok) beginSelection(text, source, file);
        },
      });
    } else beginSelection(text, source, file);
  }
  function beginSelection(text, source, file) {
    const origin = returnTo || { task, view, doc, wide, route };
    move('', { temporary: true });
    setReturn(origin);
    edit(source || file ? '' : text);
    quote(source ? { label: '选区', text: source } : null);
    // Reading the selection alone only fills a draft. Submission belongs
    // to the explicit action and the material the user chose for it.
    selectionSend.current = text && (source || file) ? { text, picture: !!file, source } : null;
    if (file) waitingImage.current = file;
    input.current?.focus();
  }
  function resumeWork() {
    if (!returnTo || blocked) return;
    if (returnTo.route !== route) {
      const entry = Object.entries(data.connections || {}).find(([, c]) => c.id === returnTo.route);
      if (entry) {
        const key = entry[0];
        ask({
          title: '切回原连接？',
          text: '将切回「' + key + '」，返回原对话。不会发送任何内容。',
          action: '返回',
          answer: (ok) => {
            if (ok)
              request(
                'configure',
                JSON.stringify({
                  ...data,
                  selected: key,
                  local_only: endpoint(data.profiles[key].base_url)?.local ?? true,
                }),
                {},
                resumeOriginal,
              );
          },
        });
        return;
      }
      notice('原连接已移除或更新。原对话可在历史中查看。');
      return;
    }
    resumeOriginal();
  }
  function resumeOriginal() {
    move(returnTo.task, { returning: true, destination: returnTo.route });
    preview(returnTo.doc);
    enlarge(returnTo.wide);
    if (returnTo.view === 'launcher') {
      setView('launcher');
    } else workspace(returnTo.view === 'expand');
  }
  function applySelection(op, source = selection) {
    if (blocked) return;
    open('');
    if (op === 'chooseFile') return post('selectionFile');
    if (source === null) {
      post('region', op === 'captureSelection' ? 'inspect' : op);
      return;
    }
    const action = op === 'extract' ? (source ? 'summary' : 'ocr') : op;
    const markdown = source && /\.(md|markdown|mdown|mkd)$/i.test(selectedFile);
    startSelection(
      op === 'ask' ? '' : markdown && action === 'translate' ? 'translateMarkdown' : action,
      source,
      source ? null : picture,
    );
    setSelection('');
  }
  function rewrite(prompt, change) {
    if (blocked || locked) return;
    if (!profile?.model) return show('模型设置');
    const { start, end, source } = change;
    const selected = source.slice(start, end);
    request(
      'send',
      prompt,
      { task, config: raw, bot: bot.id, textOnly: true, material: selected },
      undefined,
      change,
    );
  }
  function documentPost(op, text, options) {
    if (op === 'save') saving.current = { id: page.id, body: text };
    if (op === 'document' && options?.dirty) {
      ask({
        title: '打开另一份文档？',
        text: '未保存的正文、修改意见和建议将被替换。',
        action: '打开',
        answer: (ok) => {
          if (ok) post(op, text, { ...options, confirmed: true });
        },
      });
    } else post(op, text, options);
  }

  useEffect(() => {
    if (!modal && !popup && (!wide || launcher) && !question) input.current?.focus();
  }, [task, modal, popup, wide, question, launcher, quick, result]);
  useEffect(() => {
    function shortcut(e) {
      if (
        e.defaultPrevented ||
        e.isComposing ||
        modal ||
        popup ||
        question ||
        document.querySelector(
          '[data-state=open][role=dialog],[data-state=open][role=listbox],[role=menu]',
        )
      )
        return;
      if (doc && !asset && !launcher && e.ctrlKey && !e.altKey && e.key.toLowerCase() === 's') {
        e.preventDefault();
        if (!blocked && change?.docId !== page.id) documentPost('save', page.body);
        return;
      }
      if (e.key === 'Escape') {
        if (
          approval ||
          !window.getSelection()?.isCollapsed ||
          e.target.selectionStart < e.target.selectionEnd
        )
          return;
        if (result && !result.pending) setResult(null);
        else if (doc && !launcher) {
          if (wide) enlarge(false);
          else preview(false);
        } else post('window', 'hide');
      }
    }
    window.addEventListener('keydown', shortcut);
    return () => window.removeEventListener('keydown', shortcut);
  });
  function bottom() {
    following.current = true;
    setAway(false);
    const viewport = viewportRef.current;
    if (viewport) viewport.scrollTop = viewport.scrollHeight;
  }
  function show(name) {
    if (designer !== undefined) return;
    if (
      blocked &&
      name !== '快捷键' &&
      name !== '设置' &&
      !(canBrowse && ['搜索对话', 'Bot'].includes(name))
    )
      return;
    setDrawer(false);
    setFailure('');
    open(name);
    notice('');
    menu('');
    if (name === '自动化') {
      list('');
      request('manage', 'automation panel {"op":"list"}');
    }
  }
  function request(op, text = '', options = {}, onSuccess, documentEdit) {
    if (current.current) return;
    if (op === 'send') {
      clearProgress();
      options.workspace = options.textOnly
        ? ''
        : task
          ? spaces.threads?.[task] || ''
          : spaces.selected;
    }
    if (
      op === 'manage' &&
      !options.confirmed &&
      /^(automation off$|flow remove |bot remove |skill remove |mcp remove )/.test(text)
    ) {
      ask({
        title: '确认删除？',
        text:
          text === 'automation off'
            ? '将删除全部自动化规则。'
            : text.replace(/^.*? remove /, '将删除 '),
        action: '删除',
        answer: (ok) => {
          if (ok) request(op, text, { confirmed: true }, onSuccess);
        },
      });
      return;
    }
    if (!bridge) {
      notice('此界面需从 Windows 客户端启动');
      return;
    }
    current.current = {
      op,
      text,
      workspace: options.workspace,
      onSuccess,
      resume: onSuccess === resumeOriginal,
      material: documentEdit ? { text: options.material } : op === 'send' ? material : null,
      draftKey,
      messages: [],
      attachments: !!(files.length || folder || image),
      // The host clears the draft before acknowledging the accepted turn.
      inputImage: op === 'send' && !documentEdit && !options.textOnly ? image : '',
      refs:
        op === 'send' && !documentEdit && !options.textOnly
          ? files.map((path) => path.split(/[\\/]/).at(-1))
          : [],
      bot: bot.id || 'Atd',
      selectedBot: options.bot ?? bot.id,
      model: profile?.model,
      answer: '',
      info: '',
      edit: op === 'decide' ? pendingEdit.current : documentEdit,
    };
    notice('');
    setFailure('');
    const editing = current.current.edit;
    if (editing) propose({ ...editing, phase: 'generating', after: '' });
    if (op === 'send' && !editing) {
      const req = current.current;
      req.originalDraft = draft;
      edit('');
      setLines((old) => [
        ...old,
        {
          role: 'user',
          text,
          material: req.material?.text,
          source: req.material?.source,
          refs: req.refs,
          pictures: req.inputImage ? [req.inputImage] : [],
          at: Date.now() / 1000,
          sending: true,
        },
      ]);
    }
    run({ op, editing: !!editing });
    post(op, text, options);
  }
  function resetUsage() {
    setContext({ used: 0, limit: 0 });
    setAway(false);
    following.current = true;
    reading.current = 0;
  }
  // A conversation and a new draft each belong to one destination. The host
  // retains the actual attachments in bounded slots, never accepting a path back.
  function move(next, { temporary = false, destination = route, returning = false } = {}) {
    const key = JSON.stringify([destination, next, temporary]);
    const saved = drafts.current.get(key);
    const stash =
      key !== draftKey && !(returnTo && !task) && (image || files.length || folder)
        ? ++slot.current
        : undefined;
    const options = { stash, resume: saved?.stash };
    // Keep the old conversation and its draft intact until the host accepts Open.
    function commit() {
      setResult(null);
      selectionSend.current = null;
      formatJob.current = null;
      ocrImage.current = null;
      drafts.current.delete(key);
      if (
        key !== draftKey &&
        !(returnTo && !task) &&
        (draft || material || active || image || files.length || folder)
      ) {
        drafts.current.set(draftKey, {
          draft: draft.trim() === '/new' ? '' : draft,
          material,
          active,
          stash,
        });
        if (drafts.current.size > 100) drafts.current.delete(drafts.current.keys().next().value);
      }
      if (!temporary) setReturn(null);
      setDrawer(false);
      if (!returning) {
        preview(false);
        setAsset(null);
        enlarge(false);
      }
      select(next);
      review('');
      if (next) markTurn(next, null);
      clearProgress();
      activate(saved?.active || '');
      edit(saved?.draft || '');
      quote(saved?.material || null);
      setOwner('');
      cursor('');
      setLines([]);
      open('');
      menu('');
      notice('');
      setFailure('');
      recover(null);
      resetUsage();
      if (!next) {
        setRevision(null);
        setImage('');
        attach([]);
        setFolder('');
      }
    }
    if (next) {
      setDrawer(false);
      open('');
      menu('');
      request('open', next, options, commit);
    } else {
      commit();
      post('new', '', options);
    }
    return saved;
  }

  function go(index, archiveIndex) {
    const next = (index === 'archive' ? archivedJobs[archiveIndex] : jobs[index])?.[1] || '';
    if (blocked) {
      if (canBrowse && next !== task && !navigation.current) {
        if (approval) {
          markTurn(task, '待审批');
          move(next);
          return;
        }
        navigation.current = { from: task, next };
        post('park', task);
      }
      return;
    }
    if (next && launcher) workspace(false);
    if (
      !next &&
      !task &&
      !returnTo &&
      ((draft && draft.trim() !== '/new') || material || image || files.length || folder)
    ) {
      ask({
        title: '清空当前草稿？',
        text: '尚未发送的文字、引用和附件将从输入框移除。',
        action: '清空',
        answer: (ok) => {
          if (ok) move('');
        },
      });
      return;
    }
    if (next && next === task) {
      open('');
      setDrawer(false);
      return;
    }
    move(next);
  }
  function restoreFailed() {
    if (!recovery || blocked) return;
    if (draft || material || files.length || image || folder) {
      notice('请先处理当前草稿和附件，再恢复上一条消息。');
      return;
    }
    if (recovery.attachments) {
      post('restoreFailed', '', { task });
      return;
    }
    restoreText();
  }
  function restoreText() {
    if (!recovery) return;
    edit(recovery.text);
    quote(recovery.material);
    activate(recovery.bot);
    recover(null);
    setFailure('');
    notice('');
    input.current?.focus();
  }
  function switchBot(b) {
    if (blocked) return;
    setDrawer(false);
    menu('');
    notice('');
    const required = b.model?.trim();
    if (required && required !== profile?.model) {
      const target = Object.keys(data.profiles || {}).find(
        (key) => data.profiles[key].model === required,
      );
      if (target) return switchModel(target, b);
      ask({
        title: '缺少 ' + required + ' 连接',
        text:
          '「' +
          b.name +
          '」限定了模型。可添加该模型，或在管理 Bot 中将限定模型 ID 留空以跟随当前连接。',
        action: '模型设置',
        other: '管理 Bot',
        answer: (ok) => {
          if (ok) show(ok === 'other' ? 'Bot' : '模型设置');
        },
      });
      return;
    }
    activate(b.id);
    open('');
    input.current?.focus();
  }
  function switchModel(key, nextBot) {
    if (blocked || key === data.selected) return;
    const p = data.profiles[key];
    const id = data.connections?.[key]?.id || key;
    const temporary = !!returnTo && !task;
    const saved = !temporary && drafts.current.get(JSON.stringify([id, '', false]));
    const next =
      nextBot ||
      (saved
        ? bots.find((b) => b.id === saved.active) || base
        : bot.model?.trim() && bot.model.trim() !== p.model
          ? base
          : bot);
    const save = () =>
      request(
        'configure',
        JSON.stringify({ ...data, selected: key, local_only: endpoint(p.base_url)?.local ?? true }),
        {},
        () => activate(next.id),
      );
    if (
      task ||
      nextBot ||
      next.id !== bot.id ||
      draft ||
      material ||
      image ||
      files.length ||
      folder
    )
      ask({
        title: '切换到 ' + p.model + '？',
        text:
          '连接地址 ' +
          p.base_url +
          '\n' +
          (task ? '当前会话保留在历史中。' : '') +
          (temporary
            ? '当前临时选区和附件将随你切换，按发送后才会提交。'
            : '草稿和附件只保留在原连接。') +
          '使用「' +
          next.name +
          '」。',
        action: '切换',
        answer: (ok) => {
          if (ok) save();
        },
      });
    else save();
  }
  function compact() {
    if (locked) return notice(denied);
    if (!task || blocked) return notice('请先打开需要压缩的对话');
    ask({
      title: '压缩对话上下文？',
      text:
        '使用当前连接 ' +
        model +
        ' 生成摘要，可能多次发送已保存的对话文字并消耗 token。后续对话将使用摘要，原始记录仍保留。',
      action: '生成摘要',
      answer: (ok) => {
        if (ok) {
          if (draft.trim() === '/compact') edit('');
          request('compact');
        }
      },
    });
  }
  function insertFlow(f) {
    design(undefined);
    open('');
    activate('');
    edit('/' + f.cmd + ' ' + draft.replace(/^\/[^\s]+(?:\s+|$)/, ''));
    input.current?.focus();
  }
  function steerMain(text) {
    if (!progress?.run || submitting.current) return false;
    submitting.current = text;
    queueNotes([...waitingNotes.current, text]);
    post('steer', text, { run: progress.run });
    return true;
  }
  function send() {
    if (result || (!draft.trim() && !image && !material) || blocked || denied) return;
    const command = draft.trim();
    const flow = flows.find((f) => command.split(/\s/, 1)[0] === '/' + f.cmd);
    if (flow && command === '/' + flow.cmd) return notice('请在 /' + flow.cmd + ' 后输入需求');
    if (command === '/compact') return compact();
    if (command === '/new') {
      if (task || returnTo) go(-1);
      else edit('');
      return;
    }
    if (command === '/skills') {
      edit('');
      return show('Skills');
    }
    if (command === '/') return input.current?.focus();
    if (command === '/goal') return notice('请在 /goal 后输入目标和验收条件');
    if (command === '/swarm') return notice('请在 /swarm 后输入任务');
    if (!profile?.model) return show('模型设置');
    if (!flow && bot.model?.trim() && bot.model.trim() !== profile.model) return switchBot(bot);
    following.current = true;
    request('send', draft.trim() ? draft : material ? '' : '请描述这张图片', {
      revision,
      task,
      material: material?.text || '',
      source: material?.source || '',
      config: raw,
      bot: flow ? '' : bot.id,
      hasImage: !!image,
    });
  }
  function configure(obj, key) {
    request('configure', JSON.stringify(obj), { key });
  }
  function beginQuick(v, req) {
    setResult(null);
    if (
      req &&
      ['quickResult', 'send', 'decide', 'resumeRun', 'open', 'earlier', 'compact'].includes(req.op)
    ) {
      req.detached = true;
      run((old) => ({ ...old, detached: true }));
      flush();
    }
    const stash = task && (image || files.length || folder) ? ++slot.current : undefined;
    if (task && (draft || material || active || stash))
      drafts.current.set(draftKey, { draft, material, active, stash });
    setDrawer(false);
    advise(null);
    pick('');
    latestQuick.current = v.request;
    setQuick(v.request);
    recognition('');
    if (!launcher) rememberView(view);
    menu('');
    open('');
    ask(null);
    setReturn(null);
    setOwner('');
    cursor('');
    setFailure('');
    recover(null);
    clearProgress();
    resetUsage();
    setLines([]);
    select('');
    activate('');
    review('');
    edit('');
    quote(null);
    waitingImage.current = null;
    selectionSend.current = null;
    formatJob.current = null;
    ocrImage.current = null;
    setImage('');
    attach([]);
    setFolder('');
    wait(false);
    setRevision(null);
    notice('');
    setView('launcher');
    post('new', '', { quick: v.request, stash });
  }
  const receive = useEffectEvent(({ data: v }) => {
    if (v.type === 'query') return;
    const req = current.current;
    if (
      req?.detached &&
      [
        'task',
        'approval',
        'progress',
        'activity',
        'swarm',
        'image',
        'context',
        'delta',
        'info',
        'conversation',
        'replay',
        'input_preview',
        'bot',
      ].includes(v.type)
    ) {
      if (v.type === 'task' && req.op === 'send')
        recent((a) =>
          a.some((j) => j[1] === v.id)
            ? a
            : [[req.text.slice(0, 42) || '新对话', v.id], ...a].slice(0, 100),
        );
      return;
    }
    switch (v.type) {
      case 'parked': {
        const target = navigation.current;
        navigation.current = null;
        if (!target || target.from !== v.id || task !== v.id) break;
        if (v.parked && req) {
          const append = flush();
          parked.current.set(task, {
            req,
            activity,
            lines: append ? append(lines) : lines,
            progress,
            context,
            owner,
            earlier,
            active,
            pendingNotes,
            submitting: submitting.current,
          });
          markTurn(task, '回复中');
          current.current = null;
          run(null);
        }
        if (target.quick) beginQuick(target.quick, current.current);
        else if (v.parked || (!req && !approval)) move(target.next);
        break;
      }
      case 'attached': {
        const turn = parked.current.get(v.id);
        if (!turn || req?.op !== 'open') break;
        parked.current.delete(v.id);
        req.onSuccess?.();
        current.current = turn.req;
        run(turn.activity);
        setLines(turn.lines);
        updateProgress(turn.progress);
        setContext(turn.context);
        setOwner(turn.owner);
        cursor(turn.earlier);
        activate(turn.active);
        queueNotes(turn.pendingNotes);
        submitting.current = turn.submitting;
        break;
      }
      case 'backgroundGraph':
        work.graph(v.id, JSON.parse(v.graph));
        break;
      case 'backgroundBot':
        work.update(v.id, { bot: v.name });
        break;
      case 'backgroundEnd':
        work.update(v.id, v.approval ? { pending: true } : null);
        parked.current.delete(v.id);
        markTurn(v.id, v.approval ? '待审批' : v.failed ? '未完成' : '已回复');
        break;
      case 'folders':
        folderReply.current?.(v);
        break;
      case 'imageHint':
        if (v.revision === revision && image) advise(v);
        break;
      case 'ocr':
        if (!['working', 'done'].includes(v.state)) ocrImage.current = null;
        recognition(v.state);
        if (v.text) notice(v.text);
        break;
      case 'catalog': {
        const catalog = JSON.parse(v.spaces);
        setSpaces(catalog);
        work.restore(catalog.pending || {});
        setTurnStates((old) => ({
          ...Object.fromEntries(Object.entries(old).filter(([, s]) => s !== '待审批')),
          ...Object.fromEntries(Object.keys(catalog.pending || {}).map((id) => [id, '待审批'])),
        }));
        recent(v.active.map(([id, name]) => [name, id]));
        setArchivedJobs(v.archived.map(([id, name]) => [name, id]));
        break;
      }
      case 'suggestion':
        if (
          spaces.hints &&
          suggestionFor.current === v.run &&
          v.task === task &&
          !draft &&
          !image &&
          !material &&
          !files.length &&
          !folder &&
          !req &&
          !approval &&
          !locked
        )
          setHint(v.text);
        break;
      case 'progress':
        if (v.state === 'workerQueued' || v.state === 'workerRejected') {
          const [id, worker] = v.run.split(':worker:');
          updateProgress((old) =>
            old?.run === id
              ? { ...old, workerNotices: { ...old.workerNotices, [worker]: v } }
              : old,
          );
          if (progress?.run === id) notice(v.text);
          break;
        }
        if (v.state === 'rejected' && v.run && progress?.run !== v.run) break;
        if (v.state === 'rejected') {
          restoreNotes(submitting.current);
          notice(v.text);
          break;
        }
        if (v.state === 'applied') {
          const index = waitingNotes.current.indexOf(v.text);
          if (index >= 0) queueNotes(waitingNotes.current.toSpliced(index, 1));
          flush();
          setLines((a) => [
            ...a.filter((x) => !x.streaming),
            { role: 'user', text: v.text, at: Date.now() / 1000 },
          ]);
          break;
        }
        if (v.state === 'queued') {
          if (submitting.current === v.text && progress?.run === v.run) submitting.current = null;
          break;
        }
        if (v.state === 'replace') {
          flush();
          if (req) {
            req.answer = '';
            req.pictures = [];
          }
          setLines((a) => a.filter((x) => !x.streaming));
        } else {
          if (req) req.run = v.run;
          updateProgress((old) =>
            v.state === 'running' && old?.run === v.run && old.workerNotices
              ? { ...v, workerNotices: old.workerNotices }
              : v,
          );
          if (v.state === 'done') notice('');
        }
        if (v.text) notice(v.text);
        break;
      case 'activity': {
        if (!req) break;
        if (req.op === 'earlier' || req.op === 'open')
          req.messages = updateActivity(req.messages, v);
        else {
          flush();
          setLines((old) => {
            const tail = old.at(-1);
            return tail?.streaming
              ? [...updateActivity(old.slice(0, -1), v), tail]
              : updateActivity(old, v);
          });
        }
        break;
      }
      case 'swarm': {
        const graph = JSON.parse(v.graph);
        if (req?.op !== 'open' && req?.op !== 'earlier') work.graph(req?.task || task, graph);
        if (req?.op === 'open' || req?.op === 'earlier') req.messages.push({ graph });
        else
          setLines((old) => {
            const i = old.findIndex(
              (m) => m.graph && (graph.id ? m.graph.id === graph.id : m.graph.phase !== 'done'),
            );
            return i < 0 ? [...old, { graph }] : old.with(i, { graph });
          });
        break;
      }
      case 'shortcuts':
        setShortcuts(v);
        break;
      case 'quick': {
        if (v.request === quick && quick) break;
        if (canPark) {
          const waiting = !!navigation.current;
          navigation.current = { from: task, quick: v };
          if (!waiting) post('park', task);
        } else beginQuick(v, req);
        break;
      }
      case 'servers':
        setServers(v.names);
        break;
      case 'skills':
        setSkills(v.names);
        setUserCommands(v.commands || []);
        break;
      case 'context':
        setContext(v);
        break;
      case 'bot':
        if (req) req.bot = v.name || 'Atd';
        work.update(req?.task || task, { bot: v.name });
        break;
      case 'attachmentImage':
        pasteFile({ ...v, type: 'fileImage' });
        break;
      case 'selectionMenu':
      case 'fileImage':
        if (
          (modal && !['快捷处理', '快捷键', '搜索对话'].includes(modal)) ||
          question ||
          approval ||
          pasting ||
          (req && req.op !== 'workspace')
        ) {
          notice('当前任务完成后可重试快捷处理。');
          break;
        }
        setDrawer(false);
        pictureFile(v.type === 'fileImage' ? v : null);
        setSelectedFile(v.name || '');
        setSelection(v.type === 'fileImage' ? '' : v.text || null);
        notice(v.multiple ? '多帧图片将处理第一帧。' : '');
        menu('');
        open('快捷处理');
        break;
      case 'regionReady':
        if (v.text === 'inspect') {
          pictureFile({
            type: 'fileImage',
            mime: 'image/png',
            name: '框选图片.png',
            data: v.image.split(',').at(-1),
          });
          setSelection('');
          open('快捷处理');
          break;
        }
        startSelection(v.text === 'extract' ? 'ocr' : v.text, '', {
          type: 'fileImage',
          data: v.image,
          mime: 'image/png',
          name: '截图.png',
        });
        break;
      case 'contextAction':
        startSelection(v.text, '');
        break;
      case 'dismiss':
        ask(null);
        break;
      case 'ask':
        ask({ ...v, answer: (answer) => post('answer', '', { id: v.id, answer }) });
        break;
      case 'assistReady':
        post('assistReady');
        break;
      case 'clipboardSetting':
        setClipboard(v.enabled);
        break;
      case 'clipboard':
        if (
          clipboard &&
          !pasting &&
          (!req || req.detached || req.op === 'workspace') &&
          v.request === latestQuick.current &&
          !draft &&
          !material &&
          (!returnTo || !!task) &&
          !image &&
          !files.length &&
          !folder &&
          !modal &&
          !question &&
          !approval &&
          !locked
        ) {
          if (v.image) {
            setImage(v.image);
            wait(true);
            post('paste', v.image);
          } else if (v.text?.trim()) quote({ label: '剪贴板', text: v.text, source: v.source });
        }
        break;
      case 'popupSide':
        document.documentElement.toggleAttribute('data-menu-below', v.below);
        break;
      case 'focus':
        if (!document.querySelector('[role=dialog]')) input.current?.focus();
        break;
      case 'pasteDone':
        if (v.quick !== latestQuick.current) break;
        setRevision(v.revision);
        if (!v.ok) {
          selectionSend.current = null;
          setImage('');
        }
        wait(false);
        break;
      case 'notice':
        notice(v.text);
        break;
      case 'opacity':
        tint({ value: v.value, unavailable: v.unavailable });
        break;
      case 'automationHistory':
        recent(v.entries.map(([key, name]) => [name, key]));
        break;
      case 'workspace':
        setClipboard(v.clipboard !== false);
        configText(v.config);
        recent(v.entries.map(([key, name]) => [name, key]));
        setFlows(JSON.parse(v.flows || '[]'));
        updateBots(JSON.parse(v.bots).map((b) => ({ ...b, id: b.name })));
        if (!background.unavailable) tint({ value: v.opacity ?? 0 });
        break;
      case 'conversation':
        if (req) {
          req.cursor = v.before;
          req.owner = v.profile;
        }
        break;
      case 'input_preview': {
        const add = (line) => ({ ...line, previews: { ...line.previews, [v.index]: v.body } });
        if (req?.op === 'open' || req?.op === 'earlier') {
          const last = req.messages.at(-1);
          if (last?.role === 'user') req.messages[req.messages.length - 1] = add(last);
        } else if (req?.op === 'send') {
          setLines((old) => {
            const i = old.findLastIndex((line) => line.role === 'user');
            return i < 0 ? old : old.with(i, add(old[i]));
          });
        }
        break;
      }
      case 'replay':
        if (req) req.messages.push(v);
        break;
      case 'task':
        if (req?.op === 'open') req.onSuccess?.();
        select(v.id);
        if (req) req.task = v.id;
        if (req?.op === 'decide' || req?.op === 'resumeRun') {
          req.accepted = true;
          run({ op: req.op, editing: !!req.edit, accepted: true });
        }
        if (req?.op === 'decide') {
          work.update(v.id, { pending: false });
          markTurn(v.id, null);
        }
        if (req?.op === 'send') {
          work.update(v.id, { task: req.text, bot: req.selectedBot, workers: [], pending: false });
          req.accepted = true;
          run({ op: req.op, editing: !!req.edit, accepted: true });
          if (launcher) resumeView(true);
          if (!req.edit)
            setSpaces((prev) => ({ ...prev, threads: { ...prev.threads, [v.id]: req.workspace } }));
          drafts.current.delete(req.draftKey);
          setOwner(route);
          recover(null);
          const display = req.edit ? [page.name, req.edit.note].join(' · ') : req.text;
          const pictures = req.inputImage ? [req.inputImage] : [];
          setLines((a) => [
            ...a.filter((line) => !line.sending),
            {
              role: 'user',
              text: display,
              material: req.edit ? '' : req.material?.text,
              source: req.material?.source,
              refs: req.refs,
              pictures,
              at: Date.now() / 1000,
            },
          ]);
          if (!req.edit) {
            quote(null);
          }
          recent((a) =>
            a.some((j) => j[1] === v.id) ? a : [[display.slice(0, 42), v.id], ...a].slice(0, 100),
          );
        }
        break;
      case 'restored':
        restoreText();
        break;
      case 'files':
        if (v.quick !== latestQuick.current) break;
        advise(null);
        if (v.image || v.paths.length || v.folder) dismissHint();
        setRevision(v.revision);
        setFolder(v.folder || '');
        attach(v.paths);
        if (v.image || !media.current.pasting) setImage(v.image || '');
        break;
      case 'selection':
        dismissHint();
        if (v.label === '截图识字' && v.text && (!blocked || req?.detached) && !locked) {
          if (image) {
            post('removeImage');
            setImage('');
          }
          const local = ocrImage.current;
          ocrImage.current = null;
          if (local && local === image) {
            setResult({ action: 'ocr', text: v.text });
            notice('');
            break;
          }
          quote({ label: v.label, text: [material?.text, v.text].filter(Boolean).join('\n') });
          notice('已提取图片文字');
          break;
        }
        if (blocked || question || modal || locked) {
          notice('请先完成当前操作，再读取选区。');
        } else if (v.text && (draft || material || image || files.length || folder)) {
          startSelection('', v.text);
        } else if (v.text) {
          quote({ label: v.label || '选区', text: v.text });
        }
        break;
      case 'automation':
        show('自动化');
        break;
      case 'document':
        openDocument();
        setPage((p) => {
          const body = v.body.replace(/\r\n?/g, '\n');
          return { id: p.id + 1, name: v.name, body, saved: body };
        });
        propose(null);
        preview(true);
        break;
      case 'saved':
        setPage((p) =>
          p.id === saving.current?.id ? { ...p, name: v.name, saved: saving.current.body } : p,
        );
        notice('已另存为 ' + v.name);
        break;
      case 'approval':
        dismissHint();
        if (v.description) updateProgress(null);
        if (launcher && v.description) resumeView(true);
        review(v.description);
        if (v.description) {
          markTurn(req?.task || task, '待审批');
          work.update(req?.task || task, { pending: true });
        }
        if (req) req.pending = !!v.description;
        break;
      case 'info':
        if (req) req.info = v.text;
        if (req?.op === 'quickResult') break;
        if (
          req?.op === 'probe' ||
          req?.op === 'open' ||
          req?.text.startsWith('skill show ') ||
          req?.text === 'skill preview'
        )
          break;
        notice(v.text.startsWith('[') || v.text.startsWith('{') ? '' : v.text);
        break;
      case 'image': {
        if (!req) break;
        if (req.op === 'earlier' || req.op === 'open') {
          const last = req.messages.at(-1);
          if (last?.role === 'user' || last?.role === 'assistant')
            last.pictures = [...(last.pictures || []), v.data];
        } else {
          req.pictures = [...(req.pictures || []), v.data];
          if (req.op !== 'quickResult') delta(req, '');
        }
        break;
      }
      case 'delta': {
        if (!req) break;
        delta(req, v.text);
        break;
      }
      case 'finished':
        if (req) req.ok = v.outcome === 'completed';
        break;
      case 'end':
        if (req?.task && req.accepted && !req.pending) work.update(req.task, null);
        flush();
        run(null);
        current.current = null;
        if (req?.op === 'send' && !req.accepted && !req.edit && !req.detached) {
          setLines((old) => old.filter((line) => !line.sending));
          edit((old) => old || req.originalDraft);
        }
        if (req?.text === 'skill preview' && v.cancelled) break;
        if (req?.detached) {
          if (req.edit) propose(null);
          pendingEdit.current = null;
          break;
        }
        if (req?.op === 'quickResult') {
          if (v.stopped) setResult(null);
          else if (!req.ok || v.error)
            setResult({
              action: req.text,
              picture: !!image,
              error: v.error || req.info || '处理失败，请重试。',
            });
          else
            setResult({
              action: req.text,
              text: req.text === 'image' ? '' : req.info,
              pictures: req.pictures,
              fromOcr: result?.fromOcr,
              picture: !!image,
            });
          break;
        }
        setLines((a) =>
          a.at(-1)?.streaming
            ? [
                ...a.slice(0, -1),
                {
                  ...a.at(-1),
                  finishedAt: Date.now() / 1000,
                  streaming: false,
                  stopped: v.stopped,
                },
              ]
            : a,
        );
        if (!req?.ok || v.error || v.stopped) {
          if (req?.edit) propose(null);
          if (req?.run) {
            restoreNotes();
            updateProgress(null);
          }
          setLines(markStopped);
          if (v.stopped || req?.run)
            setLines((a) =>
              a.map((m) =>
                m.graph && m.graph.phase !== 'done' && (!m.graph.run || m.graph.run === req?.run)
                  ? { graph: { ...m.graph, phase: v.stopped ? 'stopped' : 'error' } }
                  : m,
              ),
            );
          const reason = v.stopped ? '已停止生成' : v.error || req?.info || '操作失败';
          if (req?.op === 'send' && req.accepted && !req.edit) {
            recover({
              text: req.text,
              material: req.material,
              bot: req.selectedBot,
              attachments: req.attachments,
              reason,
            });
            notice('');
          } else {
            setFailure(reason);
            notice(reason);
          }
          break;
        }
        if (
          req.task &&
          !req.pending &&
          spaces.hints &&
          !req.edit &&
          ['send', 'decide', 'resumeRun'].includes(req.op) &&
          /[?？]\s*$/.test(req.answer)
        ) {
          suggestionFor.current = req.run;
          post('suggest', '', { profile: route, run: req.run });
        }
        if (req.op === 'open' || req.op === 'earlier') {
          if (req.op === 'earlier' && viewportRef.current) {
            const t = viewportRef.current;
            scrollDelta.current = t.scrollHeight - t.scrollTop;
          }
          cursor(req.cursor || '');
          setOwner(req.owner || '');
          if (req.messages.length) setLines((a) => [...req.messages, ...a]);
          if (
            req.op === 'open' &&
            ['failed', 'interrupted', 'verify effect before retry'].includes(req.info)
          )
            notice('上次任务未完成，请先核对已经执行的操作。');
        }
        if (req.op === 'space') req.onSuccess?.();
        if (req.op === 'compact') notice(req.info || '已压缩，原始对话保留');
        if (req.op === 'models') {
          const ids = JSON.parse(req.info);
          req.onSuccess(ids);
          notice('已获取 ' + ids.length + ' 个模型');
        }
        if (req.op === 'probe') {
          const result = JSON.parse(req.info);
          notice('');
          req.onSuccess(result);
        }
        if (req.op === 'configure') {
          const next = JSON.parse(req.info);
          const selected = next.profiles[next.selected];
          const destination = next.connections?.[next.selected]?.id || next.selected;
          const changed = route !== destination;
          configText(req.info);
          open('');
          const limit = next.connections?.[next.selected]?.detected_limit;
          notice(
            limit && !req.onSuccess ? '上下文最大长度 · ' + limit.toLocaleString() + ' tokens' : '',
          );
          const returning = req.onSuccess && returnTo?.route === destination && req.resume;
          const carrySelection = returnTo && !task;
          let restored;
          if (!returning && changed && (profile?.model || task) && !carrySelection) {
            restored = move('', { destination });
          }
          if (req.onSuccess) req.onSuccess();
          else if (!restored && bot.model?.trim() && bot.model.trim() !== selected.model)
            activate('');
          setContext((old) => ({
            used: changed ? 0 : old.used,
            limit: selected.context_limit || 8192,
            trimmed: !changed && old.trimmed,
          }));
        }
        if (req.op === 'manage') {
          if (req.text.startsWith('mcp ')) {
            list(req.info);
            req.onSuccess?.(JSON.parse(req.info));
            notice('');
          } else if (req.text.startsWith('skill show ') || req.text === 'skill preview') {
            req.onSuccess(JSON.parse(req.info));
            notice('');
          } else if (req.text.startsWith('skill ')) {
            req.onSuccess?.();
            notice(req.text.startsWith('skill remove ') ? '已删除 SKILL' : '已保存 SKILL');
          } else if (req.text.startsWith('flow ')) {
            setFlows(JSON.parse(req.info));
            req.onSuccess?.();
            notice(req.text.startsWith('flow save ') ? '已保存协作，请输入本次需求' : '已删除协作');
          } else if (req.text.startsWith('bot ')) {
            const nextBots = JSON.parse(req.info).map((b) => ({ ...b, id: b.name }));
            updateBots(nextBots);
            req.onSuccess?.(nextBots);
            if (!nextBots.some((b) => b.id === active)) activate('');
            notice('已更新 Bot');
          } else if (req.text.startsWith('automation panel ')) {
            list(req.info);
            req.onSuccess?.();
            notice('');
          }
        }
        pendingEdit.current = req.pending ? req.edit : null;
        if (req.edit && page.id === req.edit.docId) {
          if (req.pending || !req.answer.trim()) {
            propose(null);
            if (!req.pending) notice('未生成可用的修改建议。');
          } else {
            propose({ ...req.edit, phase: 'ready', after: req.answer.replace(/\r\n?/g, '\n') });
            if (!doc) notice('改写建议已就绪，打开文档查看。');
          }
        }
        break;
    }
  });
  const bootstrap = useEffectEvent(() => request('workspace'));
  useEffect(() => {
    const resize = () => {
      measure(innerWidth);
      if (innerWidth < 660 && !document.querySelector('[data-launcher]')) enlarge(false);
    };
    const consumed = () => post('clipboardUsed');
    const copied = () => setTimeout(consumed, 0);
    document.addEventListener('copy', copied);
    document.addEventListener('cut', copied);
    document.addEventListener('paste', consumed);
    bridge?.addEventListener('message', receive);
    window.addEventListener('resize', resize);
    if (bridge) {
      bootstrap();
      window.atdMounted = true;
    }
    return () => {
      document.removeEventListener('paste', consumed);
      document.removeEventListener('copy', copied);
      document.removeEventListener('cut', copied);
      bridge?.removeEventListener('message', receive);
      window.removeEventListener('resize', resize);
    };
  }, []);
  useLayoutEffect(() => {
    if (scrollDelta.current !== null && viewportRef.current) {
      const t = viewportRef.current;
      t.scrollTop = t.scrollHeight - scrollDelta.current;
      scrollDelta.current = null;
    } else if (following.current && !launcher) bottom();
  }, [lines, launcher]);
  // The launcher unmounts the conversation. Restore the reader's position
  // after the native resize, including when a document changes the split.
  useLayoutEffect(() => {
    const viewport = viewportRef.current;
    if (!viewport || launcher) return;
    function restore() {
      if (viewport.clientHeight) {
        viewport.scrollTop = following.current ? viewport.scrollHeight : reading.current;
      }
    }
    restore();
    const observer = new ResizeObserver(restore);
    observer.observe(viewport);
    // Image decoding and wrapping change the content height after React has painted.
    const transcript = viewport.querySelector('[data-reading]');
    if (transcript) observer.observe(transcript);
    return () => observer.disconnect();
  }, [launcher, doc, split, home, task]);
  useEffect(() => {
    if (!blocked && waitingImage.current) {
      const pending = waitingImage.current;
      waitingImage.current = null;
      pasteFile(pending, () => {
        selectionSend.current = null;
      });
    }
  }, [blocked, modal, pasteFile]);
  const submitSelection = useEffectEvent((action) => quickAction(action));
  useEffect(() => {
    const pending = selectionSend.current;
    if (!pending || blocked || revision === null || current.current) return;
    if (draft) {
      selectionSend.current = null;
      return;
    }
    if (pending.picture ? !image : pending.source !== material?.text) {
      if (!pending.picture) selectionSend.current = null;
      return;
    }
    selectionSend.current = null;
    submitSelection(pending.text);
  }, [blocked, revision, draft, image, material]);
  useEffect(() => {
    if (formatJob.current !== material) formatJob.current = null;
  }, [material]);
  const composer = (
    <Composer
      {...{
        launcher,
        viewAttachment,
        quick,
        question,
        material,
        quote,
        returnTo,
        hint,
        ocrState,
        quickAction,
        imageHint: imageAdvice?.revision === revision ? imageAdvice.text : '',
        result,
        dismissResult: () => setResult(null),
        pendingNotes,
        acceptHint: () => {
          edit(hint);
          setHint('');
        },
        rejectHint: dismissHint,
        canSteer:
          !lines.some((m) => m.graph?.flow && m.graph.run === progress?.run) &&
          busy &&
          progress?.state === 'running' &&
          !activity?.editing &&
          !approval &&
          !!task,
        onSteer: (text) => {
          if (steerMain(text)) edit('');
        },
        canResume: !!task || doc || lastView === 'expand',
        resumeView,
        folder,
        opening: activity?.op === 'open',
        detached: activity?.detached,
        loadingWorkspace: activity?.op === 'workspace',
        resumeWork,
        revision,
        title,
        locked,
        failure,
        generating:
          !activity?.detached &&
          (activity?.accepted || ['decide', 'resumeRun'].includes(activity?.op)),
        away,
        bottom,
        info,
        modal,
        image,
        setImage,
        paste,
        input,
        notice,
        send,
        home,
        busy,
        pasting,
        approval,
        denied,
        popup,
        menu,
        blocked,
        bot,
        switchBot,
        resetBot: () => switchBot(base),
        model,
        data,
        switchModel,
        task,
        context: locked && context.limit ? { ...context, historical: true } : context,
        compact,
        show,
        go,
        skills,
        flows,
        userCommands,
        edit,
        draft,
        large,
        workspace,
        post,
        small,
      }}
      files={folder ? [...files, folder] : files}
      bots={[base, ...bots]}
      restoreDocument={(!doc || asset) && dirty ? openDocument : null}
    />
  );
  const previews = useMemo(
    () => ({ listFiles, open: viewAttachment, page, openDocument }),
    [listFiles, viewAttachment, page, openDocument],
  );
  return (
    <PreviewContext.Provider value={previews}>
      <div
        data-window={view}
        onPointerDownCapture={(event) => {
          if (event.button !== 0) return;
          if (launcher) {
            const el = event.target;
            if (
              !modal &&
              !popup &&
              !question &&
              (el.matches('[data-launcher], [data-window]') || el.closest('[data-drag-handle]')) &&
              !el.closest('button,input,textarea,[role="button"]')
            ) {
              event.preventDefault();
              post('window', 'drag');
            }
            return;
          }
          const { clientX: x, clientY: y } = event;
          if (Math.min(x, y, innerWidth - x, innerHeight - y) < 5) {
            post('window', 'resize');
          }
        }}
        className="flex h-screen flex-col overflow-hidden font-sans text-foreground"
      >
        {launcher ? (
          composer
        ) : (
          <WindowBar
            key={view}
            {...{ post, title, large, workspace, background, tint, paintBackground }}
            toggleRail={() =>
              width < (doc ? 1024 : 640) || wide ? setDrawer(true) : setRail(!railOpen)
            }
          />
        )}
        {(!launcher || doc) && (
          <div
            id="workarea"
            className={
              launcher
                ? 'hidden'
                : 'flex min-h-0 flex-1 overflow-hidden motion-safe:animate-in motion-safe:duration-150 motion-safe:ease-out motion-safe:fade-in-75 motion-safe:slide-in-from-bottom-1'
            }
          >
            {railOpen && !wide && width >= (doc ? 1024 : 640) && (
              <Sidebar
                {...{
                  spaces,
                  collapsed,
                  collapse,
                  startSpace,
                  jobs,
                  archivedJobs,
                  historyAction,
                  canBrowse,
                  turnStates: approval && task ? { ...turnStates, [task]: '待审批' } : turnStates,
                  id,
                  go,
                  blocked,
                  show,
                }}
              />
            )}
            <Group
              className="min-w-0 flex-1"
              defaultLayout={split ? sizes : undefined}
              onLayoutChanged={(v) => {
                if (v.chat && v.page) setSizes(v);
              }}
            >
              {(!doc || split) && (
                <Panel id="chat" minSize={split ? 310 : 0}>
                  <main className="flex h-full min-w-0 flex-col">
                    <Transcript
                      task={task}
                      runningBot={work.tasks[task]?.bot}
                      onMainSteer={steerMain}
                      {...{
                        home,
                        lines,
                        busy,
                        approval,
                        request,
                        viewportRef,
                        onRead: ({ currentTarget: t }) => {
                          if (!t.clientHeight) return;
                          reading.current = t.scrollTop;
                          following.current = t.scrollHeight - t.clientHeight - t.scrollTop < 48;
                          setAway(!following.current);
                        },
                        post,
                        workspace,
                        large,
                        bot,
                        bots,
                        viewAttachment,
                        notice,
                      }}
                      earlier={earlier}
                      locked={locked}
                      recovery={recovery}
                      restoreFailed={restoreFailed}
                      operation={
                        activity?.op === 'send' && !activity.accepted ? 'sending' : activity?.op
                      }
                      progress={progress}
                      resumeRun={() => {
                        recover(null);
                        request('resumeRun', task);
                      }}
                    />
                    {!launcher && composer}
                  </main>
                </Panel>
              )}
              {split && (
                <Split
                  aria-label="调整文档宽度"
                  className="w-px bg-border transition-colors hover:bg-ring focus-visible:bg-ring"
                />
              )}
              {doc && (
                <Panel id="page" minSize={split ? 310 : 0}>
                  {asset ? (
                    <PreviewPane
                      key={asset.sequence}
                      file={asset}
                      wide={wide}
                      enlarge={enlarge}
                      canSplit={width >= 660}
                      close={() => {
                        enlarge(false);
                        preview(false);
                      }}
                    >
                      {!!approval && !split && (
                        <Approval {...{ approval, busy, locked, request }} />
                      )}
                    </PreviewPane>
                  ) : (
                    <DocumentPane
                      {...{
                        page,
                        setPage,
                        wide,
                        enlarge,
                        preview,
                        post: documentPost,
                        change,
                        propose,
                      }}
                      busy={blocked}
                      locked={locked}
                      comment={rewrite}
                      visible={!launcher && !modal && !question && !drawer}
                      canSplit={width >= 660}
                      onNew={() => {
                        move('');
                        preview(true);
                      }}
                      feedback={
                        !split && {
                          text: info,
                          error: failure && info === failure,
                          generating: ['send', 'decide'].includes(activity?.op),
                          edit: activity?.editing,
                          stop: () => post('stop'),
                        }
                      }
                    >
                      {!!approval && !split && (
                        <Approval {...{ approval, busy, locked, request }} />
                      )}
                    </DocumentPane>
                  )}
                </Panel>
              )}
            </Group>
          </div>
        )}
        <Sheet open={drawer} onOpenChange={setDrawer}>
          <SheetContent
            side="left"
            className="w-56 gap-0 bg-sidebar p-0"
            overlayClassName="bg-foreground/15"
          >
            <SheetTitle className="sr-only">工作台导航</SheetTitle>
            <SheetDescription className="sr-only">切换会话、Bot 和设置</SheetDescription>
            <Sidebar
              {...{
                spaces,
                collapsed,
                collapse,
                startSpace,
                jobs,
                archivedJobs,
                historyAction,
                canBrowse,
                turnStates: approval && task ? { ...turnStates, [task]: '待审批' } : turnStates,
                id,
                go,
                blocked,
                show,
              }}
            />
          </SheetContent>
        </Sheet>
        {picking && (
          <WorkspacePicker
            ref={folderReply}
            spaces={spaces}
            close={() => pick('')}
            choose={(path) => {
              pick('');
              if (picking === 'recent') startSpace('add', '', path);
              else spaceAction('add', '', path);
            }}
          />
        )}
        <Question question={question} close={() => ask(null)} />
        {designer !== undefined && (
          <FlowEditor
            initial={designer}
            bots={bots}
            busy={busy}
            error={failure}
            onClose={() => {
              design(undefined);
              open('Bot');
            }}
            onSave={(flow) =>
              request(
                'manage',
                'flow save ' + JSON.stringify({ previous: designer?.cmd || '', flow }),
                {},
                () => insertFlow(flow),
              )
            }
          />
        )}
        <Panels
          {...{
            launcher,
            switchBot,
            botWork: {
              flows,
              insertFlow,
              editFlow: (f) => {
                open('');
                setFailure('');
                design(f);
              },
              tasks: Object.fromEntries(
                Object.entries(work.tasks).map(([key, t]) => [
                  key,
                  {
                    ...t,
                    title: [...jobs, ...archivedJobs].find(([, k]) => k === key)?.[0],
                    total: t.workers?.length,
                    workersDone: t.workers?.filter((w) => ['done', 'skipped'].includes(w.state))
                      .length,
                  },
                ]),
              ),
              visit: (key) => {
                open('');
                const i = jobs.findIndex(([, k]) => k === key);
                const a = archivedJobs.findIndex(([, k]) => k === key);
                if (i >= 0) go(i);
                else if (a >= 0) go('archive', a);
              },
              blocked,
            },
            notice,
            shortcuts,
            spaces,
            spaceAction,
            hintEnabled: spaces.hints,
            setHintEnabled: (v) => {
              setHint('');
              spaceAction('hints', '', v ? 'on' : 'off');
            },
            modal,
            open,
            info,
            jobs,
            go,
            selection,
            selectedFile,
            canBrowse,
            applySelection,
            dismissSelection: () => post('window', 'hide'),
            image: picture ? 'data:' + picture.mime + ';base64,' + picture.data : '',
            blocked,
            data,
            configure,
            bots,
            request,
            busy,
            listing,
            servers,
            failure,
            clipboard,
            setClipboard: (enabled) => post('clipboardSetting', '', { enabled }),
            skills,
          }}
        />
      </div>
    </PreviewContext.Provider>
  );
}
createRoot(document.getElementById('root')).render(
  <TooltipProvider delayDuration={380}>
    <App />
  </TooltipProvider>,
);
