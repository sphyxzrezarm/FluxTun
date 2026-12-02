export function Switch({ label, on, onChange }: { label: string; on: boolean; onChange: (value: boolean) => void }) {
  return (
    <button className={on ? "switch on" : "switch"} role="switch" aria-checked={on} onClick={() => onChange(!on)}>
      <span>{label}</span>
      <span className="knob"><i /></span>
    </button>
  );
}
