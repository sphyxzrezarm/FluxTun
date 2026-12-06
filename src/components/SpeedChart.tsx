export function Sparkline({
  values,
  gradientId,
  color,
  colorEnd,
}: {
  values: number[];
  gradientId: string;
  color: string;
  colorEnd?: string;
}) {
  const width = 160;
  const height = 46;
  const series = values.length >= 2 ? values : [0, 0];
  const peak = Math.max(1, ...series);
  const coords = series.map((value, index) => {
    const x = (index / (series.length - 1)) * width;
    const y = height - 2 - (Math.max(0, value) / peak) * (height - 8);
    return { x, y };
  });
  let line = `M${coords[0].x.toFixed(2)} ${coords[0].y.toFixed(2)}`;
  for (let index = 1; index < coords.length; index += 1) {
    const prev = coords[index - 1];
    const curr = coords[index];
    const mid = (prev.x + curr.x) / 2;
    line += ` C${mid.toFixed(2)} ${prev.y.toFixed(2)}, ${mid.toFixed(2)} ${curr.y.toFixed(2)}, ${curr.x.toFixed(2)} ${curr.y.toFixed(2)}`;
  }
  const area = `${line} L${width} ${height} L0 ${height} Z`;
  const fade = colorEnd ?? color;

  return (
    <svg className="spark" viewBox={`0 0 ${width} ${height}`} preserveAspectRatio="none" style={{ height: "100%" }} aria-hidden="true">
      <defs>
        <linearGradient id={gradientId} x1="0" y1="0" x2="0" y2="1">
          <stop offset="0%" stopColor={color} stopOpacity="0.22" />
          <stop offset="100%" stopColor={fade} stopOpacity="0" />
        </linearGradient>
      </defs>
      <path d={area} fill={`url(#${gradientId})`} stroke="none" />
      <path d={line} fill="none" stroke="currentColor" strokeWidth="1.7" strokeLinejoin="round" strokeLinecap="round" vectorEffect="non-scaling-stroke" />
    </svg>
  );
}
