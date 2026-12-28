// The landscape's lines: sums of sines from fixed numbers, so the page the build renders and the
// page the browser draws hold the same picture. Pure.

export const WIDTH = 1440;
export const HEIGHT = 800;

/** Height, swing, frequency, phase, and where its peak stands (null: none). Far to near. */
type Ridge = readonly [base: number, swing: number, frequency: number, phase: number, peak: number | null];
const RIDGES: readonly Ridge[] = [
  [330, 46, 1.3, 0.2, 250],
  [410, 52, 1.7, 1.9, 930],
  [500, 56, 2.1, 3.3, 585],
  [600, 48, 2.6, 0.9, 1180],
  [700, 40, 3.2, 4.4, 330],
];
/** The last one has the page's own colour: the landscape ends in the page. */
const SHORE: Ridge = [775, 22, 2.2, 1.2, null];
const PEAK_REACH = 330;

const angle = (x: number) => (x / WIDTH) * Math.PI * 2;

function ridgeY(x: number, [base, swing, f, p, peak]: Ridge): number {
  const t = angle(x);
  const wave = 0.55 * Math.sin(t * f + p) + 0.3 * Math.sin(t * f * 2.3 + p * 1.7) + 0.15 * Math.sin(t * f * 5.1 + p * 0.6);
  const rise = peak === null ? 0 : Math.max(0, 1 - Math.abs(x - peak) / PEAK_REACH) ** 1.6 * swing * 1.5;
  return base - swing * wave - rise;
}

function points(step: number, y: (x: number) => number): string {
  const out: string[] = [];
  for (let x = 0; x <= WIDTH; x += step) out.push(`${x} ${y(x).toFixed(1)}`);
  return out.join('L');
}

const ridge = (r: Ridge) => `M0 ${HEIGHT}L${points(20, (x) => ridgeY(x, r))}L${WIDTH} ${HEIGHT}Z`;
const contour = (base: number, swing: number, f: number, p: number) =>
  `M${points(24, (x) => base + swing * (Math.sin(angle(x) * f + p) + 0.4 * Math.sin(angle(x) * f * 3.1 + p)))}`;

export const RIDGE_PATHS = RIDGES.map(ridge);
export const SHORE_PATH = ridge(SHORE);
export const CONTOUR_PATHS = [contour(210, 26, 1.4, 0.4), contour(262, 34, 1.1, 2.1)];
