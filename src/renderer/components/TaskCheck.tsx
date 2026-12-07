import { Checkbox } from "./db/checkbox";
import { cn } from "../lib/cn";

/** DevBench checkbox for tasks; urgent open tasks get a red ring. */
export function TaskCheck({
  checked,
  onChange,
  urgent,
  size = "md",
  className,
}: {
  checked: boolean;
  onChange: (v: boolean) => void;
  urgent?: boolean;
  size?: "md" | "sm" | "xs";
  className?: string;
}) {
  return (
    <span onClick={(e) => e.stopPropagation()} className="inline-flex shrink-0">
      <Checkbox
        checked={checked}
        onCheckedChange={(v) => onChange(!!v)}
        aria-label={checked ? "Wieder öffnen" : "Erledigt"}
        className={cn(
          size === "sm" && "size-3.5 sm:size-3.5",
          size === "xs" && "size-3 sm:size-3 [&_svg]:size-2.5",
          urgent && !checked && "border-destructive/70",
          className,
        )}
      />
    </span>
  );
}
