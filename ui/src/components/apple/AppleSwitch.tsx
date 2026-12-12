import { useState } from "react";

export interface AppleSwitchProps {
  checked: boolean;
  onChange: (checked: boolean) => void;
  label?: string;
  disabled?: boolean;
  compact?: boolean;
  accentColor?: string;
  ariaLabel?: string;
}

export function AppleSwitch({
  checked,
  onChange,
  label,
  disabled = false,
  compact = false,
  accentColor = "var(--status-success)",
  ariaLabel,
}: AppleSwitchProps) {
  const [pressed, setPressed] = useState(false);

  const toggle = (e: React.SyntheticEvent) => {
    e.stopPropagation();
    if (disabled) return;
    onChange(!checked);
  };

  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={ariaLabel ?? label ?? "Alternar"}
      disabled={disabled}
      className={`apple-switch-wrap ${compact ? "compact" : ""} ${pressed ? "pressed" : ""} ${
        checked ? "on" : "off"
      }`}
      onPointerDown={(e) => {
        e.stopPropagation();
        if (!disabled) setPressed(true);
      }}
      onPointerUp={() => setPressed(false)}
      onPointerLeave={() => setPressed(false)}
      onPointerCancel={() => setPressed(false)}
      onClick={toggle}
    >
      {label && <span className="apple-switch-label">{label}</span>}
      <span
        className="apple-switch-track"
        style={
          checked
            ? { background: accentColor, borderColor: "rgba(255,255,255,0.22)" }
            : undefined
        }
      >
        <span className="apple-switch-thumb" />
      </span>
    </button>
  );
}
