// Drag and drop of entries: rows drag the entry id, folders, breadcrumbs, sidebar topics and the
// "Fragen" button accept it.
import { useState } from "react";

export const ENTRY_MIME = "application/x-mp-entry";

/** Drop target for a dragged entry. `over` lights the target while an entry hovers it. */
export function useEntryDrop(onDrop: (entryId: string) => void) {
  const [over, setOver] = useState(false);
  return {
    over,
    props: {
      onDragOver: (e: React.DragEvent) => {
        if (!e.dataTransfer.types.includes(ENTRY_MIME)) return;
        e.preventDefault();
        e.stopPropagation();
        e.dataTransfer.dropEffect = "move";
        setOver(true);
      },
      onDragLeave: (e: React.DragEvent) => {
        // Moving onto a child element fires dragleave on the parent: only reset when really leaving.
        if (!(e.currentTarget as HTMLElement).contains(e.relatedTarget as Node | null)) setOver(false);
      },
      onDrop: (e: React.DragEvent) => {
        setOver(false);
        const id = e.dataTransfer.getData(ENTRY_MIME);
        if (!id) return;
        e.preventDefault();
        e.stopPropagation();
        onDrop(id);
      },
    },
  };
}
