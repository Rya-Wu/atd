import { Type } from 'typebox';

const title = Type.String({ minLength: 1, maxLength: 100, pattern: '\\S' });
const series = Type.Array(
  Type.Object(
    { label: title, value: Type.Number({ minimum: 0, maximum: 1e15 }) },
    { additionalProperties: false },
  ),
  { minItems: 2, maxItems: 24 },
);
export const Chart = Type.Object(
  {
    type: Type.Union([
      Type.Literal('line'),
      Type.Literal('area'),
      Type.Literal('columns'),
      Type.Literal('donut'),
      Type.Literal('stacked'),
      Type.Literal('heatmap'),
      Type.Literal('ranking'),
      Type.Literal('lollipop'),
    ]),
    label: title,
    unit: Type.Optional(Type.String({ maxLength: 16 })),
    items: series,
  },
  { additionalProperties: false },
);
