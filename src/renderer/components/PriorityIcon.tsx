// Task priority as an icon (Linear-style): rising bars for Niedrig/Mittel/Hoch, a red alert square for Dringend.
import { CheckIcon, ChevronDownIcon } from "lucide-react";
import { Menu, MenuItem, MenuPopup, MenuTrigger } from "./db/menu";
import { Button } from "./db/button";
import type { Priority } from "../../shared/api";
import { cn } from "../lib/cn";

export const PRIORITIES: { value: Priority; label: string }[] = [
  { value: 4, label: "Dringend" },
  { value: 3, label: "Hoch" },
  { value: 2, label: "Mittel" },
  { value: 1, label: "Niedrig" },
  { value: 0, label: "Keine Priorität" },
];

export function priorityLabel(p: Priority | undefined): string {
  return PRIORITIES.find((x) => x.value === (p ?? 0))!.label;
}

/** 14px glyph; color follows the text except for Dringend. */
export function PriorityIcon({ priority, className }: { priority: Priority | undefined; className?: string }) {
  const p = priority ?? 0;
  if (p === 4) {
    return (
      <svg viewBox="0 0 14 14" aria-hidden className={cn("size-3.5 shrink-0 text-destructive", className)}>
        <rect x="0.5" y="0.5" width="13" height="13" rx="3" fill="currentColor" />
        <rect x="6.1" y="3" width="1.8" height="5" rx="0.9" fill="white" />
        <rect x="6.1" y="9.4" width="1.8" height="1.8" rx="0.9" fill="white" />
      </svg>
    );
  }
  if (p === 0) {
    return (
      <svg viewBox="0 0 14 14" aria-hidden className={cn("size-3.5 shrink-0 text-muted-foreground", className)}>
        {[1.5, 6, 10.5].map((x) => (
          <rect key={x} x={x} y="6.25" width="2" height="1.5" rx="0.75" fill="currentColor" opacity="0.6" />
        ))}
      </svg>
    );
  }
  return (
    <svg viewBox="0 0 14 14" aria-hidden className={cn("size-3.5 shrink-0 text-foreground/75", className)}>
      {[0, 1, 2].map((i) => (
        <rect key={i} x={1.5 + i * 4.5} y={12.5 - (4 + i * 3.5)} width="2.5" height={4 + i * 3.5} rx="0.75" fill="currentColor" opacity={i < p ? 1 : 0.25} />
      ))}
    </svg>
  );
}

/** Rows for a priority menu (DevBench menu item look). */
export function PriorityOptions({ value, onPick, Item }: { value: Priority; onPick: (p: Priority) => void; Item: React.ComponentType<{ onClick: () => void; children: React.ReactNode }> }) {
  return (
    <>
      {PRIORITIES.map((o) => (
        <Item key={o.value} onClick={() => onPick(o.value)}>
          <PriorityIcon priority={o.value} />
          <span className="min-w-0 flex-1">{o.label}</span>
          {value === o.value && <CheckIcon className="ms-auto size-3.5" />}
        </Item>
      ))}
    </>
  );
}

/** Form control (outline button + menu) for editors and proposals. */
export function PrioritySelect({ value, onChange, className }: { value: Priority; onChange: (p: Priority) => void; className?: string }) {
  return (
    <Menu>
      <MenuTrigger render={<Button size="sm" variant="outline" className={cn(value === 4 && "border-destructive/40 text-destructive", className)} />}>
        <PriorityIcon priority={value} />
        {priorityLabel(value)}
        <ChevronDownIcon className="opacity-60" />
      </MenuTrigger>
      <MenuPopup align="start">
        <PriorityOptions value={value} onPick={onChange} Item={MenuItem} />
      </MenuPopup>
    </Menu>
  );
}
