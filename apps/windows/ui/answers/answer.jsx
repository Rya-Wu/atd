import { Component, memo, useLayoutEffect, useMemo, useRef } from 'react';
import { ThemeProvider } from '@openuidev/react-components';
import { parse } from 'partial-json';
import { Type } from 'typebox';
import { Value } from 'typebox/value';
import { component } from './library';
import { palette } from './palette';
import { ViewLayoutSchema, Form, ViewFieldSchema, liveRows, layoutProblem } from './schema';
import { Fields } from './fields';
import { RichText } from '../markdown';

const Answer = Type.Object(
  {
    title: Type.String({ minLength: 1, maxLength: 120, pattern: '\\S' }),
    inline: Type.Optional(Type.Literal(true)),
    layout: Type.Optional(ViewLayoutSchema),
    form: Type.Optional(Form),
  },
  { additionalProperties: false },
);
function valid(f) {
  if (!Value.Check(ViewFieldSchema, f)) return false;
  if (f.type === 'range')
    return (
      [f.min, f.max, f.value, f.step].every(Number.isFinite) &&
      f.max > f.min &&
      f.min <= f.value &&
      f.value <= f.max &&
      Number.isFinite((f.max - f.min) / f.step) &&
      Math.abs((f.value - f.min) / f.step - Math.round((f.value - f.min) / f.step)) < 1e-7
    );
  if (f.type === 'select' && f.value !== undefined) return f.options.includes(f.value);
  if (f.type === 'grid') return new Set(f.rows.map((r) => r.label.trim())).size === f.rows.length;
  if (f.type === 'date' && f.value)
    return /^\d{4}-\d{2}-\d{2}$/.test(f.value) && Number.isFinite(Date.parse(f.value));
  return (
    !f.selected ||
    ((f.type !== 'one' || f.selected.length <= 1) && f.selected.every((o) => f.options.includes(o)))
  );
}
function decode(raw, done) {
  if (raw.length > 65536) return null;
  try {
    const value = done ? JSON.parse(raw) : parse(raw);
    if (!value || typeof value !== 'object') return null;
    const rows = liveRows(value.layout);
    const fields = [];
    for (const f of Array.isArray(value.form?.fields) ? value.form.fields.slice(0, 12) : []) {
      if (valid(f)) {
        fields.push(f);
        continue;
      }
      const key = f?.type === 'grid' ? 'rows' : 'options';
      if (Array.isArray(f?.[key])) {
        const prior = { ...f, [key]: f[key].slice(0, -1) };
        if (valid(prior)) fields.push(prior);
      }
      break;
    }
    const labels = fields
      .flatMap((f) =>
        f.type === 'grid' ? f.rows.map((r) => f.label + ' · ' + r.label) : [f.label],
      )
      .map((l) => l.trim());
    if (
      done &&
      (!Value.Check(Answer, value) ||
        (!value.layout && !value.form) ||
        layoutProblem(rows) ||
        rows.length !== (value.layout?.length ?? 0) ||
        value.form?.fields.some((f) => !valid(f)) ||
        new Set(labels).size !== labels.length)
    )
      return null;
    return {
      title: typeof value.title === 'string' ? value.title.slice(0, 120) : '',
      rows,
      fields,
      submit: done ? value.form?.submit : null,
    };
  } catch {
    return null;
  }
}
const Block = memo(
  function Block({ b }) {
    switch (b.type) {
      case 'text':
        return <p>{b.text}</p>;
      case 'details':
        return component({ type: 'accordion', items: [{ label: b.summary, value: b.text }] });
      case 'timeline':
        return component({
          type: 'steps',
          items: b.items.map((i) => ({ label: i.time + ' · ' + i.label, value: i.note ?? '' })),
        });
      case 'quote':
        return (
          <blockquote>
            {b.text}
            <cite>{b.label}</cite>
          </blockquote>
        );
      case 'code':
        return (
          <figure>
            <figcaption>{b.label}</figcaption>
            <pre>{b.text}</pre>
          </figure>
        );
      case 'diff':
        return (
          <div>
            <del>{b.label}</del>
            <ins>{b.text}</ins>
          </div>
        );
      case 'bullets':
        return (
          <ul>
            {b.items.map((i) => (
              <li key={i}>{i}</li>
            ))}
          </ul>
        );
      case 'breadcrumb':
        return <p>{b.items.join(' › ')}</p>;
      case 'ranking':
        return (
          <ol>
            {[...b.items]
              .sort((a, c) => c.value - a.value)
              .map((i, k) => (
                <li key={k}>
                  {i.label} · {i.value}
                  {b.unit}
                </li>
              ))}
          </ol>
        );
      case 'comparison':
      case 'schedule':
      case 'receipt':
      case 'files':
      case 'glossary':
      case 'facts':
        return (
          <dl className={'win-' + b.type}>
            {b.items.map((i, k) => (
              <div key={k}>
                <dt>{i.label}</dt>
                <dd>
                  {i.value}
                  {i.note && <small>{i.note}</small>}
                </dd>
              </div>
            ))}
          </dl>
        );
      default:
        return component(b);
    }
  },
  (a, b) => JSON.stringify(a.b) === JSON.stringify(b.b),
);
class SafeAnswer extends Component {
  state = { failed: false };
  static getDerivedStateFromError() {
    return { failed: true };
  }
  render() {
    return this.state.failed ? this.props.fallback : this.props.children;
  }
}
function Body({ value }) {
  const ref = useRef(null);
  useLayoutEffect(() => {
    const el = ref.current;
    const observer = new ResizeObserver(() => {
      const flags = [];
      if (el.scrollWidth > el.clientWidth + 1) {
        el.classList.add('win-stack');
        flags.push('overflow');
      }
      if (el.offsetHeight > 560) flags.push('long');
      if (el.querySelectorAll('figure').length > 3) flags.push('dense');
      el.dataset.quality = flags.join(' ') || 'ok';
    });
    observer.observe(el);
    return () => observer.disconnect();
  }, []);
  return (
    <section ref={ref} className="win-answer" aria-label={value.title}>
      <ThemeProvider mode="light" lightTheme={palette} cssSelector=".win-answer, .win-answer-menu">
        <strong>{value.title}</strong>
        {value.rows.map((row, i) => (
          <section key={i}>
            {row.heading && <h4>{row.heading}</h4>}
            <div className="win-columns">
              {row.columns.map((b, j) => (
                <div key={j}>
                  <Block
                    b={
                      b.label === value.title &&
                      [
                        'line',
                        'columns',
                        'donut',
                        'heatmap',
                        'stacked',
                        'area',
                        'lollipop',
                      ].includes(b.type)
                        ? { ...b, label: '' }
                        : b
                    }
                  />
                </div>
              ))}
            </div>
          </section>
        ))}
        {!!value.fields.length && <Fields fields={value.fields} submit={value.submit} />}
      </ThemeProvider>
    </section>
  );
}
export function ChatAnswer({ text, streaming }) {
  const match = /^\x60{3}atd-ui[ \t]*\r?\n/im.exec(text);
  const rest = match ? text.slice(match.index + match[0].length) : '';
  const end = /^\x60{3}[ \t]*\r?$/m.exec(rest);
  const raw = end ? rest.slice(0, end.index) : rest;
  const active = Boolean(match);
  const done = !streaming && Boolean(end);
  const value = useMemo(() => (active ? decode(raw, done) : null), [raw, active, done]);
  const fallback = <RichText text={text} streaming={streaming} />;
  if (!match || (!streaming && (!value || !end))) return fallback;
  const before = text.slice(0, match.index).trim();
  const after = end ? rest.slice(end.index + end[0].length).trim() : '';
  return (
    <SafeAnswer fallback={fallback}>
      {before && <RichText text={before} />}
      {value && <Body value={value} />}
      {after && <RichText text={after} streaming={streaming} />}
    </SafeAnswer>
  );
}
