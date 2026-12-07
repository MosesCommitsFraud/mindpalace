import type { ReactNode } from "react";
import { Select, SelectItem, SelectPopup, SelectTrigger, SelectValue } from "./db/select";

/** DevBench Select with a flat option list. */
export function SimpleSelect<T extends string>({
  value,
  onChange,
  options,
  className,
  size = "sm",
  ariaLabel,
  variant,
}: {
  value: T;
  onChange: (v: T) => void;
  options: { value: T; label: ReactNode }[];
  className?: string;
  size?: "sm" | "default";
  ariaLabel?: string;
  variant?: "ghost";
}) {
  const current = options.find((o) => o.value === value);
  return (
    <Select value={value} onValueChange={(v) => v !== null && onChange(v as T)}>
      <SelectTrigger
        size={size}
        variant={variant === "ghost" ? "ghost" : "default"}
        aria-label={ariaLabel}
        // Ghost selects sit inline in toolbars and hints; a faint border and fill keep them recognisable as dropdowns.
        className={
          variant === "ghost"
            ? `w-auto min-w-0 border-border/70 bg-muted/40 font-medium text-muted-foreground shadow-xs/5 [&_svg]:!opacity-100 ${className ?? ""}`
            : className
        }
      >
        <SelectValue>{current?.label}</SelectValue>
      </SelectTrigger>
      <SelectPopup align="end" alignItemWithTrigger={false}>
        {options.map((o) => (
          <SelectItem hideIndicator key={o.value} value={o.value}>
            {o.label}
          </SelectItem>
        ))}
      </SelectPopup>
    </Select>
  );
}
