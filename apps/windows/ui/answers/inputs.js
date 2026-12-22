import { Type } from 'typebox';
const strict = { additionalProperties: false };
const label = Type.String({ minLength: 1, maxLength: 120, pattern: '\\S' });
const value = Type.String({ maxLength: 500 });
const options = Type.Array(label, { minItems: 2, maxItems: 24, uniqueItems: true });
export const ExtraField = Type.Union([
  Type.Object(
    {
      label,
      type: Type.Union([
        Type.Literal('date'),
        Type.Literal('time'),
        Type.Literal('datetime-local'),
        Type.Literal('month'),
        Type.Literal('number'),
        Type.Literal('tel'),
        Type.Literal('url'),
        Type.Literal('email'),
        Type.Literal('color'),
        Type.Literal('textarea'),
        Type.Literal('search'),
      ]),
      value: Type.Optional(value),
    },
    strict,
  ),
  Type.Object(
    {
      label,
      type: Type.Union([Type.Literal('select'), Type.Literal('autocomplete')]),
      options,
      value: Type.Optional(value),
    },
    strict,
  ),
  Type.Object(
    {
      label,
      type: Type.Literal('grid'),
      rows: Type.Array(Type.Object({ label, value }, strict), { minItems: 1, maxItems: 8 }),
    },
    strict,
  ),
]);
