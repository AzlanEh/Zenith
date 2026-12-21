import { describe, it, expect } from "vitest";
import { mergeSelectableApps } from "./appList";

describe("mergeSelectableApps", () => {
  it("excludes Zenith, deduplicates by trackedName, and appends tracked-only apps", () => {
    const result = mergeSelectableApps(
      [
        {
          name: "Zenith",
          exec: "/usr/bin/zenith",
          icon: null,
          desktop_file: "zenith.desktop",
          categories: ["Utility"],
          tracked_name: "Zenith",
        },
        {
          name: "Google Chrome",
          exec: "chrome.exe",
          icon: "chrome.ico",
          desktop_file: "chrome.lnk",
          categories: ["Browsing"],
          tracked_name: "Chrome",
        },
      ],
      [
        {
          id: 1,
          name: "Chrome",
          path: null,
          icon_path: null,
          category: "Browsing",
          is_blocked: false,
          created_at: 0,
        },
        {
          id: 2,
          name: "CustomPortableApp",
          path: null,
          icon_path: null,
          category: "Utilities",
          is_blocked: false,
          created_at: 0,
        },
      ],
    );

    expect(result.map((a) => a.trackedName)).toEqual([
      "CustomPortableApp",
      "Chrome",
    ]);
    expect(result[1].name).toBe("Google Chrome");
  });
});
