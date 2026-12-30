/** The colours are those of the phone app, apps/android/app/src/main/kotlin/dev/nodedesk/app/Look.kt. */
/** @type {import('tailwindcss').Config} */
export default {
  content: ['./index.html', './src/**/*.{ts,tsx}'],
  theme: {
    /** Widths of the page. From `two` on, two devices stand beside each other. */
    screens: { two: '600px', mid: '860px', wide: '1008px', full: '1440px', huge: '1900px' },
    extend: {
      // The page is 1776 wide at most. In a wider window title, cards, strip and this PC keep the same two edges.
      padding: { page: 'max(2rem, calc(50% - 888px))' },
      // Windows 10 has only the second one.
      fontFamily: {
        sans: ['"Segoe UI Variable Text"', '"Segoe UI"', 'system-ui', 'sans-serif'],
        display: ['"Segoe UI Variable Display"', '"Segoe UI"', 'system-ui', 'sans-serif'],
      },
      fontSize: {
        title: ['28px', '36px'], name: ['18px', '24px'], head: ['16px', '24px'],
        sm: ['14px', '20px'], note: ['13px', '18px'], tiny: ['12px', '16px'],
      },
      colors: {
        ground: '#09090b', low: '#121215', card: '#1c1c20', high: '#27272c', top: '#323238',
        /** `edge` is for the edge of a text field and never for text. `off` is a switch that is off. */
        line: '#27272a', edge: '#71717a', off: '#8a8a94',
        ink: '#fafafa', soft: '#c9c9d1', quiet: '#a1a1aa',
        accent: { DEFAULT: '#6ee7b7', ink: '#022c22', deep: '#0f3d31', soft: '#a7f3d0' },
        warn: { DEFAULT: '#fcd34d', deep: '#3a2e05' },
        fail: { DEFAULT: '#fca5a5', deep: '#4a1b1b' },
      },
      borderRadius: { part: '6px', key: '10px', tile: '14px', card: '20px' },
      boxShadow: { over: '0 0 0 1px rgb(255 255 255 / 0.06), 0 12px 32px rgb(0 0 0 / 0.55)' },
      keyframes: {
        late: { from: { opacity: '0' } },
        flow: { to: { strokeDashoffset: '-14' } },
        breathe: { '50%': { opacity: '0.35' } },
        rise: { from: { opacity: '0', transform: 'translateY(12px)' } },
        drop: { from: { opacity: '0', transform: 'translateY(-8px)' } },
        arrive: { from: { opacity: '0', transform: 'translateY(8px) scale(0.98)' } },
        new: { '0%': { opacity: '0', transform: 'scale(0.3)' }, '8%': { opacity: '1', transform: 'scale(1.5)' }, '16%, 80%': { opacity: '1', transform: 'none' } },
      },
      animation: {
        /** Not worth a look if it is over at once. */
        late: 'late 300ms 700ms backwards',
        flow: 'flow 1.4s linear infinite',
        breathe: 'breathe 1.8s ease-in-out 5',
        page: 'rise 250ms cubic-bezier(0,0,0,1)',
        strip: 'rise 250ms cubic-bezier(0,0,0,1)',
        menu: 'drop 167ms cubic-bezier(0,0,0,1)',
        arrive: 'arrive 300ms cubic-bezier(0,0,0,1)',
        new: 'new 5s ease-out',
      },
    },
  },
  plugins: [
    // Not in `screens`: a height there turns off every `min-[…]:` and `max-[…]:` without an error.
    ({ addVariant }) => {
      addVariant('low', '@media (max-height: 600px)')
      addVariant('high', '@media (min-height: 840px)')
    },
  ],
}
