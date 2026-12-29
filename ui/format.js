// Tiempos y tamaños legibles.
const number = (n, digits) => n.toLocaleString("es", { minimumFractionDigits: digits, maximumFractionDigits: digits });
export const time = (ms) => (ms < 1000 ? `${Math.round(ms)} ms` : `${number(ms / 1000, ms < 9950 ? 1 : 0)} s`);
export const weight = (n) => (n < 1000 ? `${Math.round(n)} B` : n < 1e6 ? `${number(n / 1000, n < 9950 ? 1 : 0)} kB` : `${number(n / 1e6, 1)} MB`);
