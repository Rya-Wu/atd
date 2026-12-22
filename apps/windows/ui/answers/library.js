import { categories, progressPalette } from './palette';
import { plotBlock } from './plots';
import { createElement as h, useState } from 'react';

import {
  LineChart,
  AreaChart,
  BarChart,
  PieChart,
  HeatmapChart,
  Tag,
  Steps,
  StepsItem,
  Input,
  Button,
  Table,
  TableBody,
  TableRow,
  TableCell,
  Callout,
  Accordion,
  AccordionItem,
  AccordionTrigger,
  AccordionContent,
  SegmentedBar,
  MetricIndicatorInline,
} from '@openuidev/react-components';
import {
  createTable,
  getCoreRowModel,
  getFilteredRowModel,
  getSortedRowModel,
} from '@tanstack/react-table';

const columns = [{ accessorKey: 'label' }, { accessorKey: 'value', sortingFn: 'alphanumeric' }];
function Explorer({ items, filter, sort }) {
  const [query, setQuery] = useState('');
  const [sorting, onSortingChange] = useState([]);
  const table = createTable({
    data: items,
    columns,
    state: {
      globalFilter: query,
      sorting,
      columnFilters: [],
      columnPinning: { left: [], right: [] },
    },
    onSortingChange,
    autoResetPageIndex: false,
    getCoreRowModel: getCoreRowModel(),
    getFilteredRowModel: getFilteredRowModel(),
    getSortedRowModel: getSortedRowModel(),
  });
  const order = table.getColumn('value');
  const rows = table.getRowModel().rows;
  return h(
    'div',
    null,
    h(
      'div',
      { className: 'plan-filter' },
      h(Input, {
        type: 'search',
        'aria-label': filter,
        placeholder: filter,
        value: query,
        onChange: (e) => setQuery(e.target.value),
      }),
      h('output', null, rows.length + ' / ' + items.length),
      h(
        Button,
        {
          type: 'button',
          variant: 'secondary',
          size: 'small',
          'aria-label': sort,
          title: sort,
          onClick: order.getToggleSortingHandler(),
        },
        order.getIsSorted() === 'asc' ? '↑' : order.getIsSorted() === 'desc' ? '↓' : '↕',
      ),
    ),
    h(
      Table,
      null,
      h(
        TableBody,
        null,
        rows.map((r) =>
          h(
            TableRow,
            { key: r.id },
            h(TableCell, null, r.original.label),
            h(TableCell, { align: 'right' }, r.original.value),
          ),
        ),
      ),
    ),
  );
}

const charts = new Map([
  ['line', LineChart],
  ['area', AreaChart],
  ['columns', BarChart],
  ['stacked', BarChart],
  ['donut', PieChart],
  ['heatmap', HeatmapChart],
]);
export function component({ type, items, label, unit, text, filter, sort, value, max }) {
  if (type === 'ring' || type === 'gantt' || type === 'lollipop')
    return plotBlock({ type, items, label, unit, value });
  if (type === 'progress' && typeof label === 'string' && Number.isFinite(value))
    return h(
      'div',
      null,
      h('span', null, label + ' · ' + value + '%'),
      h(SegmentedBar, {
        customPalette: progressPalette,
        data: [
          { category: label, value },
          { category: '—', value: 100 - value },
        ],
        categoryKey: 'category',
        dataKey: 'value',
        legend: false,
      }),
    );
  if (type === 'notice' && typeof label === 'string' && typeof text === 'string')
    return h(Callout, { title: label, description: text, variant: 'info' });
  if (!Array.isArray(items) || !items.length || items.length > 24) return null;
  if (
    type === 'bars' &&
    Number.isFinite(max) &&
    max > 0 &&
    items.every(
      (i) =>
        typeof i?.label === 'string' && Number.isFinite(i.value) && i.value >= 0 && i.value <= max,
    )
  ) {
    return h(
      'div',
      { className: 'answer-bars' },
      items.map((i, key) =>
        h(
          'section',
          { key },
          h('span', null, i.label + ' · ' + i.value + ' ' + (typeof unit === 'string' ? unit : '')),
          h(SegmentedBar, {
            data: [
              { category: i.label, value: i.value },
              { category: '—', value: max - i.value },
            ],
            categoryKey: 'category',
            dataKey: 'value',
            customPalette: progressPalette,
            legend: false,
          }),
        ),
      ),
    );
  }
  if (items.every((i) => typeof i?.label === 'string' && typeof i.value === 'string')) {
    if (type === 'table' && typeof filter === 'string' && typeof sort === 'string')
      return h(Explorer, { items, filter, sort });
    if (type === 'accordion')
      return h(
        Accordion,
        { type: 'multiple' },
        items.map((item, key) =>
          h(
            AccordionItem,
            { key, value: String(key) },
            h(AccordionTrigger, { text: item.label }),
            h(AccordionContent, null, item.value),
          ),
        ),
      );
    if (type === 'metrics')
      return h(
        'div',
        { className: 'answer-metrics' },
        items.map((item, key) =>
          h(
            'div',
            { key },
            h('small', null, item.label),
            h(MetricIndicatorInline, {
              value: item.value,
              subtext: typeof item.note === 'string' ? item.note : undefined,
            }),
          ),
        ),
      );
  }
  if (type === 'tags' && items.every((t) => typeof t === 'string'))
    return h(
      'div',
      { className: 'plan-tags' },
      items.map((text, key) => h(Tag, { text, key, size: 'sm', variant: 'info' })),
    );
  if (
    type === 'steps' &&
    items.every((i) => typeof i?.label === 'string' && typeof i.value === 'string')
  )
    return h(
      Steps,
      null,
      items.map((i, key) =>
        h(StepsItem, { key, title: i.label, details: i.value, number: key + 1 }),
      ),
    );
  const Chart = charts.get(type);
  if (
    !Chart ||
    typeof label !== 'string' ||
    !items.every((i) => typeof i?.label === 'string' && Number.isFinite(i.value))
  )
    return null;
  const props = {
    categoryKey: 'category',
    data: items.map((i) => ({ category: i.label, value: i.value })),
    height: 184,
    width: '100%',
    legend: false,
    isAnimationActive: false,
    density: 'compact',
  };
  if (type === 'line' || type === 'area') props.showDots = true;
  if (type === 'donut')
    Object.assign(props, {
      dataKey: 'value',
      variant: 'donut',
      legend: true,
      legendVariant: 'default',
      format: 'number',
      maxChartSize: 156,
      minChartSize: 100,
      fitLegendInHeight: true,
      height: 220,
    });
  if (type === 'heatmap')
    Object.assign(props, {
      showCellLabels: true,
      showYAxis: false,
      showColorScale: false,
      height: 92,
    });
  if (type === 'stacked')
    return h(
      'figure',
      null,
      label ? h('figcaption', null, label) : null,
      h(SegmentedBar, {
        data: props.data,
        customPalette: categories,
        categoryKey: 'category',
        dataKey: 'value',
        legend: true,
      }),
    );
  const suffix = typeof unit === 'string' ? unit : '';
  return h(
    'figure',
    null,
    label ? h('figcaption', null, label) : null,
    h(Chart, props),
    type === 'donut'
      ? null
      : h(
          'div',
          { className: 'plot-key' },
          items.map((item, i) =>
            h('span', { key: i }, item.label + ' ', h('b', null, item.value + suffix)),
          ),
        ),
  );
}
