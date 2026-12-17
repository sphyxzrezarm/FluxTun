const SLOTS = 8;

function height(ms: number) {
  if (ms <= 0) return 100;
  return Math.max(18, Math.min(100, Math.round((ms / 320) * 100)));
}

function color(ms: number) {
  if (ms <= 0 || ms >= 300) return "var(--bad)";
  if (ms < 80) return "var(--good)";
  return "var(--slow)";
}

export function PingSparkline({ samples }: { samples: number[] }) {
  const recent = samples.slice(-SLOTS);
  const padded = [...Array(SLOTS - recent.length).fill(null), ...recent] as Array<number | null>;
  return (
    <span className="ping-spark" aria-hidden="true">
      {padded.map((sample, index) => (
        <i
          key={index}
          style={{
            height: sample == null ? "18%" : `${height(sample)}%`,
            background: sample == null ? "var(--stroke)" : color(sample),
          }}
        />
      ))}
    </span>
  );
}
