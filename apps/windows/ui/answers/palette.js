import { defaultLightTheme } from '@openuidev/react-components/theme';

// OpenUI uses canvas to pick contrasting chart labels. Give it resolved colors.
const blue = '#6d8fc6';
const lavender = '#9785c6';
export const categories = [blue, '#edb27e', lavender, '#da8e9e', '#83bace', '#d8b65f'];
export const progressPalette = [blue, '#e9eef6'];

const accent = '#536fa4';
const mist = '#edf3fc';
export const palette = {
  // OpenUI embeds the family in its text shorthands as well as fontBody.
  ...Object.fromEntries(
    Object.entries(defaultLightTheme)
      .filter(
        ([, value]) => typeof value === 'string' && value.endsWith(defaultLightTheme.fontBody),
      )
      .map(([key, value]) => [key, value.replace(defaultLightTheme.fontBody, 'var(--font-sans)')]),
  ),
  interactiveAccentDefault: accent,
  interactiveAccentHover: '#476292',
  interactiveAccentPressed: '#3c537e',
  interactiveAccentDisabled: '#e8edf5',
  textAccentPrimary: 'var(--primary-foreground)',
  textBrand: accent,
  borderAccent: accent,
  borderAccentEmphasis: 'transparent',
  borderInteractiveEmphasis: accent,
  borderInteractiveSelected: accent,
  textInfoPrimary: '#435f90',
  infoBackground: mist,
  borderInfoEmphasis: blue,
  textSuccessPrimary: '#406578',
  successBackground: '#e9f3f8',
  borderSuccessEmphasis: '#729db4',
  textAlertPrimary: '#845320',
  alertBackground: '#fff2e1',
  borderAlertEmphasis: '#c88b4c',
  textDangerPrimary: '#94445b',
  dangerBackground: '#fcedf1',
  borderDanger: '#f2ced9',
  borderDangerEmphasis: '#b9647d',
  lineChartPalette: [blue],
  areaChartPalette: [lavender],
  barChartPalette: [blue],
  pieChartPalette: categories,
  // The heatmap reads the default ramp from light to dark.
  defaultChartPalette: ['#4e699e', '#7699ce', '#9cb6df', '#bfd2ee', '#d9e6f8', mist],
};
