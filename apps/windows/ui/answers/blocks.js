import { Type } from 'typebox';

import { Chart } from './charts';
const strict = { additionalProperties: false };
const label = Type.String({ minLength: 1, maxLength: 120, pattern: '\\S' });
const text = Type.String({ minLength: 1, maxLength: 600, pattern: '\\S' });
const percent = Type.Number({ minimum: 0, maximum: 100 });
const list = Type.Array(Type.Object({ label, value: text }, strict), { minItems: 1, maxItems: 10 });
export const ExtraBlock = Type.Union([
  Chart,
  Type.Object({ type: Type.Literal('table'), filter: label, sort: label, items: list }, strict),
  Type.Object(
    {
      type: Type.Union([
        Type.Literal('comparison'),
        Type.Literal('glossary'),
        Type.Literal('accordion'),
        Type.Literal('steps'),
        Type.Literal('receipt'),
        Type.Literal('files'),
        Type.Literal('schedule'),
      ]),
      items: list,
    },
    strict,
  ),
  Type.Object(
    {
      type: Type.Union([Type.Literal('tags'), Type.Literal('breadcrumb'), Type.Literal('bullets')]),
      items: Type.Array(label, { minItems: 1, maxItems: 12, uniqueItems: true }),
    },
    strict,
  ),
  Type.Object(
    {
      type: Type.Union([
        Type.Literal('quote'),
        Type.Literal('notice'),
        Type.Literal('code'),
        Type.Literal('diff'),
      ]),
      label,
      text,
    },
    strict,
  ),
  Type.Object(
    { type: Type.Union([Type.Literal('progress'), Type.Literal('ring')]), label, value: percent },
    strict,
  ),
  Type.Object(
    {
      type: Type.Literal('gantt'),
      items: Type.Array(Type.Object({ label, start: percent, end: percent }, strict), {
        minItems: 1,
        maxItems: 10,
      }),
    },
    strict,
  ),
]);
