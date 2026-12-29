/** From 0 to 100, as people hear it: 0 is a thousandth of the loudest. The other PC counts in the same way. */
export const percent = (peak: number) =>
  Math.round(Math.min(1, Math.max(0, (20 * Math.log10(Math.max(peak, 1e-9)) + 60) / 60)) * 100)

/** How loud it is at the moment. */
export function level(ear: AnalyserNode | null): number {
  if (!ear) return 0
  const samples = new Float32Array(ear.fftSize)
  ear.getFloatTimeDomainData(samples)
  return percent(samples.reduce((peak, sample) => Math.max(peak, Math.abs(sample)), 0))
}
