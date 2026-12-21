import { useState, useEffect } from "react";
import { Button } from "@/components/ui/button";
import { api } from "@/services/api";
import { AlertTriangle, Clock, ShieldAlert, X } from "lucide-react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { listen } from "@tauri-apps/api/event";
import { useDarkMode } from "@/hooks/useDarkMode";
import type { ActiveBlockContext, BlockReason } from "@/types";

function formatMinutesSeconds(totalSeconds: number): string {
  const mins = Math.floor(totalSeconds / 60);
  const secs = totalSeconds % 60;
  return `${String(mins).padStart(2, "0")}:${String(secs).padStart(2, "0")}`;
}

function formatDurationShort(totalSeconds: number): string {
  const mins = Math.floor(totalSeconds / 60);
  if (mins < 60) return `${mins}m`;
  const h = Math.floor(mins / 60);
  const m = mins % 60;
  return m > 0 ? `${h}h ${m}m` : `${h}h`;
}

export function LimitPopupPage() {
  useDarkMode();

  const params = new URLSearchParams(window.location.search);
  const initialApp = params.get("app") ?? "Unknown";
  const initialReason: BlockReason =
    params.get("reason") === "focus_mode" ? "focus_mode" : "daily_limit";

  const [context, setContext] = useState<ActiveBlockContext | null>(null);
  const [appName, setAppName] = useState(initialApp);
  const [reason, setReason] = useState<BlockReason>(initialReason);
  const [focusRemaining, setFocusRemaining] = useState<number | null>(null);
  const [isLoading, setIsLoading] = useState(false);
  const [emergencyRemaining, setEmergencyRemaining] = useState(0);
  const [configuredDuration, setConfiguredDuration] = useState(10);

  useEffect(() => {
    api
      .getActiveBlockContext()
      .then((ctx) => {
        if (ctx) {
          setContext(ctx);
          setAppName(ctx.app_name);
          setReason(ctx.reason);
          setFocusRemaining(ctx.focus_remaining_seconds);
        }
      })
      .catch(() => {});

    api
      .getFocusSettings()
      .then((s) => setConfiguredDuration(s.emergency_access_minutes ?? 10))
      .catch(() => setConfiguredDuration(10));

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
          unlisten = fn;
        })
        .catch(() => {});
    }

    return () => {
      if (unlisten) unlisten();
    };
  }, []);

  useEffect(() => {
    api
      .getEmergencyAccessRemaining(appName)
      .then(setEmergencyRemaining)
      .catch(() => setEmergencyRemaining(0));
  }, [appName]);

  useEffect(() => {
    if (reason !== "focus_mode" || focusRemaining === null || focusRemaining <= 0) {
      return;
    }
    const timer = setInterval(() => {
      setFocusRemaining((prev) => (prev !== null && prev > 0 ? prev - 1 : 0));
    }, 1000);
    return () => clearInterval(timer);
  }, [reason, focusRemaining]);

  const closeSelf = async () => {
    try {
      if (typeof window !== "undefined" && "__TAURI_INTERNALS__" in window) {
        await getCurrentWindow().close();
      }
    } catch {
      // noop
    }
  };

  const handleQuitApp = async () => {
    setIsLoading(true);
    try {
      await api.quitBlockedApp(appName);
    } catch {
      // Best effort
    } finally {
      setIsLoading(false);
    }
    await closeSelf();
  };

  const handleEmergencyUse = async () => {
    setIsLoading(true);
    try {
      await api.grantEmergencyAccess(appName);
    } catch {
      // Best effort
    } finally {
      setIsLoading(false);
    }
    await closeSelf();
  };

  const handleEndFocus = async () => {
    setIsLoading(true);
    try {
      await api.stopFocusSession();
    } catch {
      // Best effort
    } finally {
      setIsLoading(false);
    }
    await closeSelf();
  };

  const isFocusBlock = reason === "focus_mode";

  return (
    <div
      className="h-screen w-screen flex flex-col justify-between bg-background text-foreground p-6 select-none border border-border"
      data-tauri-drag-region
    >
      {/* Top Header / Status */}
      <div className="flex items-center justify-between border-b border-border pb-3">
        <div className="flex items-center gap-2 pointer-events-none">
          <div className="w-2 h-2 bg-destructive animate-pulse" />
          <span className="font-mono text-[11px] uppercase tracking-widest text-muted-foreground">
            {isFocusBlock ? "Focus Mode Active" : "Limit Enforcement"}
          </span>
        </div>
        <div className="flex items-center gap-2">
          {isFocusBlock ? (
            <ShieldAlert className="w-4 h-4 text-foreground pointer-events-none" />
          ) : (
            <AlertTriangle className="w-4 h-4 text-destructive pointer-events-none" />
          )}
          <button
            type="button"
            onClick={closeSelf}
            aria-label="Dismiss popup"
            className="p-1 text-muted-foreground hover:text-foreground transition-colors cursor-pointer"
          >
            <X className="w-3.5 h-3.5" />
          </button>
        </div>
      </div>

      {/* Main Content */}
      <div className="my-auto py-2 pointer-events-none">
        <p className="font-mono text-[11px] uppercase tracking-wider text-muted-foreground mb-1">
          {isFocusBlock
            ? context?.schedule_name
              ? `Scheduled Focus · ${context.schedule_name}`
              : "Restricted During Focus Session"
            : "Daily Allowance Exceeded"}
        </p>
        <h1 className="font-serif text-2xl font-normal tracking-tight text-foreground mb-2">
          {appName}
        </h1>
        {isFocusBlock ? (
          <p className="font-sans text-xs text-muted-foreground leading-relaxed">
            Access to this application is blocked while your focus session is running.
            {focusRemaining !== null && focusRemaining > 0 && (
              <span className="block mt-2 font-mono text-foreground">
                Focus remaining: {formatMinutesSeconds(focusRemaining)}
              </span>
            )}
          </p>
        ) : (
          <p className="font-sans text-xs text-muted-foreground leading-relaxed">
            Access to this application is restricted in accordance with your daily limit.
            {context?.limit_minutes != null && (
              <span className="block mt-2 font-mono text-foreground">
                Used {formatDurationShort(context.used_seconds)} / {formatDurationShort(context.limit_minutes * 60)} today
              </span>
            )}
          </p>
        )}
      </div>

      {/* Action Buttons */}
      <div className="space-y-2 pt-2">
        <Button
          variant="destructive"
          size="lg"
          className="w-full rounded-none font-sans font-medium text-destructive-foreground tracking-wide text-xs uppercase cursor-pointer"
          onClick={handleQuitApp}
          disabled={isLoading}
        >
          <X className="w-3.5 h-3.5 mr-1.5" />
          {isFocusBlock ? "Close App & Return to Focus" : "Quit Application"}
        </Button>
        <Button
          variant="outline"
          size="lg"
          className="w-full rounded-none font-sans font-medium border-border hover:bg-secondary text-foreground tracking-wide text-xs uppercase cursor-pointer"
          onClick={handleEmergencyUse}
          disabled={isLoading}
        >
          <Clock className="w-3.5 h-3.5 mr-1.5" />
          {emergencyRemaining > 0 ? (
            <span>
              Emergency Access (<span className="font-mono">{Math.ceil(emergencyRemaining / 60)}m</span> left)
            </span>
          ) : (
            <span>
              {isFocusBlock
                ? `Temporary Pass (${configuredDuration} Min)`
                : `Emergency Access (${configuredDuration} Min)`}
            </span>
          )}
        </Button>
        {isFocusBlock && (
          <button
            type="button"
            onClick={handleEndFocus}
            disabled={isLoading}
            className="w-full py-1.5 font-mono text-[10px] uppercase tracking-wider text-muted-foreground hover:text-foreground transition-colors cursor-pointer disabled:opacity-50"
          >
            End Focus Session
          </button>
        )}
      </div>

      {/* Footer Info */}
      <p className="font-mono text-[10px] text-muted-foreground text-center pt-2 border-t border-border/60 pointer-events-none">
        {isFocusBlock
          ? `Temporary pass allows ${configuredDuration} minutes without stopping your timer.`
          : `Emergency access grants a single ${configuredDuration}-minute pass.`}
      </p>
    </div>
  );
}
