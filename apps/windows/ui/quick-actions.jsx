import {
  BookOpenText,
  CodeXml,
  FileText,
  ImagePlus,
  Languages,
  ListChecks,
  ScanText,
  Workflow,
  ClipboardCheck,
  Table2,
  PenLine,
  FileCode,
} from 'lucide-react';
import { post } from './bridge';
import { codeLanguage } from './format-code';

const catalog = {
  summary: [FileText, '总结', '总结截图'],
  markdown: [FileCode, '转 Markdown', '截图转 Markdown'],
  translateMarkdown: [Languages, '翻译 Markdown'],
  translate: [Languages, '翻译', '翻译截图'],
  explain: [BookOpenText, '解释', '解释截图'],
  ocr: [ScanText, '提取文字'],
  highlights: [ListChecks, '提取关键信息'],
  tasks: [ListChecks, '提取待办'],
  polish: [PenLine, '润色文字'],
  review: [ClipboardCheck, '审查代码'],
  table: [Table2, '整理表格'],
  flow: [Workflow, '生成流程图'],
  image: [ImagePlus, '快速生图'],
  format: [CodeXml, '格式化'],
};

export function actionLabel(id, picture) {
  const [, title, imageTitle] = catalog[id];
  return (picture && imageTitle) || title;
}

export const captureActions = ['translate', 'summary', 'markdown', 'explain'].map((id) => [
  id,
  actionLabel(id, true),
  catalog[id][0],
  () => post('region', id),
]);

// Rank on the device. Clipboard contents are never a model prompt until a click.
export function recommend(text, picture) {
  const sample = text
    .slice(0, 6000)
    .trim()
    .replace(/(?<=\p{Script=Han})[ ](?=\p{Script=Han})/gu, '');
  const lines = sample.split(/\r?\n/).filter(Boolean);
  const language = !picture && codeLanguage(sample);
  const scores = new Map();
  function prefer(...ids) {
    ids.forEach((id, i) => scores.set(id, (scores.get(id) || 0) + 6 - i * 2));
  }
  const defaults = picture
    ? ['summary', 'markdown', 'ocr']
    : sample.length > 140
      ? ['summary', 'tasks', 'polish']
      : ['polish', 'explain', 'summary'];
  defaults.forEach((id, index) => scores.set(id, (3 - index) / 4));
  if (/^(?:https?:\/\/|www\.)\S+$/i.test(sample)) {
    prefer('markdown', 'explain');
  } else {
    const foreign = (
      sample.match(
        /[a-zA-Z\p{Script=Hangul}\p{Script=Hiragana}\p{Script=Katakana}\p{Script=Cyrillic}]/gu,
      ) || []
    ).length;
    const han = (sample.match(/\p{Script=Han}/gu) || []).length;
    const foreignText = foreign >= 3 && foreign > han * 1.5 && !language;
    if (foreignText) prefer('translate', 'explain');
    else if (han && !language) scores.set('translate', 1);
    if (
      /待办|负责人|截止|跟进|会议纪要|行动项|\b(?:deadline|todo|action items|due date)\b|\[ \]/i.test(
        sample,
      )
    )
      prefer('tasks', 'summary', 'table');
    if (/→|流程|步骤|然后|接着|首先|\bstep\s*1\b|=>.*=>/i.test(sample)) prefer('flow', 'summary');
    if (/海报|插画|构图|配图|生图|\b(?:illustration|poster|pixel art)\b/i.test(sample))
      prefer('image', 'polish');
    if (/报错|异常|错误|失败|堆栈|traceback|\w*error\b|HTTP\s*[45]\d\d|access denied/i.test(sample))
      prefer('explain', picture ? 'ocr' : 'review');
    if (lines.filter((line) => /\t|\|.*\||,.*,|\d+[.%元]?\s+\d/.test(line)).length >= 2)
      prefer(picture ? 'markdown' : 'table', 'summary');
    if (
      language ||
      /^(?:def |from \S+ import|fn |public (?:class|static)|SELECT .+ FROM |#!\/|\x60\x60\x60)/im.test(
        sample,
      )
    ) {
      if (picture) prefer('markdown', 'explain', 'review');
      else if (language) prefer('format', 'review', 'explain');
      else prefer('review', 'explain');
    }
    if (
      picture &&
      sample &&
      sample.length < 60 &&
      ![...scores.values()].some((value) => value >= 1)
    )
      prefer('ocr', 'explain');
    if (picture && sample.length > 200) scores.set('summary', scores.get('summary') + 3);
  }
  const allowed = Object.keys(catalog).filter(
    (id) =>
      (id !== 'ocr' || picture) && (id !== 'format' || language) && (id !== 'polish' || !picture),
  );
  if (!picture && !language && sample.length > 60 && !scores.has('summary'))
    scores.set('summary', 1);
  const ranked = allowed.sort((a, b) => (scores.get(b) || 0) - (scores.get(a) || 0));
  return ranked.map((id) => [id, actionLabel(id, picture), catalog[id][0]]);
}
