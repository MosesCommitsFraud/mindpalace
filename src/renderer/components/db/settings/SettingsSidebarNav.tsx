// Visual port of DevBench settings/SettingsSidebarNav.tsx: same nav column, search field,
// group headings and SidebarMenuButton rows. Routing, search indexing and preloading are
// replaced by plain props.
import { SearchIcon, XIcon } from "lucide-react";
import { useState, type ComponentType, type ReactNode } from "react";

import { cn } from "../../../lib/cn";
import { Button } from "../button";
import { Kbd } from "../kbd";
import {
  SidebarContent,
  SidebarGroup,
  SidebarInput,
  SidebarMenu,
  SidebarMenuButton,
  SidebarMenuItem,
} from "../sidebar";

export interface SettingsNavItem {
  readonly id: string;
  readonly label: string;
  readonly icon: ComponentType<{ className?: string }>;
}

export interface SettingsNavGroup {
  readonly heading: string;
  readonly headingHidden?: boolean;
  readonly items: ReadonlyArray<SettingsNavItem>;
}

export function SettingsSidebarNav({
  groups,
  activeId,
  onSelect,
  search = true,
  searchPlaceholder = "Suchen",
  footer,
}: {
  groups: ReadonlyArray<SettingsNavGroup>;
  activeId: string;
  onSelect: (id: string) => void;
  /** Show the search field; filters items by label. */
  search?: boolean;
  searchPlaceholder?: string;
  footer?: ReactNode;
}) {
  const [query, setQuery] = useState("");
  const normalized = query.trim().toLowerCase();
  const visibleGroups = normalized
    ? groups
        .map((group) => ({
          ...group,
          items: group.items.filter((item) => item.label.toLowerCase().includes(normalized)),
        }))
        .filter((group) => group.items.length > 0)
    : groups;

  return (
    <nav
      role="navigation"
      className="flex w-60 shrink-0 flex-col border-e bg-sidebar text-sidebar-foreground max-md:w-14"
    >
      <SidebarContent className="overflow-x-hidden">
        <SidebarGroup>
          <div className="flex flex-col gap-2">
            {search ? (
              <div className="flex h-8 items-center gap-2 rounded-md px-2 py-1.5 text-sm font-medium text-sidebar-muted-foreground hover:bg-sidebar-row-hover hover:text-sidebar-foreground max-md:hidden">
                <SearchIcon className="size-4 shrink-0 text-sidebar-muted-foreground/80" />
                <SidebarInput
                  nativeInput
                  type="text"
                  value={query}
                  onChange={(event) => setQuery(event.currentTarget.value)}
                  onKeyDown={(event) => {
                    if (event.key === "Escape" && query) {
                      event.stopPropagation();
                      setQuery("");
                    }
                  }}
                  placeholder={searchPlaceholder}
                  aria-label={searchPlaceholder}
                  className="min-w-0 flex-1"
                />
                {query ? (
                  <Button
                    type="button"
                    size="icon-micro"
                    variant="ghost-muted"
                    className="shrink-0"
                    aria-label="Suche leeren"
                    onClick={() => setQuery("")}
                  >
                    <XIcon className="size-3" />
                  </Button>
                ) : (
                  <Kbd>/</Kbd>
                )}
              </div>
            ) : null}
            {normalized && visibleGroups.length === 0 ? (
              <p
                role="status"
                className="px-2 py-6 text-center text-xs text-sidebar-muted-foreground"
              >
                Keine Einstellungen gefunden
              </p>
            ) : null}
            <div className="flex flex-col gap-4">
              {visibleGroups.map((group, index) => (
                <div
                  key={group.heading}
                  className="flex flex-col gap-1 max-md:border-t max-md:border-sidebar-border max-md:pt-4 max-md:first:border-t-0 max-md:first:pt-0"
                >
                  <h3
                    id={`settings-nav-group-${index}`}
                    className={cn(
                      "px-2 text-xs font-medium text-sidebar-muted-foreground/80",
                      group.headingHidden ? "sr-only" : "max-md:sr-only",
                    )}
                  >
                    {group.heading}
                  </h3>
                  <div role="group" aria-labelledby={`settings-nav-group-${index}`}>
                    <SidebarMenu>
                      {group.items.map((item) => {
                        const Icon = item.icon;
                        const isActive = activeId === item.id;
                        return (
                          <SidebarMenuItem key={item.id}>
                            <SidebarMenuButton
                              aria-current={isActive ? "page" : undefined}
                              isActive={isActive}
                              onClick={() => onSelect(item.id)}
                            >
                              <Icon />
                              <span className="truncate max-md:sr-only">{item.label}</span>
                            </SidebarMenuButton>
                          </SidebarMenuItem>
                        );
                      })}
                    </SidebarMenu>
                  </div>
                </div>
              ))}
            </div>
          </div>
        </SidebarGroup>
      </SidebarContent>
      {footer}
    </nav>
  );
}
