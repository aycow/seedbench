/** Hann-windowed radix-2 FFT. Visualization only. Input is signed stereo PCM. */
export function spectrum(samples: Int16Array, index: number, n = 2048) {
  const x = new Float64Array(n),
    y = new Float64Array(n);
  let j = 0;
  for (let i = 0; i < n; i++) {
    x[j] =
      ((samples[(i + index) * 2] || 0) / 32768) *
      (0.5 - 0.5 * Math.cos((2 * Math.PI * i) / n));
    let bit = n >> 1;
    while (j & bit) {
      j ^= bit;
      bit >>= 1;
    }
    j |= bit;
  }
  for (let m = 2; m <= n; m *= 2) {
    for (let i = 0; i < n; i += m)
      for (let k = 0; k < m / 2; k++) {
        const a = i + k,
          b = a + m / 2,
          t = (-2 * Math.PI * k) / m,
          c = Math.cos(t),
          s = Math.sin(t);
        const re = x[b] * c - y[b] * s,
          im = x[b] * s + y[b] * c;
        x[b] = x[a] - re;
        y[b] = y[a] - im;
        x[a] += re;
        y[a] += im;
      }
  }
  return Array.from(
    x.subarray(0, n / 2),
    (re, i) => 20 * Math.log10(Math.max(1e-6, (Math.hypot(re, y[i]) * 4) / n)),
  );
}
export function peak(data: Int16Array, start: number, frames: number) {
  const max = [0, 0];
  for (let i = 2 * start; i < Math.min(data.length, 2 * (start + frames)); i++)
    max[i % 2] = Math.max(max[i % 2], Math.abs(data[i]) / 32768);
  return max;
}
