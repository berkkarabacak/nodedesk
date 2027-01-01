import base from '../desktop/tailwind.config.js'

const colour = name => `rgb(var(--${name}) / <alpha-value>)`

export default {
  ...base,
  content: ['./index.html', './src/**/*.{ts,tsx}', '../desktop/src/**/*.{ts,tsx}'],
  theme: {
    ...base.theme,
    extend: {
      ...base.theme.extend,
      colors: {
        ground: colour('ground'), low: colour('low'), card: colour('card'), high: colour('high'), top: colour('top'),
        line: colour('line'), edge: colour('edge'), off: colour('off'), ink: colour('ink'), soft: colour('soft'), quiet: colour('quiet'),
        accent: { DEFAULT: colour('accent'), ink: colour('accent-ink'), deep: colour('accent-deep'), soft: colour('accent-soft') },
        warn: { DEFAULT: colour('warn'), deep: colour('warn-deep') },
        fail: { DEFAULT: colour('fail'), deep: colour('fail-deep') },
      },
    },
  },
}
