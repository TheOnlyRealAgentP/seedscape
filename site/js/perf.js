// Device profile: tunes work and memory for phones/tablets vs desktops.
const coarse = typeof matchMedia !== 'undefined' && matchMedia('(pointer: coarse)').matches;
const cores = (typeof navigator !== 'undefined' && navigator.hardwareConcurrency) || 4;
const mem = (typeof navigator !== 'undefined' && navigator.deviceMemory) || (coarse ? 4 : 8);
const saveData = typeof navigator !== 'undefined' && navigator.connection && navigator.connection.saveData;
const low = coarse && (mem <= 3 || cores <= 4);

export const PERF = {
  touch: coarse,
  low,
  saveData: !!saveData,
  // phones throttle hard when every core is pegged; leave headroom for the UI thread
  workers: coarse ? Math.max(2, Math.min(low ? 2 : 4, cores - 1)) : Math.max(2, Math.min(12, cores - 1)),
  dprCap: coarse ? (low ? 1.5 : 2) : 3,
  maxTiles: coarse ? (low ? 220 : 360) : 700,
  pickRadius: coarse ? 26 : 14,
  pixelRatio3d: coarse ? (low ? 1 : 1.5) : 2,
  shadowMap: coarse ? (low ? 0 : 1024) : 2048,
  default3dArea: coarse ? 2 : 2,
};
