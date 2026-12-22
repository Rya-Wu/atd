import { createElement as h, useLayoutEffect, useState } from 'react';
import { plot, barX, ruleY, dot } from '@observablehq/plot';
import { CircularProgressbar, buildStyles } from 'react-circular-progressbar';

function IntervalPlot({ items, type, unit }) {
  const [el, attach] = useState(null);
  useLayoutEffect(() => {
    if (!el) return;
    const gantt = type === 'gantt';
    function draw() {
      if (!el.clientWidth) return;
      const marks = gantt
        ? [
            barX(items, {
              x1: 'start',
              x2: 'end',
              y: 'label',
              rx: 4,
              fill: 'var(--answer-accent)',
              title: (d) => d.label + ' ' + d.start + '–' + d.end + '%',
            }),
          ]
        : [
            ruleY(items, { y: 'label', x1: 0, x2: 'value', stroke: 'var(--answer-accent)' }),
            dot(items, {
              y: 'label',
              x: 'value',
              r: 5,
              fill: 'var(--answer-accent)',
              title: (d) => d.label + ' ' + d.value + unit,
            }),
          ];
      el.replaceChildren(
        plot({
          width: el.clientWidth,
          height: 54 + 32 * items.length,
          marginLeft: Math.min(110, el.clientWidth * 0.32),
          marginRight: 22,
          style: { background: 'transparent', fontSize: '12px' },
          x: {
            domain: gantt ? [0, 100] : undefined,
            zero: true,
            ticks: 4,
            label: null,
            grid: true,
          },
          y: { domain: items.map((i) => i.label), label: null },
          marks,
        }),
      );
    }
    const observer = new ResizeObserver(draw);
    observer.observe(el);
    draw();
    return () => observer.disconnect();
  }, [el, items, type, unit]);
  return h('div', { ref: attach });
}
export function plotBlock({ type, items, label, unit, value }) {
  if (type === 'ring' && Number.isFinite(value) && typeof label === 'string')
    return h(
      'div',
      { className: 'plan-ring' },
      h(CircularProgressbar, {
        value,
        styles: buildStyles({
          pathColor: 'var(--answer-accent)',
          trailColor: 'var(--rule)',
          pathTransition: 'none',
        }),
      }),
      h('span', null, label, h('strong', null, value + '%')),
    );
  if (
    !Array.isArray(items) ||
    items.length > 24 ||
    !items.every(
      (i) =>
        typeof i?.label === 'string' &&
        (type === 'gantt'
          ? Number.isFinite(i.start) && Number.isFinite(i.end)
          : Number.isFinite(i.value)),
    )
  )
    return null;
  const suffix = typeof unit === 'string' ? unit : '';
  return h(
    'figure',
    null,
    label ? h('figcaption', null, label) : null,
    h(IntervalPlot, { items, type, unit: suffix }),
    h(
      'div',
      { className: 'plot-key' },
      items.map((i, key) =>
        h(
          'span',
          { key },
          i.label + ' ' + (type === 'gantt' ? i.start + '–' + i.end + '%' : i.value + suffix),
        ),
      ),
    ),
  );
}
