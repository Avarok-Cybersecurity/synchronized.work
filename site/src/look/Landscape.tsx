import { CONTOUR_PATHS, HEIGHT, RIDGE_PATHS, SHORE_PATH, WIDTH } from './ridges';

/** Decorative. `shore` ends the picture in the page's own colour, for a page that goes on below. */
export function Landscape({ shore }: { shore: boolean }) {
  return (
    <svg className="landscape" viewBox={`0 0 ${WIDTH} ${HEIGHT}`} preserveAspectRatio="none" aria-hidden="true">
      {CONTOUR_PATHS.map((d) => (
        <path key={d} className="contour" d={d} />
      ))}
      {RIDGE_PATHS.map((d, i) => (
        <path key={d} className={`r${i + 1}`} d={d} />
      ))}
      {shore && <path className="r-page" d={SHORE_PATH} />}
    </svg>
  );
}
