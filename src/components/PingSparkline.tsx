const SLOTS = 7;

function tone(ms: number) {
  if (ms <= 0 || ms > 180) return "bad";
  if (ms < 90) return "good";
  return "slow";
}

function height(ms: number) {
  if (ms <= 0) return 100;
  return Math.max(28, Math.min(100, Math.round((ms / 320) * 100)));
}

export function PingSparkline({ samples }: { samples: number[] }) {
  const recent = samples.slice(-SLOTS);
  if (!recent.some((sample) => sample > 0)) return null;
  const padded = [...Array<number | null>(SLOTS - recent.length).fill(null), ...recent];
  return (
    <span className="ping-spark" aria-hidden="true">
      {padded.map((sample, index) => (
        <i
          key={index}
          className={sample == null ? "empty" : tone(sample)}
          style={sample == null ? undefined : { height: `${height(sample)}%` }}
        />
      ))}
    </span>
  );
}
