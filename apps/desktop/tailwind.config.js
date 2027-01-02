/** The colours, the letters and the sizes of the start page come from a design kit of January 2027 (issue 95). */
/** @type {import('tailwindcss').Config} */
export default {
  content: ['./index.html', './src/**/*.{ts,tsx}'],
  theme: {
    /** Widths of the page. From `two` on, two devices stand beside each other. */
    screens: { two: '600px', mid: '860px', wide: '1008px', full: '1440px', huge: '1900px' },
    extend: {
      // The page is 1440 wide at most. In a wider window title, cards, strip and this PC keep the same two edges.
      padding: { page: 'max(clamp(2rem, 3.125vw, 3rem), calc(50% - 720px))' },
      fontFamily: {
        sans: ['Inter', '"Segoe UI"', 'system-ui', 'sans-serif'],
        display: ['Inter', '"Segoe UI"', 'system-ui', 'sans-serif'],
      },
      fontSize: {
        title: ['28px', '36px'], name: ['18px', '24px'], head: ['16px', '24px'],
        sm: ['14px', '20px'], note: ['13px', '18px'], tiny: ['12px', '16px'],
      },
      colors: {
        ground: '#050c11', low: '#0a141b', card: '#101b23', high: '#1d303b', top: '#294250',
        /** `edge` is for the edge of a text field and never for text. `off` is a switch that is off. */
        line: '#26343d', edge: '#6b818c', off: '#8499a3',
        ink: '#f7f9fa', soft: '#cfdbe1', quiet: '#abc0ca',
        accent: { DEFAULT: '#50f5b7', ink: '#031912', deep: '#0b382b', soft: '#83ffd1' },
        warn: { DEFAULT: '#f1c16f', deep: '#362a10' },
        fail: { DEFAULT: '#ffaba9', deep: '#471c20' },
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
