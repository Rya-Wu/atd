import { Question } from './question';
import { useEffect, useState } from 'react';
import { query } from './bridge';
import { Button } from './hint-button';
import { ScrollArea } from '@atd/ui/components/scroll-area';
import { Blocks, ChevronDown, FileArchive, FolderOpen, RotateCw } from 'lucide-react';

function isStringList(value) {
  return Array.isArray(value) && value.every((item) => typeof item === 'string');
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
export function SkillUpload({ skills, setSkills, bots, manage, busy }) {
  const [preview, setPreview] = useState(null);
  const [error, report] = useState('');
  const [question, ask] = useState(null);
  const [detail, show] = useState(null);
  const [issues, setIssues] = useState([]);
  const [loaded, setLoaded] = useState(-1);
  const [version, refresh] = useState(0);
  const loading = loaded !== version;
  useEffect(() => {
    function reload() {
      if (!document.hidden) refresh((value) => value + 1);
    }
    window.addEventListener('focus', reload);
    document.addEventListener('visibilitychange', reload);
    return () => {
      window.removeEventListener('focus', reload);
      document.removeEventListener('visibilitychange', reload);
    };
  }, []);
  useEffect(() => {
    return query('skillList', '', ({ info, error }) => {
      setLoaded(version);
      if (error) return setIssues([error]);
      try {
        const { names, issues } = JSON.parse(info);
        if (!isStringList(names) || !isStringList(issues)) throw Error();
        setSkills(names);
        setIssues(issues);
        show((detail) => (names.includes(detail?.name) ? detail : null));
      } catch {
        setIssues(['无法读取技能列表，请刷新重试。']);
      }
    });
  }, [version, setSkills]);
  function choose(archive) {
    report('');
    setPreview(null);
    show(null);
    manage(
      'skill preview',
      ({ name, description, body, digest, files }) => {
        if (skills.includes(name)) report('已有同名技能，请修改名称。');
        else setPreview({ skill: { name, description, body, digest }, files });
      },
      { archive },
    );
  }
  return (
    <>
      <div className="flex flex-wrap items-center gap-2">
        <h2 className="mr-auto text-xl font-semibold">Skills</h2>
        <Button
          variant="ghost"
          size="icon-sm"
          aria-label="刷新技能"
          disabled={loading}
          onClick={() => {
            show(null);
            refresh((value) => value + 1);
          }}
        >
          <RotateCw className={loading ? 'motion-safe:animate-spin' : undefined} />
        </Button>
        <Button size="sm" variant="outline" disabled={busy} onClick={() => choose(true)}>
          <FileArchive />
          导入 ZIP
        </Button>
        <Button size="sm" disabled={busy} onClick={() => choose(false)}>
          <FolderOpen />
          导入文件夹
        </Button>
      </div>
      <p className="text-sm wrap-anywhere text-muted-foreground">
        <code className="select-text">%USERPROFILE%\.piu\skill\&lt;名称&gt;\SKILL.md</code>
      </p>
      {!!issues.length && (
        <details className="text-sm text-status-amber">
          <summary className="cursor-pointer">有 {issues.length} 项未加载，查看原因</summary>
          <ul className="mt-2 grid gap-1 text-xs wrap-anywhere select-text">
            {issues.map((issue) => (
              <li key={issue}>{issue}</li>
            ))}
          </ul>
        </details>
      )}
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
                manage('skill save ' + JSON.stringify(preview.skill), () => {
                  setPreview(null);
                  refresh((value) => value + 1);
                })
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
            {loading ? '正在读取技能…' : '暂无技能'}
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
                          if (ok)
                            manage('skill remove ' + name, () => {
                              show(null);
                              refresh((value) => value + 1);
                            });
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
