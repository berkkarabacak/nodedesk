/** The colours and corners are those of docs/one-app.md. */
/** @type {import('tailwindcss').Config} */
export default {
  content: ['./index.html', './src/**/*.{ts,tsx}'],
  theme: {
    extend: {
      colors: {
        ground: '#09090b',
        card: '#18181b',
        line: '#27272a',
        ink: '#fafafa',
        quiet: '#a1a1aa',
        accent: { DEFAULT: '#6ee7b7', ink: '#022c22' },
        warn: '#fcd34d',
        fail: '#fca5a5',
      },
      borderRadius: { card: '16px' },
      keyframes: {
        late: { from: { opacity: '0' } },
        flow: { to: { strokeDashoffset: '-14' } },
        breathe: { '50%': { opacity: '0.35' } },
      },
      animation: {
        /** Not worth a look if it is over at once. */
        late: 'late 300ms 700ms backwards',
        flow: 'flow 1.4s linear infinite',
        breathe: 'breathe 1.8s ease-in-out infinite',
      },
    },
  },
  plugins: [],
}
