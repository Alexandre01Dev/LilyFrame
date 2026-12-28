const sorted = values => [...values].sort((a, b) => a - b)
export const median = values => { const v = sorted(values), m = v.length >> 1; return v.length ? (v.length % 2 ? v[m] : (v[m - 1] + v[m]) / 2) : null }
/** The nearest-rank percentile: a value that was measured, never one in between. */
export const percentile = (values, p) => { const v = sorted(values); return v.length ? v[Math.max(0, Math.ceil(p / 100 * v.length - 1e-9) - 1)] : null }
/** Under twenty values the 95th percentile is only the greatest one: it is left out. */
export const summary = values => values.length ? { n: values.length, median: median(values), p95: values.length >= 20 ? percentile(values, 95) : null, min: Math.min(...values), max: Math.max(...values) } : null

/** What a list of image durations (ms, one after the other) says, beside a screen of `hz` images a second. */
export function images(durations, hz, firstUses = []) {
  if (!durations.length) return null
  const period = 1000 / hz, spikes = []; let at = 0, missed = 0, frozen = 0
  for (const d of durations) {
    missed += Math.max(0, Math.round(d / period) - 1)
    if (d > 50) { spikes.push({ at, ms: d, first: firstUses.some(f => at + d >= f && at <= f + 500) }); frozen += d - period }
    at += d
  }
  const slowest = sorted(durations).slice(-Math.max(1, Math.round(durations.length / 100)))
  return { n: durations.length, seconds: at / 1000, median: median(durations), p95: percentile(durations, 95), p99: percentile(durations, 99), p999: durations.length >= 1000 ? percentile(durations, 99.9) : null, max: Math.max(...durations),
    slowest1: slowest.reduce((s, d) => s + d, 0) / slowest.length, missed, over50: spikes.length, over100: spikes.filter(s => s.ms > 100).length, frozen, spikes, every: rhythm(spikes.map(s => s.at)) }
}
/** The time between spikes when it is always about the same (a timer, a garbage collector): four at least, else null. */
export function rhythm(times) {
  if (times.length < 4) return null
  const gaps = times.slice(1).map((t, i) => t - times[i]), mean = gaps.reduce((s, g) => s + g, 0) / gaps.length
  return Math.sqrt(gaps.reduce((s, g) => s + (g - mean) ** 2, 0) / gaps.length) / mean < 0.25 ? mean : null
}
