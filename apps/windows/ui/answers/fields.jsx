import { useContext, useId, useState } from 'react';
import {
  Button,
  Calendar,
  CheckBoxGroup,
  CheckBoxItem,
  Input,
  RadioGroup,
  RadioItem,
  Slider,
  TextArea,
} from '@openuidev/react-components';
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from '@atd/ui/components/select';
import { AnswerSubmitContext, answerText } from './submit';

function Control({ field, value, onChange }) {
  const id = useId();
  const [open, setOpen] = useState(false);
  const { label, type, options } = field;
  const attrs = { 'aria-label': label };
  switch (type) {
    case 'one':
      return (
        <RadioGroup {...attrs} value={value} onValueChange={onChange}>
          {options.map((o) => (
            <RadioItem key={o} value={o} label={o} />
          ))}
        </RadioGroup>
      );
    case 'many':
      return (
        <CheckBoxGroup>
          {options.map((o) => (
            <CheckBoxItem
              key={o}
              label={o}
              value={o}
              checked={value.includes(o)}
              onChange={(check) => onChange(check ? [...value, o] : value.filter((v) => v !== o))}
            />
          ))}
        </CheckBoxGroup>
      );
    case 'range':
      return (
        <Slider
          {...attrs}
          variant="continuous"
          min={field.min}
          max={field.max}
          step={field.step}
          value={[value]}
          onValueChange={([v]) => onChange(v)}
          rightContent={String(value)}
        />
      );
    case 'select':
      return (
        <Select value={value} onValueChange={onChange}>
          <SelectTrigger
            {...attrs}
            className="w-full text-sm font-normal text-foreground focus-visible:border-ring focus-visible:ring-2 focus-visible:ring-ring/15"
          >
            <SelectValue placeholder="请选择" />
          </SelectTrigger>
          <SelectContent className="win-answer-menu bg-background">
            {options.map((o) => (
              <SelectItem key={o} value={o}>
                {o}
              </SelectItem>
            ))}
          </SelectContent>
        </Select>
      );
    case 'date': {
      const selected = value ? new Date(value + 'T12:00:00') : undefined;
      return (
        <>
          <Button
            type="button"
            variant="secondary"
            className="answer-date-trigger"
            aria-expanded={open}
            {...attrs}
            onClick={() => setOpen(!open)}
          >
            {value || '选择日期'}
          </Button>
          {open && (
            <Calendar
              mode="single"
              defaultMonth={selected}
              selected={selected}
              onSelect={(date) => {
                onChange(
                  date
                    ? [
                        date.getFullYear(),
                        String(date.getMonth() + 1).padStart(2, '0'),
                        String(date.getDate()).padStart(2, '0'),
                      ].join('-')
                    : '',
                );
                setOpen(false);
              }}
            />
          )}
        </>
      );
    }
    case 'textarea':
      return (
        <TextArea
          {...attrs}
          rows={3}
          maxLength={500}
          value={value}
          onChange={(e) => onChange(e.target.value)}
        />
      );
    default:
      return (
        <>
          <Input
            {...attrs}
            type={options ? 'text' : type}
            list={options ? id : undefined}
            step={type === 'number' ? 'any' : undefined}
            maxLength={500}
            value={value}
            onChange={(e) => onChange(e.target.value)}
          />
          {options && (
            <datalist id={id}>
              {options.map((o) => (
                <option value={o} key={o}>
                  {o}
                </option>
              ))}
            </datalist>
          )}
        </>
      );
  }
}

function initial(f) {
  if (f.type === 'one') return f.selected?.[0] ?? '';
  if (f.type === 'many') return f.selected ?? [];
  return f.value ?? (f.type === 'color' ? '#000000' : '');
}
export function Fields({ fields, submit }) {
  const sendAnswer = useContext(AnswerSubmitContext);
  const [draft, setDraft] = useState({});
  const rows = fields.flatMap((f) =>
    f.type === 'grid'
      ? f.rows.map((r) => ({ type: 'text', label: f.label + ' · ' + r.label, value: r.value }))
      : [f],
  );
  const values = rows.map((f) => {
    const key = JSON.stringify([f.type, f.label]);
    let value = draft[key] ?? initial(f);
    if (f.type === 'many') value = value.filter((v) => f.options.includes(v));
    if (['one', 'select'].includes(f.type) && !f.options.includes(value)) value = '';
    if (f.type === 'range' && (value < f.min || value > f.max)) value = f.value;
    return { f, key, value };
  });
  const missing = values.some(({ f, value }) => ['one', 'select'].includes(f.type) && !value);
  return (
    <form
      className="win-fields"
      onSubmit={(e) => {
        e.preventDefault();
        if (!submit || missing || !sendAnswer) return;
        sendAnswer(answerText(submit, values));
      }}
    >
      {values.map(({ f, key, value }) => (
        <div key={key} className="win-field">
          <span>{f.label}</span>
          <div>
            <Control
              field={f}
              value={value}
              onChange={(v) => setDraft((old) => ({ ...old, [key]: v }))}
            />
          </div>
        </div>
      ))}
      {submit && (
        <footer>
          <small>确认后直接发送给模型</small>
          <Button type="submit" disabled={missing || !sendAnswer}>
            {submit}
          </Button>
        </footer>
      )}
    </form>
  );
}
