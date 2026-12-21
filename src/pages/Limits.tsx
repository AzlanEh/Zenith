import { CheckCircle2, Plus, Search, Trash2 } from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import { toast } from "sonner";
import { AppIcon } from "../components/AppIcon";
import { CategoryManager } from "../components/CategoryManager";
import { ErrorBoundary } from "../components/ErrorBoundary";
import {
  Dialog,
  DialogContent,
  DialogTitle,
  DialogTrigger,
} from "../components/ui/dialog";
import { Switch } from "../components/ui/switch";
import {
  useAppLimitsStatus,
  useSetAppLimit,
  useRemoveAppLimit,
} from "../queries";
import { api } from "../services/api";
import { mergeSelectableApps } from "../utils/appList";
import { logger } from "../utils/logger";
import type { App, AppLimitStatus, InstalledApp } from "../types";

const LIMIT_PRESETS = [15, 30, 60, 120];

function formatMinutes(minutes: number): string {
  if (minutes < 60) return `${minutes}m`;
  const h = Math.floor(minutes / 60);
  const m = minutes % 60;
  return m > 0 ? `${h}h ${m}m` : `${h}h`;
}

function formatSecondsCompact(seconds: number): string {
  if (seconds < 60) return `${seconds}s`;
  return formatMinutes(Math.floor(seconds / 60));
}

