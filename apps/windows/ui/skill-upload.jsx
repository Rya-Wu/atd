import { Question } from './question';
import { useState } from 'react';
import { parse } from 'yaml';
import { Button } from '@atd/ui/components/button';
import { ScrollArea } from '@atd/ui/components/scroll-area';
import { Blocks, ChevronDown, FileArchive, Upload } from 'lucide-react';

const reserved = ['new', 'compact', 'skills', 'swarm', 'goal', 'ocr', 'translate'];
function parseSkill(document) {
  const raw = document.replace(/^\uFEFF/, '').replaceAll('\r\n', '\n');
  const header = /^---[ \t]*\n([\s\S]*?)\n---[ \t]*\n([\s\S]*)$/.exec(raw);
  if (!header || !header[2].trim() || raw.includes('\0'))
    throw Error('请提供 YAML 文件头和非空的技能正文。');
  let metadata;
  try {
    metadata = parse(header[1], { maxAliasCount: 0 });
  } catch {
    throw Error('无法读取 YAML 文件头，请检查格式。');
  }
  const { name, description } = metadata || {};
  if (typeof name !== 'string' || name.length > 64 || !/^[a-z0-9]+(?:-[a-z0-9]+)*$/.test(name))
    throw Error('name 需由小写字母、数字和连字符组成，最多 64 个字符。');
  if (
    typeof description !== 'string' ||
    !description.trim() ||
    Array.from(description.trim()).length > 1024
  )
    throw Error('请填写 description，最多 1024 个字符。');
  return { name, description: description.trim(), body: header[2].trim() };
}
function Files({ files }) {
  if (!files.length) return null;
  return (
    <details className="min-w-0 text-xs">
      <summary className="cursor-pointer text-muted-foreground">
        <FileArchive className="mr-1 inline size-4" />
        包含 {files.length} 个文件
      </summary>
      <ScrollArea className="mt-2 max-h-36 rounded-xl border">
        <ul className="grid gap-1 p-3">
          {files.map((path) => (
            <li key={path} className="wrap-anywhere select-text">
              {path}
            </li>
          ))}
        </ul>
      </ScrollArea>
    </details>
  );
}
function Instructions({ text }) {
  return (
    <ScrollArea className="max-h-48 rounded-xl bg-muted">
      <pre className="p-3 text-xs leading-5 wrap-anywhere whitespace-pre-wrap select-text">
        {text}
      </pre>
    </ScrollArea>
  );
}
export function SkillUpload({ skills, bots, manage, busy }) {
  const [preview, setPreview] = useState(null);
  const [error, report] = useState('');
  const [question, ask] = useState(null);
  const [detail, show] = useState(null);
  function choose() {
    report('');
    setPreview(null);
    show(null);
    manage('skill preview', ({ digest, files, document }) => {
      try {
        const skill = parseSkill(document);
        if ([...skills, ...reserved].includes(skill.name))
          report('已有同名的 SKILL 或命令，请修改 name。');
        else setPreview({ skill: { ...skill, digest }, files });
      } catch (e) {
        report(e.message);
      }
    });
  }
  return (
    <>
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h2 className="text-xl font-semibold">Skills</h2>
          <p className="mt-1 text-sm text-muted-foreground">管理本地技能，查看使用它们的 Bot。</p>
        </div>
        <Button size="sm" disabled={busy} onClick={choose}>
          <Upload />
          导入技能
        </Button>
      </div>
      <Question question={question} close={() => ask(null)} />
      {error && (
        <p role="alert" className="text-xs text-destructive">
          {error}
        </p>
      )}
      {preview && (
        <div className="grid min-w-0 gap-3 rounded-2xl border p-4">
          <h3 className="font-semibold wrap-anywhere">/{preview.skill.name}</h3>
          <p className="wrap-anywhere">{preview.skill.description}</p>
          <Files files={preview.files} />
          <Instructions text={preview.skill.body} />
          <div className="flex gap-2">
            <Button
              disabled={busy}
              onClick={() =>
                manage('skill save ' + JSON.stringify(preview.skill), () => setPreview(null))
              }
            >
              确认添加
            </Button>
            <Button disabled={busy} variant="ghost" onClick={() => setPreview(null)}>
              取消
            </Button>
          </div>
        </div>
      )}
      <h3 className="mt-3 text-sm font-semibold">已安装 · {skills.length}</h3>
      <div className="divide-y overflow-hidden rounded-2xl border">
        {!skills.length && (
          <p className="p-5 text-sm text-muted-foreground">
            选择含 SKILL.md 的 ZIP 文件导入技能，最大 32 MiB。
          </p>
        )}
        {skills.map((name) => {
          const assigned = bots.filter((b) => b.skills.includes(name)).map((b) => b.name);
          return (
            <div key={name}>
              <button
                type="button"
                className="flex w-full min-w-0 items-center gap-3 p-4 text-left hover:bg-muted/50"
                disabled={busy}
                aria-expanded={detail?.name === name}
                onClick={() =>
                  detail?.name === name
                    ? show(null)
                    : manage('skill show ' + name, (value) => show({ name, ...value }))
                }
              >
                <span className="grid size-10 shrink-0 place-items-center rounded-xl bg-muted">
                  <Blocks className="size-5" />
                </span>
                <span className="grid min-w-0 flex-1 gap-1">
                  <b className="truncate">{name}</b>
                  <small className="text-xs text-muted-foreground">
                    {assigned.length ? '已分配给 ' + assigned.join('、') : '未分配'}
                  </small>
                </span>
                <ChevronDown className={detail?.name === name ? 'size-4 rotate-180' : 'size-4'} />
              </button>
              {detail?.name === name && (
                <div className="grid min-w-0 gap-3 border-t bg-muted/30 p-4">
                  <Files files={detail.files} />
                  <Instructions text={detail.text} />
                  <Button
                    size="sm"
                    className="justify-self-start"
                    variant="outline"
                    disabled={busy || !!assigned.length}
                    onClick={() => {
                      ask({
                        title: '移除技能？',
                        text: name,
                        action: '移除',
                        answer: (ok) => {
                          if (ok) manage('skill remove ' + name, () => show(null));
                        },
                      });
                    }}
                  >
                    {assigned.length ? '请先解除 Bot 关联' : '移除'}
                  </Button>
                </div>
              )}
            </div>
          );
        })}
      </div>
    </>
  );
}
