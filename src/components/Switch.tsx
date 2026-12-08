export function Switch({ label, on, onChange }: { label: string; on: boolean; onChange: (value: boolean) => void }) {
  return (
    <button className={on ? "switch on" : "switch"} role="switch" aria-checked={on} onClick={() => onChange(!on)}>
      <span>{label}</span>
      <span className={`knob glass-toggle-track${on ? " is-on" : ""}`}><i className="glass-toggle-knob" /></span>
    </button>
  );
}
