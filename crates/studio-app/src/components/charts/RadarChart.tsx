import { radarLabelAnchor, radarPoint, radarPolygon } from "../../lib/radar";

interface RadarChartProps {
  /** Dimensions in display order; `score` is on the 0-100 scale. */
  dimensions: { label: string; score: number }[];
  /**
   * Overlay one polygon per entry instead of the single portrait drawn from
   * `dimensions[].score`. The axes stay those of `dimensions`; each series'
   * `scores` is aligned to them by position.
   */
  series?: { name: string; color: string; scores: number[] }[];
  size?: number;
  color?: string;
}

/**
 * Dependency-free SVG radar chart for the assessment dimensions.
 *
 * A radar shows the *shape* of a portrait — where the text is strong and where it
 * is weak — which a column of bars does not, and the five assessment dimensions are
 * few enough for every axis to stay readable. With `series` the same shape becomes
 * comparable: the polygons share axes, so a gap between two books is a gap in the
 * same dimension, and the legend carries the colors the rest of the page uses.
 */
function RadarChart({
  dimensions,
  series,
  size = 240,
  color = "var(--color-chart)",
}: RadarChartProps) {
  if (dimensions.length < 3) {
    // Fewer than three axes cannot enclose an area; a bar list says the same thing.
    return <p className="text-xs text-text-muted">维度不足，无法绘制雷达图</p>;
  }

  const overlays =
    series ?? [{ name: "", color, scores: dimensions.map((d) => d.score) }];
  const multi = overlays.length > 1;
  const c = size / 2;
  // Leave room outside the outer ring for the labels.
  const radius = c - 46;

  return (
    <div>
      <svg
        role="img"
        aria-label={`统计维度雷达图：${overlays
          .map((s) =>
            [
              s.name ? `${s.name}：` : "",
              ...dimensions.map((d, i) => `${d.label} ${Math.round(s.scores[i] ?? 0)} 分`),
            ].join(" ")
          )
          .join("；")}`}
        viewBox={`0 0 ${size} ${size}`}
        className="w-full max-w-[260px]"
      >
        {/* Rings: 25 / 50 / 75 / 100 */}
        {[0.25, 0.5, 0.75, 1].map((ring) => (
          <polygon
            key={ring}
            points={radarPolygon(c, c, radius * ring, dimensions.map(() => 100))}
            fill="none"
            stroke="var(--color-line)"
            strokeWidth="0.5"
            strokeDasharray="3 3"
          />
        ))}

        {/* Axes */}
        {dimensions.map((_, i) => {
          const outer = radarPoint(c, c, radius, i, dimensions.length, 100);
          return (
            <line
              key={i}
              x1={c}
              y1={c}
              x2={outer.x}
              y2={outer.y}
              stroke="var(--color-line)"
              strokeWidth="0.5"
            />
          );
        })}

        {/* The portraits: light fills so overlaps stay readable */}
        {overlays.map((s, si) => (
          <polygon
            key={si}
            points={radarPolygon(c, c, radius, s.scores)}
            fill={s.color}
            fillOpacity={multi ? 0.1 : 0.18}
            stroke={s.color}
            strokeWidth="2"
            strokeLinejoin="round"
          />
        ))}

        {overlays.map((s, si) =>
          dimensions.map((d, i) => {
            const p = radarPoint(c, c, radius, i, dimensions.length, s.scores[i] ?? 0);
            return (
              <circle key={`${si}-${i}`} cx={p.x} cy={p.y} r="3" fill={s.color}>
                <title>
                  {`${s.name ? `${s.name} · ` : ""}${d.label}: ${Math.round(
                    s.scores[i] ?? 0
                  )} / 100`}
                </title>
              </circle>
            );
          })
        )}

        {/* Labels sit just outside the outer ring. With one portrait the score
            belongs beside the axis; with several it would double up, so the
            points and the legend carry it instead. */}
        {dimensions.map((d, i) => {
          const p = radarPoint(c, c, radius + 14, i, dimensions.length, 100);
          return (
            <text
              key={i}
              x={p.x}
              y={p.y}
              textAnchor={radarLabelAnchor(i, dimensions.length)}
              dominantBaseline="middle"
              className="fill-text-muted"
              fontSize="10"
            >
              {multi
                ? d.label
                : `${d.label} ${Math.round(overlays[0].scores[i] ?? 0)}`}
            </text>
          );
        })}
      </svg>

      {multi && (
        <div className="flex flex-wrap gap-x-4 gap-y-1 mt-2 text-xs">
          {overlays.map((s, i) => (
            <span key={i} className="flex items-center gap-1.5">
              <span
                className="h-2 w-2 rounded-full"
                style={{ background: s.color }}
              />
              <span className="truncate max-w-[10rem]">{s.name}</span>
            </span>
          ))}
        </div>
      )}
    </div>
  );
}

export default RadarChart;
