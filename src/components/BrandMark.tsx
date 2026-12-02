import mark from "../../docs/assets/icon.svg";

export function BrandMark({ size = 28, className = "" }: { size?: number; className?: string }) {
  return (
    <img
      className={`brand-mark shrink-0 ${className}`.trim()}
      src={mark}
      width={size}
      height={size}
      alt=""
      draggable={false}
      style={{ width: size, height: size }}
    />
  );
}
