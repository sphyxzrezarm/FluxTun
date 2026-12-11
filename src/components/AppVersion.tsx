import { formatAppVersion } from "../lib/version";

export function AppVersion({ version, isBeta }: { version: string; isBeta: boolean }) {
  const stable = formatAppVersion(version, false);
  const beta = isBeta ? formatAppVersion(version, true).slice(stable.length) : "";
  return (
    <span className="tabular-nums whitespace-nowrap">
      {stable}
      {beta ? <span className="opacity-65">{beta}</span> : null}
    </span>
  );
}
