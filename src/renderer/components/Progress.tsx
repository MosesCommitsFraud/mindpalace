// Done-share display, kept minimal: a slim line, green check once everything is done. Shared by subtasks, folder
// headings and the topic's details card so progress looks the same everywhere.
import { CheckIcon } from "lucide-react";
import { cn } from "../lib/cn";

/** Green used for "everything done" (text and check). */
export const DONE_TONE = "text-[oklch(0.55_0.14_150)] dark:text-[oklch(0.78_0.14_150)]";

/** The slim line; `className` sets its width. */
export function ProgressLine({ done, total, className }: { done: number; total: number; className?: string }) {
  const share = total ? Math.min(1, done / total) : 0;
  return (
    <span className={cn("block h-1 w-12 overflow-hidden rounded-full bg-foreground/10", className)} aria-hidden>
      <span className="block h-full rounded-full bg-primary transition-[width] duration-300" style={{ width: `${Math.round(share * 100)}%` }} />
    </span>
  );
}

/** Small round green check, shown instead of the line when all is done. */
export function DoneCheck({ className }: { className?: string }) {
  return (
    <span className={cn("grid size-3.5 shrink-0 place-items-center rounded-full bg-current", DONE_TONE, className)} aria-hidden>
      <CheckIcon className="size-2.5 text-background" strokeWidth={3.5} />
    </span>
  );
}

/** Line (or check) plus "3/8". */
export function ProgressCount({ done, total, lineClassName }: { done: number; total: number; lineClassName?: string }) {
  const complete = total > 0 && done >= total;
  return (
    <span className={cn("inline-flex shrink-0 items-center gap-1.5 text-xs whitespace-nowrap tabular-nums", complete ? DONE_TONE : "text-foreground/70")}>
      {complete ? <DoneCheck /> : <ProgressLine done={done} total={total} className={lineClassName} />}
      <span>
        {done}
        <span className="text-muted-foreground">/{total}</span>
      </span>
    </span>
  );
}
