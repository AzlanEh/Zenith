import { useCallback, useEffect, useState } from "react";
import { Clock, X } from "lucide-react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { listen } from "@tauri-apps/api/event";
import { AppIcon } from "@/components/AppIcon";
import { Button } from "@/components/ui/button";
import { useDarkMode } from "@/hooks/useDarkMode";
import { api } from "@/services/api";
import { logger } from "@/utils/logger";
import type { ActiveBlockContext, BlockReason } from "@/types";

export interface HudViewModel {
  modeLabel: string;
  subtitle: string;
  metricLabel: string;
  metricValue: string;
  progressPercent: number | null;
  primaryLabel: string;
  secondaryLabel: string;
  hintText: string;
}

export interface BuildHudViewModelParams {
  appName: string;
  reason: BlockReason;
  context: ActiveBlockContext | null;
  focusRemaining: number | null;
  emergencyRemaining: number;
  configuredDuration: number;
}

function formatMinutesSeconds(totalSeconds: number): string {
  const safeSeconds = Math.max(0, totalSeconds);
  const mins = Math.floor(safeSeconds / 60);
  const secs = safeSeconds % 60;
  return `${String(mins).padStart(2, "0")}:${String(secs).padStart(2, "0")}`;
}

function formatDurationShort(totalSeconds: number): string {
  const mins = Math.floor(Math.max(0, totalSeconds) / 60);
  if (mins < 60) return `${mins}m`;
  const h = Math.floor(mins / 60);
  const m = mins % 60;
  return m > 0 ? `${h}h ${m}m` : `${h}h`;
}

export function buildHudViewModel(params: BuildHudViewModelParams): HudViewModel {
  const {
    reason,
    context,
    focusRemaining,
    emergencyRemaining,
    configuredDuration,
  } = params;

  const secondaryLabel =
    emergencyRemaining > 0
      ? `Emergency (${Math.ceil(emergencyRemaining / 60)}m left)`
      : reason === "focus_mode"
        ? `Temporary Pass (${configuredDuration}m)`
        : `Emergency (${configuredDuration}m)`;

  if (reason === "focus_mode") {
    return {
      modeLabel: "Focus Active",
      subtitle: context?.schedule_name
        ? `Scheduled · ${context.schedule_name}`
        : "Focus session block",
      metricLabel: "Remaining",
      metricValue:
        focusRemaining !== null && focusRemaining > 0
          ? formatMinutesSeconds(focusRemaining)
          : "Active",
      progressPercent: null,
      primaryLabel: "Close App",
      secondaryLabel,
      hintText: `${configuredDuration}m pass keeps timer running`,
    };
  }

  const limitMinutes = context?.limit_minutes ?? null;
  const usedSeconds = context?.used_seconds ?? 0;
  const hasLimit = limitMinutes !== null && limitMinutes > 0;

  const metricValue =
    limitMinutes !== null
      ? `${formatDurationShort(usedSeconds)} / ${formatDurationShort(limitMinutes * 60)}`
      : context !== null && usedSeconds > 0
        ? formatDurationShort(usedSeconds)
        : "Exceeded";

  const progressPercent = hasLimit
    ? Math.min(100, Math.max(0, Math.round((usedSeconds / (limitMinutes * 60)) * 100)))
    : null;

  return {
    modeLabel: "Limit Reached",
    subtitle: "Daily allowance exceeded",
    metricLabel: "Used today",
    metricValue,
    progressPercent,
    primaryLabel: "Quit App",
    secondaryLabel,
    hintText: `Single ${configuredDuration}m pass · Esc to dismiss`,
  };
}