export function Limits() {
  const { data: appLimits = [] } = useAppLimitsStatus();
  const setAppLimitMutation = useSetAppLimit();
  const removeAppLimitMutation = useRemoveAppLimit();

  const [installedApps, setInstalledApps] = useState<InstalledApp[]>([]);
  const [trackedApps, setTrackedApps] = useState<App[]>([]);
  const [searchQuery, setSearchQuery] = useState("");
  const [isAddOpen, setIsAddOpen] = useState(false);
  const [selectedApps, setSelectedApps] = useState<string[]>([]);
  const [defaultAddMinutes, setDefaultAddMinutes] = useState(60);
  const [defaultAddBlock, setDefaultAddBlock] = useState(true);
  const [activeCategory, setActiveCategory] = useState<string>("All");
  const [displayLimit, setDisplayLimit] = useState(40);
  const [draftMinutes, setDraftMinutes] = useState<Record<string, number>>({});
  const commitTimers = useRef<Record<string, ReturnType<typeof setTimeout>>>({});

  useEffect(() => {
    setDisplayLimit(40);
    if (!isAddOpen) {
      setSearchQuery("");
      setSelectedApps([]);
      setActiveCategory("All");
      setDefaultAddMinutes(60);
      setDefaultAddBlock(true);
    }
  }, [isAddOpen, searchQuery, activeCategory]);

  useEffect(() => {
    let mounted = true;
    Promise.allSettled([
      api.getInstalledApps(),
      typeof api.getAllApps === "function" ? api.getAllApps() : Promise.resolve([]),
    ]).then(([installedRes, trackedRes]) => {
      if (!mounted) return;
      if (installedRes.status === "fulfilled") {
        setInstalledApps(installedRes.value);
      } else {
        logger.error("Failed to load installed apps:", installedRes.reason);
        toast.error("Failed to load installed apps");
      }
      if (trackedRes.status === "fulfilled") {
        setTrackedApps(trackedRes.value);
      }
    });
    return () => {
      mounted = false;
      Object.values(commitTimers.current).forEach(clearTimeout);
    };
  }, []);

  const commitLimit = async (
    appName: string,
    minutes: number,
    blockWhenExceeded: boolean,
  ) => {
    try {
      await setAppLimitMutation.mutateAsync({
        appName,
        minutes,
        blockWhenExceeded,
      });
    } catch (e) {
      logger.error("Failed to update app limit:", e);
      toast.error(`Failed to update limit for ${appName}`);
    }
  };

  const handleSliderChange = (app: AppLimitStatus, nextMinutes: number) => {
    setDraftMinutes((prev) => ({ ...prev, [app.app_name]: nextMinutes }));
    clearTimeout(commitTimers.current[app.app_name]);
    commitTimers.current[app.app_name] = setTimeout(() => {
      commitLimit(app.app_name, nextMinutes, app.block_when_exceeded);
    }, 150);
  };

  const handleSliderCommit = (app: AppLimitStatus) => {
    const pending = draftMinutes[app.app_name];
    if (pending !== undefined && pending !== app.daily_limit_minutes) {
      clearTimeout(commitTimers.current[app.app_name]);
      commitLimit(app.app_name, pending, app.block_when_exceeded);
    }
  };

  const handleRemoveLimit = async (appName: string) => {
    try {
      await removeAppLimitMutation.mutateAsync(appName);
      toast.success(`Removed limit for ${appName}`);
    } catch (e) {
      logger.error("Failed to remove app limit:", e);
      toast.error(`Failed to remove limit for ${appName}`);
    }
  };

  const handleAddSelected = async () => {
    if (selectedApps.length === 0) return;
    try {
      await Promise.all(
        selectedApps.map((name) =>
          setAppLimitMutation.mutateAsync({
            appName: name,
            minutes: defaultAddMinutes,
            blockWhenExceeded: defaultAddBlock,
          }),
        ),
      );
      toast.success(
        `Added limit for ${selectedApps.length} application${selectedApps.length === 1 ? "" : "s"}`,
      );
      setIsAddOpen(false);
    } catch (e) {
      logger.error("Failed to add app limits:", e);
      toast.error("Failed to add some app limits");
    }
  };

  // Build name & tracked_name -> icon hint map
  const iconMap = useMemo(() => {
    const map = new Map<string, string | null>();
    for (const a of installedApps) {
      map.set(a.name.toLowerCase(), a.icon ?? null);
      if (a.tracked_name) {
        map.set(a.tracked_name.toLowerCase(), a.icon ?? null);
      }
    }
    return map;
  }, [installedApps]);

  const selectableApps = useMemo(
    () => mergeSelectableApps(installedApps, trackedApps),
    [installedApps, trackedApps],
  );

  const limitedKeys = useMemo(
    () => new Set(appLimits.map((l) => l.app_name.toLowerCase())),
    [appLimits],
  );

  const filteredAvailableApps = useMemo(() => {
    const q = searchQuery.toLowerCase().trim();
    return selectableApps.filter((app) => {
      const notLimited =
        !limitedKeys.has(app.trackedName.toLowerCase()) &&
        !limitedKeys.has(app.name.toLowerCase());
      const matchesSearch =
        !q ||
        app.name.toLowerCase().includes(q) ||
        app.trackedName.toLowerCase().includes(q);
      return notLimited && matchesSearch;
    });
  }, [selectableApps, limitedKeys, searchQuery]);

  const categoryOptions = useMemo(
    (): string[] => [
      "All",
      ...Array.from(
        new Set(
          filteredAvailableApps
            .map((a) => a.categories?.[0] || "Uncategorized")
            .filter(Boolean),
        ),
      ),
    ],
    [filteredAvailableApps],
  );

  const appsForCategory = useMemo(() => {
    if (activeCategory === "All") return filteredAvailableApps;
    return filteredAvailableApps.filter(
      (app) => (app.categories?.[0] || "Uncategorized") === activeCategory,
    );
  }, [filteredAvailableApps, activeCategory]);

  const displayedApps = useMemo(
    () => appsForCategory.slice(0, displayLimit),
    [appsForCategory, displayLimit],
  );

  const handleModalScroll = (e: React.UIEvent<HTMLDivElement>) => {
    const { scrollTop, clientHeight, scrollHeight } = e.currentTarget;
    if (scrollTop + clientHeight >= scrollHeight - 300) {
      setDisplayLimit((prev) => Math.min(appsForCategory.length, prev + 40));
    }
  };

  return (
    <ErrorBoundary>
      <div className="p-4 lg:p-8 max-w-5xl mx-auto flex flex-col gap-8 pb-20 w-full animate-in fade-in slide-in-from-bottom-4 duration-500">
        {/* Daily App Limits */}
        <section className="glass-panel p-6 md:p-8 rounded-none">
          <div className="flex items-center justify-between mb-6">
            <div>
              <h3 className="text-xl font-serif-accent text-foreground">
                Daily App Limits
              </h3>
              <p className="text-sm text-muted-foreground mt-1">
                Set daily time budgets and optionally enforce blocking when exceeded.
              </p>
            </div>

            <Dialog open={isAddOpen} onOpenChange={setIsAddOpen}>
              <DialogTrigger asChild>
                <button className="text-sm font-medium text-primary hover:underline flex items-center gap-1 cursor-pointer">
                  <Plus className="w-4 h-4" />
                  Add App
                </button>
              </DialogTrigger>
              <DialogContent className="max-w-2xl bg-background border-border shadow-2xl flex flex-col max-h-[90vh] p-0 gap-0 overflow-hidden rounded-none [&>button]:hidden">
                {/* Header & Search */}
                <div className="p-8 space-y-6 border-b border-border bg-secondary/10 relative">
                  <div className="flex justify-between items-center">
                    <div>
                      <DialogTitle className="text-3xl font-serif-accent italic leading-none text-foreground">
                        Add Application
                      </DialogTitle>
                      <p className="text-[0.65rem] font-mono uppercase tracking-[0.3em] text-muted-foreground mt-2">
                        Constraint selection module
                      </p>
                    </div>
                    <button
                      onClick={() => setIsAddOpen(false)}
                      aria-label="Close dialog"
                      className="text-muted-foreground hover:text-foreground transition-colors cursor-pointer"
                    >
                      <Plus className="w-6 h-6 rotate-45" />
                    </button>
                  </div>
                  <div className="relative">
                    <Search className="absolute left-4 top-1/2 -translate-y-1/2 w-5 h-5 text-muted-foreground" />
                    <input
                      type="text"
                      className="w-full bg-secondary/20 border-0 border-b-2 border-border/50 focus:border-primary focus:ring-0 text-foreground pl-12 py-4 text-sm tracking-wide transition-all placeholder:text-muted-foreground outline-none"
                      placeholder="Search apps..."
                      value={searchQuery}
                      onChange={(e) => setSearchQuery(e.target.value)}
                    />
                  </div>
                </div>

                {/* Content Area */}
                <div
                  className="flex-1 overflow-y-auto p-8 custom-scrollbar bg-background"
                  onScroll={handleModalScroll}
                >
                  {/* Category Filter Chips */}
                  <div className="flex gap-2 mb-6 overflow-x-auto pb-2 scrollbar-hide">
                    {categoryOptions.map((category) => (
                      <button
                        key={category}
                        onClick={() => setActiveCategory(category)}
                        className={`whitespace-nowrap px-4 py-1.5 text-[0.65rem] font-mono uppercase tracking-widest transition-all rounded-none cursor-pointer ${
                          activeCategory === category
                            ? "bg-foreground text-background"
                            : "border border-border text-muted-foreground hover:text-foreground hover:border-foreground"
                        }`}
                      >
                        {category}
                      </button>
                    ))}
                  </div>

                  <div className="space-y-2">
                    {appsForCategory.length === 0 ? (
                      <div className="text-center py-12 text-muted-foreground text-sm font-mono uppercase tracking-widest">
                        No applications found
                      </div>
                    ) : (
                      displayedApps.map((app) => {
                        const isSelected = selectedApps.includes(app.trackedName);
                        return (
                          <div
                            key={app.trackedName}
                            onClick={() => {
                              setSelectedApps((prev) =>
                                prev.includes(app.trackedName)
                                  ? prev.filter((n) => n !== app.trackedName)
                                  : [...prev, app.trackedName],
                              );
                            }}
                            className={`flex items-center justify-between p-4 transition-colors group cursor-pointer rounded-none ${
                              isSelected
                                ? "bg-primary text-primary-foreground"
                                : "bg-secondary/10 hover:bg-secondary/30 text-foreground"
                            }`}
                          >
                            <div className="flex items-center gap-4">
                              <div
                                className={`w-10 h-10 flex items-center justify-center p-1 rounded-none ${isSelected ? "bg-primary-foreground/20" : "bg-background border border-border"}`}
                              >
                                <AppIcon
                                  appName={app.trackedName}
                                  iconHint={app.icon ?? undefined}
                                  className="w-full h-full object-contain"
                                />
                              </div>
                              <div>
                                <span className="text-sm font-medium block">
                                  {app.name}
                                </span>
                                <span
                                  className={`text-[0.6rem] font-mono uppercase tracking-wider opacity-60 ${!isSelected && "text-muted-foreground"}`}
                                >
                                  {app.categories?.[0] || "Uncategorized"}
                                </span>
                              </div>
                            </div>
                            {isSelected ? (
                              <CheckCircle2 className="w-5 h-5 fill-current" />
                            ) : (
                              <div className="w-5 h-5 border-2 border-muted-foreground group-hover:border-primary transition-colors"></div>
                            )}
                          </div>
                        );
                      })
                    )}
                  </div>
                </div>

                {/* Footer: Initial Limit Config & Actions */}
                <div className="p-6 md:p-8 bg-secondary/10 border-t border-border flex flex-col gap-4 mt-auto">
                  <div className="flex flex-wrap items-center justify-between gap-4">
                    <div className="flex items-center gap-2">
                      <span className="text-[0.65rem] font-mono uppercase tracking-wider text-muted-foreground">
                        Daily Limit:
                      </span>
                      {LIMIT_PRESETS.map((mins) => (
                        <button
                          key={mins}
                          type="button"
                          onClick={() => setDefaultAddMinutes(mins)}
                          className={`px-2.5 py-1 text-xs font-mono border transition-colors cursor-pointer ${
                            defaultAddMinutes === mins
                              ? "bg-foreground text-background border-foreground font-bold"
                              : "bg-background text-muted-foreground border-border hover:border-foreground"
                          }`}
                        >
                          {formatMinutes(mins)}
                        </button>
                      ))}
                    </div>
                    <label className="flex items-center gap-2.5 cursor-pointer">
                      <span className="text-[0.65rem] font-mono uppercase tracking-wider text-muted-foreground">
                        Block when exceeded
                      </span>
                      <Switch
                        checked={defaultAddBlock}
                        onCheckedChange={setDefaultAddBlock}
                      />
                    </label>
                  </div>

                  <div className="flex items-center justify-between">
                    <span className="text-[0.65rem] font-mono text-muted-foreground uppercase tracking-wider">
                      {selectedApps.length} application
                      {selectedApps.length !== 1 && "s"} selected
                    </span>
                    <div className="flex gap-4">
                      <button
                        onClick={() => setIsAddOpen(false)}
                        className="px-6 py-3 text-[0.7rem] font-mono uppercase tracking-[0.2em] text-muted-foreground hover:text-foreground transition-colors cursor-pointer"
                      >
                        Cancel
                      </button>
                      <button
                        disabled={selectedApps.length === 0}
                        onClick={handleAddSelected}
                        className="px-8 py-3 text-[0.7rem] font-mono uppercase tracking-[0.2em] bg-primary text-primary-foreground hover:opacity-90 transition-opacity disabled:opacity-50 disabled:cursor-not-allowed cursor-pointer"
                      >
                        Add Selected
                      </button>
                    </div>
                  </div>
                </div>
              </DialogContent>
            </Dialog>
          </div>

          <div className="flex flex-col gap-4">
            {appLimits.length === 0 && (
              <div className="text-center p-8 border border-dashed border-border rounded-none text-muted-foreground">
                <p>No app limits set. Click "Add App" to start.</p>
              </div>
            )}
            {appLimits.map((app) => {
              const displayedMinutes =
                draftMinutes[app.app_name] ?? app.daily_limit_minutes;
              const usedSeconds = app.used_seconds ?? 0;
              const limitSeconds = displayedMinutes * 60;
              const progressPct =
                limitSeconds > 0
                  ? Math.min(100, Math.round((usedSeconds / limitSeconds) * 100))
                  : 0;
              const isExceeded = app.is_exceeded ?? (limitSeconds > 0 && usedSeconds >= limitSeconds);

              return (
                <div
                  key={app.id}
                  className="flex flex-col gap-4 p-5 border border-border bg-secondary/10 hover:bg-secondary/20 transition-colors rounded-none"
                >
                  <div className="flex flex-col md:flex-row md:items-center gap-4">
                    <div className="flex items-center gap-4 min-w-[210px]">
                      <div className="size-10 bg-background border border-border flex items-center justify-center shrink-0 rounded-none p-1">
                        <AppIcon
                          appName={app.app_name}
                          iconHint={
                            iconMap.get(app.app_name.toLowerCase()) || undefined
                          }
                          className="w-full h-full object-contain"
                        />
                      </div>
                      <div className="flex flex-col min-w-0">
                        <span className="font-medium text-foreground truncate">
                          {app.app_name}
                        </span>
                        <span className="text-[0.65rem] font-mono uppercase tracking-wider text-muted-foreground">
                          {formatSecondsCompact(usedSeconds)} used today
                          {isExceeded && " · Exceeded"}
                        </span>
                      </div>
                    </div>

                    <div className="flex-1 px-0 md:px-4">
                      <div className="flex justify-between items-center mb-2 text-xs font-medium">
                        <span className="text-muted-foreground font-mono">5m</span>
                        <span className="text-foreground font-mono font-bold">
                          {formatMinutes(displayedMinutes)} limit
                        </span>
                        <span className="text-muted-foreground font-mono">4h</span>
                      </div>
                      <input
                        className="w-full cursor-pointer"
                        max={240}
                        min={5}
                        step={5}
                        type="range"
                        aria-label={`Daily limit for ${app.app_name}`}
                        value={displayedMinutes}
                        onChange={(e) =>
                          handleSliderChange(app, parseInt(e.target.value, 10))
                        }
                        onMouseUp={() => handleSliderCommit(app)}
                        onTouchEnd={() => handleSliderCommit(app)}
                      />
                    </div>

                    <div className="flex items-center justify-between md:justify-end gap-4 pt-2 md:pt-0">
                      <label className="flex items-center gap-2.5 cursor-pointer">
                        <span className="text-[0.65rem] font-mono uppercase tracking-wider text-muted-foreground">
                          {app.block_when_exceeded ? "Block" : "Notify"}
                        </span>
                        <input
                          type="checkbox"
                          className="sr-only peer"
                          aria-label={`Block ${app.app_name} when exceeded`}
                          checked={app.block_when_exceeded}
                          onChange={() =>
                            commitLimit(
                              app.app_name,
                              displayedMinutes,
                              !app.block_when_exceeded,
                            )
                          }
                        />
                        <div className="relative w-11 h-6 bg-secondary peer-focus:outline-none rounded-none peer peer-checked:after:translate-x-full peer-checked:after:border-background after:content-[''] after:absolute after:top-[2px] after:left-[2px] after:bg-background after:border-border after:border after:rounded-none after:h-5 after:w-5 after:transition-all peer-checked:bg-foreground"></div>
                      </label>

                      <button
                        type="button"
                        onClick={() => handleRemoveLimit(app.app_name)}
                        aria-label={`Remove limit for ${app.app_name}`}
                        className="p-2 text-muted-foreground hover:text-destructive border border-transparent hover:border-border transition-colors cursor-pointer"
                      >
                        <Trash2 className="w-4 h-4" />
                      </button>
                    </div>
                  </div>

                  {/* Daily Usage Progress Bar */}
                  <div className="w-full h-1.5 bg-background border border-border overflow-hidden">
                    <div
                      className={`h-full transition-all duration-300 ${
                        isExceeded ? "bg-destructive" : "bg-foreground"
                      }`}
                      style={{ width: `${progressPct}%` }}
                    />
                  </div>
                </div>
              );
            })}
          </div>
        </section>

        <CategoryManager />
      </div>
    </ErrorBoundary>
  );
}
