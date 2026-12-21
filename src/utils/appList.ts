import type { App, InstalledApp } from "../types";

export interface SelectableApp {
  /** Display name shown in picker lists */
  name: string;
  /** Canonical tracked name used in usage tracking & DB limits */
  trackedName: string;
  icon: string | null;
  categories: string[];
}

/**
 * Merge installed OS apps with apps previously seen by the usage tracker,
 * excluding Zenith itself and deduplicating by canonical tracked name.
 */
export function mergeSelectableApps(
  installedApps: InstalledApp[],
  trackedApps: App[] = [],
): SelectableApp[] {
  const byKey = new Map<string, SelectableApp>();

  for (const app of installedApps) {
    const trackedName = (app.tracked_name ?? app.name).trim();
    if (!trackedName || trackedName.toLowerCase() === "zenith") continue;
    const key = trackedName.toLowerCase();
    if (!byKey.has(key)) {
      byKey.set(key, {
        name: app.name,
        trackedName,
        icon: app.icon ?? null,
        categories: app.categories ?? [],
      });
    }
  }

  for (const app of trackedApps) {
    const name = app.name.trim();
    if (!name || name.toLowerCase() === "zenith") continue;
    const key = name.toLowerCase();
    if (!byKey.has(key)) {
      byKey.set(key, {
        name,
        trackedName: name,
        icon: app.icon_path ?? null,
        categories: app.category ? [app.category] : [],
      });
    }
  }

  return Array.from(byKey.values()).sort((a, b) =>
    a.name.toLowerCase().localeCompare(b.name.toLowerCase()),
  );
}
