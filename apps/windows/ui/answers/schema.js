import { ExtraBlock } from './blocks';
import { ExtraField } from './inputs';
import { Type } from 'typebox';
import { Value } from 'typebox/value';
const closed = { additionalProperties: false };
const text = (maxLength) => Type.String({ minLength: 1, maxLength, pattern: '\\S' });
const label = text(100);
const note = Type.Optional(text(320));
const pair = Type.Object({ label, value: text(200), note }, closed);
const limits = { minItems: 1, maxItems: 8 };

const Block = Type.Union([
  ExtraBlock,
  Type.Object({ type: Type.Literal('text'), text: text(800) }, closed),
  Type.Object({ type: Type.Literal('details'), summary: label, text: text(1500) }, closed),
  Type.Object(
    { type: Type.Literal('metrics'), items: Type.Array(pair, { minItems: 1, maxItems: 4 }) },
    closed,
  ),
  Type.Object({ type: Type.Literal('facts'), items: Type.Array(pair, limits) }, closed),
  Type.Object(
    {
      type: Type.Literal('bars'),
      max: Type.Number({ exclusiveMinimum: 0 }),
      unit: Type.Optional(text(16)),
      items: Type.Array(Type.Object({ label, value: Type.Number({ minimum: 0 }) }, closed), limits),
    },
    closed,
  ),
  Type.Object(
    {
      type: Type.Literal('timeline'),
      items: Type.Array(Type.Object({ time: text(40), label, note }, closed), limits),
    },
    closed,
  ),
]);
const Row = Type.Object(
  { heading: Type.Optional(label), columns: Type.Array(Block, { minItems: 1, maxItems: 2 }) },
  closed,
);
const maxRows = 8;
export const ViewLayoutSchema = Type.Array(Row, {
  minItems: 1,
  maxItems: maxRows,
  description:
    'Inline responsive rows in reading order. Each row has an optional heading and one or two related columns. Use plain text. Optionally follow with form. Omit html, widget and blocks.',
});

function validScale(block) {
  if (block.type === 'gantt') return block.items.every((i) => i.start < i.end);
  if (block.type === 'donut' || block.type === 'stacked')
    return block.items.length <= 6 && block.items.some((i) => i.value > 0);
  return block.type !== 'bars' || block.items.every((item) => item.value <= block.max);
}
export function layoutProblem(rows) {
  if (rows.some((row) => row.columns.some((block) => !validScale(block))))
    return 'Check bars against max, Gantt start < end and shares (2–6 entries, positive total).';
  const headings = new Set();
  for (const row of rows) {
    if (row.heading) {
      const key = row.heading.trim().toLowerCase();
      if (headings.has(key)) return 'Use distinct section headings.';
      headings.add(key);
    }
    if (
      row.columns.length === 2 &&
      JSON.stringify(row.columns[0]) === JSON.stringify(row.columns[1])
    )
      return 'Remove the duplicate column.';
  }
}

const partialRow = Type.Object({
  columns: Type.Array(Type.Unknown(), { minItems: 1, maxItems: 2 }),
});
const partialList = Type.Object({
  items: Type.Array(Type.Unknown(), { minItems: 2, maxItems: 24 }),
});

/** The current token may start a new list item or column. Keep only a schema-valid prefix. */
function rowPrefix(row) {
  if (!Value.Check(partialRow, row)) return;
  const leading = row.columns.slice(0, -1);
  const last = row.columns.at(-1);
  if (Value.Check(partialList, last)) {
    const shorter = { ...last, items: last.items.slice(0, -1) };
    const candidate = { ...row, columns: [...leading, shorter] };
    if (Value.Check(Row, candidate) && candidate.columns.every(validScale)) return candidate;
  }
  const candidate = { ...row, columns: leading };
  if (Value.Check(Row, candidate) && candidate.columns.every(validScale)) return candidate;
}

export function liveRows(value) {
  const rows = [];
  if (!Array.isArray(value)) return rows;
  for (const row of value.slice(0, maxRows)) {
    if (Value.Check(Row, row) && row.columns.every(validScale)) {
      rows.push(row);
      continue;
    }
    const prefix = rowPrefix(row);
    if (prefix) rows.push(prefix);
    break;
  }
  return rows;
}

const FieldLabel = Type.String({ minLength: 1, maxLength: 120, pattern: '\\S' });
const Option = Type.String({ minLength: 1, maxLength: 240, pattern: '\\S' });
export const ViewFieldSchema = Type.Union([
  ExtraField,
  Type.Object(
    {
      label: FieldLabel,
      type: Type.Literal('text'),
      value: Type.Optional(Type.String({ maxLength: 500 })),
    },
    { additionalProperties: false },
  ),
  Type.Object(
    {
      label: FieldLabel,
      type: Type.Union([Type.Literal('one'), Type.Literal('many')]),
      options: Type.Array(Option, { minItems: 2, maxItems: 24, uniqueItems: true }),
      selected: Type.Optional(Type.Array(Option, { maxItems: 24, uniqueItems: true })),
    },
    { additionalProperties: false },
  ),
  Type.Object(
    {
      label: FieldLabel,
      type: Type.Literal('range'),
      min: Type.Number(),
      max: Type.Number(),
      step: Type.Number({ exclusiveMinimum: 0 }),
      value: Type.Number(),
    },
    { additionalProperties: false },
  ),
]);
export const Form = Type.Object(
  {
    fields: Type.Array(ViewFieldSchema, { minItems: 1, maxItems: 12 }),
    submit: FieldLabel,
  },
  {
    additionalProperties: false,
    description:
      'Inline form instead of html. Give each field a unique visible label. one and many select option strings. submit is the visible user intent. Drafts stay local until submitted.',
  },
);