export function LimitPopupPage() {
  useDarkMode();

  const params = new URLSearchParams(window.location.search);
  const initialApp = params.get("app")?.trim() || "Unknown";
  const initialReason: BlockReason =
    params.get("reason") === "focus_mode" ? "focus_mode" : "daily_limit";

  const [context, setContext] = useState<ActiveBlockContext | null>(null);
  const [appName, setAppName] = useState(initialApp);
  const [reason, setReason] = useState<BlockReason>(initialReason);
  const [focusRemaining, setFocusRemaining] = useState<number | null>(null);
  const [isLoading, setIsLoading] = useState(false);
  const [emergencyRemaining, setEmergencyRemaining] = useState(0);
  const [configuredDuration, setConfiguredDuration] = useState(10);

  const closeSelf = useCallback(async () => {
    try {
      await getCurrentWindow().close();
    } catch (error) {
      logger.warn("HUD close unavailable outside Tauri runtime:", error);
    }
  }, []);

  useEffect(() => {
    let cancelled = false;

    api
      .getActiveBlockContext()
      .then((ctx) => {
        if (!cancelled && ctx) {
          setContext(ctx);
          setAppName(ctx.app_name);
          setReason(ctx.reason);
          setFocusRemaining(ctx.focus_remaining_seconds);
        }
      })
      .catch(() => {});

    api
      .getFocusSettings()
      .then((s) => {
        if (!cancelled) {
          setConfiguredDuration(s.emergency_access_minutes ?? 10);
        }
      })
      .catch(() => {
        if (!cancelled) setConfiguredDuration(10);
      });

    let unlisten: (() => void) | undefined;
    if (typeof window !== "undefined" && "__TAURI_INTERNALS__" in window) {
      listen<ActiveBlockContext>("blocked-app-changed", (event) => {
        const ctx = event.payload;
        setContext(ctx);
        setAppName(ctx.app_name);
        setReason(ctx.reason);
        setFocusRemaining(ctx.focus_remaining_seconds);
        setIsLoading(false);
      })
        .then((fn) => {
          if (cancelled) {
            fn();
          } else {
            unlisten = fn;
          }
        })
        .catch(() => {});
    }

    return () => {
      cancelled = true;
      if (unlisten) unlisten();
    };
  }, []);

  useEffect(() => {
    let cancelled = false;
    api
      .getEmergencyAccessRemaining(appName)
      .then((remaining) => {
        if (!cancelled) setEmergencyRemaining(remaining);
      })
      .catch(() => {
        if (!cancelled) setEmergencyRemaining(0);
      });
    return () => {
      cancelled = true;
    };
  }, [appName]);

  const shouldTickFocus =
    reason === "focus_mode" && focusRemaining !== null && focusRemaining > 0;

  useEffect(() => {
    if (!shouldTickFocus) {
      return;
    }
    const timer = setInterval(() => {
      setFocusRemaining((prev) => (prev !== null && prev > 0 ? prev - 1 : 0));
    }, 1000);
    return () => clearInterval(timer);
  }, [reason, shouldTickFocus]);

  useEffect(() => {
    const handleKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.preventDefault();
        void closeSelf();
      }
    };
    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
  }, [closeSelf]);

  const handleQuitApp = async () => {
    setIsLoading(true);
    try {
      await api.quitBlockedApp(appName);
    } catch (error) {
      logger.error("Failed to quit blocked app:", error);
    } finally {
      setIsLoading(false);
    }
    await closeSelf();
  };

  const handleEmergencyUse = async () => {
    setIsLoading(true);
    try {
      await api.grantEmergencyAccess(appName);
    } catch (error) {
      logger.error("Failed to grant emergency access:", error);
    } finally {
      setIsLoading(false);
    }
    await closeSelf();
  };

  const handleEndFocus = async () => {
    setIsLoading(true);
    try {
      await api.stopFocusSession();
    } catch (error) {
      logger.error("Failed to stop focus session:", error);
    } finally {
      setIsLoading(false);
    }
    await closeSelf();
  };

  const vm = buildHudViewModel({
    appName,
    reason,
    context,
    focusRemaining,
    emergencyRemaining,
    configuredDuration,
  });

  return (
    <div
      role="alertdialog"
      aria-labelledby="hud-app-name"
      aria-describedby="hud-status-summary"
      data-tauri-drag-region
      className="h-screen w-screen flex flex-col justify-between p-3.5 sm:p-4 select-none border border-border hud-shell hud-enter text-foreground overflow-y-auto"
    >
      <div
        data-tauri-drag-region
        className="flex items-center justify-between gap-2 pb-2 border-b border-border/70"
      >
        <div className="flex items-center gap-2 min-w-0 pointer-events-none">
          <span className="relative flex h-2 w-2 shrink-0" aria-hidden="true">
            <span className="motion-safe:animate-ping absolute inline-flex h-full w-full bg-destructive opacity-60" />
            <span className="relative inline-flex h-2 w-2 bg-destructive" />
          </span>
          <span className="font-mono text-[10px] uppercase tracking-[0.14em] text-muted-foreground truncate">
            {vm.modeLabel}
          </span>
        </div>
        <button
          type="button"
          onClick={closeSelf}
          aria-label="Dismiss popup"
          className="h-7 w-7 shrink-0 flex items-center justify-center text-muted-foreground hover:text-foreground hover:bg-secondary/60 transition-colors cursor-pointer"
        >
          <X className="w-3.5 h-3.5" aria-hidden="true" />
        </button>
      </div>

      <div className="my-auto py-2.5 pointer-events-none">
        <div className="flex items-center gap-3 min-w-0">
          <AppIcon
            appName={appName}
            className="h-10 w-10 border border-border bg-card/80 shrink-0"
          />
          <div className="min-w-0 flex-1">
            <p
              id="hud-status-summary"
              className="font-mono text-[10px] uppercase tracking-wider text-muted-foreground truncate"
            >
              {vm.subtitle}
            </p>
            <h1
              id="hud-app-name"
              className="font-serif text-xl sm:text-2xl font-normal tracking-tight truncate"
            >
              {appName}
            </h1>
          </div>
          <div className="font-mono tabular-nums text-right shrink-0">
            <span className="block text-[10px] uppercase tracking-wider text-muted-foreground">
              {vm.metricLabel}
            </span>
            <span className="block text-sm font-medium text-foreground">
              {vm.metricValue}
            </span>
          </div>
        </div>

        {vm.progressPercent !== null && (
          <div
            role="progressbar"
            aria-valuenow={vm.progressPercent}
            aria-valuemin={0}
            aria-valuemax={100}
            aria-label="Daily allowance usage"
            className="mt-3 h-0.5 w-full bg-border overflow-hidden"
          >
            <div
              className="h-full bg-destructive transition-[width] duration-300"
              style={{ width: `${vm.progressPercent}%` }}
            />
          </div>
        )}
      </div>

      <div className="space-y-2 pt-2">
        <div className="grid grid-cols-1 min-[340px]:grid-cols-2 gap-2">
          <Button
            variant="destructive"
            size="sm"
            className="w-full h-9 rounded-none px-3 [&_svg]:size-3.5 font-sans font-medium text-destructive-foreground tracking-wide text-xs uppercase focus-visible:ring-0 focus-visible:ring-offset-0"
            onClick={handleQuitApp}
            disabled={isLoading}
          >
            <X aria-hidden="true" />
            <span className="truncate">{vm.primaryLabel}</span>
          </Button>
          <Button
            variant="outline"
            size="sm"
            className="w-full h-9 rounded-none px-3 [&_svg]:size-3.5 font-sans font-medium border-border hover:bg-secondary text-foreground tracking-wide text-xs uppercase focus-visible:ring-0 focus-visible:ring-offset-0"
            onClick={handleEmergencyUse}
            disabled={isLoading}
          >
            <Clock aria-hidden="true" />
            <span className="truncate">{vm.secondaryLabel}</span>
          </Button>
        </div>

        <div className="flex items-center justify-between gap-2 pt-2 border-t border-border/60">
          <p className="font-mono text-[10px] text-muted-foreground truncate pointer-events-none">
            {vm.hintText}
          </p>
          {reason === "focus_mode" && (
            <button
              type="button"
              onClick={handleEndFocus}
              disabled={isLoading}
              className="min-h-6 px-1.5 shrink-0 font-mono text-[10px] uppercase tracking-wider text-muted-foreground hover:text-foreground transition-colors cursor-pointer disabled:opacity-50"
            >
              End Focus
            </button>
          )}
        </div>
      </div>
    </div>
  );
}
