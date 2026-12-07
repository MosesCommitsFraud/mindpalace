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
        aria-label={ariaLabel}
        className={
          variant === "ghost"
            ? `w-auto min-w-0 border-transparent bg-transparent font-medium text-muted-foreground shadow-none hover:bg-accent hover:text-foreground dark:bg-transparent ${className ?? ""}`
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
