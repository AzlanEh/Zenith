import {
  Activity,
  Clock,
  Pause,
  Pen,
  Play,
  Settings,
  Shield,
  Square,
  X,
} from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import { toast } from "sonner";
import { AppIcon } from "../components/AppIcon";
import { ErrorBoundary } from "../components/ErrorBoundary";
import { FocusSessionNotes } from "../components/FocusSessionNotes";
import { ManageBlocklistDialog } from "../components/ManageBlocklistDialog";
import {
  Dialog,
  DialogContent,
  DialogTrigger,
} from "../components/ui/dialog";
import { Switch } from "../components/ui/switch";
import { useFocusHistory } from "../hooks/useFocusHistory";
import {
  useFocusSettings,
  useFocusSession,
  useStartFocusSession,
  useStopFocusSession,
  useExtendFocusSession,
  useUpdateFocusSettings,
  useAddFocusBlockedApp,
  useRemoveFocusBlockedApp,
} from "../queries";
import { api } from "../services/api";
import { logger } from "../utils/logger";
import type { App, InstalledApp } from "../types";

const DEFAULT_FOCUS_SECONDS = 25 * 60;
const DURATION_PRESETS = [15, 20, 25, 45, 60];
const EMERGENCY_DURATION_OPTIONS = [10, 15, 20];

export function FocusMode() {
  const { data: settings } = useFocusSettings();
  const { data: focusSession } = useFocusSession();
  const updateFocusSettingsMutation = useUpdateFocusSettings();
  const addFocusBlockedAppMutation = useAddFocusBlockedApp();
  const removeFocusBlockedAppMutation = useRemoveFocusBlockedApp();
  const startFocusSession = useStartFocusSession();
  const stopFocusSession = useStopFocusSession();
  const extendFocusSession = useExtendFocusSession();

  const isFocusActive = !!focusSession?.is_active;

  const [pausedTimeLeft, setPausedTimeLeft] = useState<number | null>(null);
  const [timeLeft, setTimeLeft] = useState(DEFAULT_FOCUS_SECONDS);
  const [totalTime, setTotalTime] = useState(DEFAULT_FOCUS_SECONDS);
  const [sessionIntent, setSessionIntent] = useState("");

  const [installedApps, setInstalledApps] = useState<InstalledApp[]>([]);
  const [trackedApps, setTrackedApps] = useState<App[]>([]);
  const [isManageOpen, setIsManageOpen] = useState(false);
  const [isSettingsOpen, setIsSettingsOpen] = useState(false);
  const [notesOpen, setNotesOpen] = useState(false);
  const { sessions, addSession } = useFocusHistory();

  // Persisted FocusSettings modal state
  const [localFocusMin, setLocalFocusMin] = useState(25);
  const [localEmergencyMin, setLocalEmergencyMin] = useState(10);
  const [localMuteNotifications, setLocalMuteNotifications] = useState(true);
  const [localSessionAlerts, setLocalSessionAlerts] = useState(true);

  const hasReportedCompletion = useRef(false);

  const isPaused = !isFocusActive && pausedTimeLeft !== null;

  useEffect(() => {
    if (settings) {
      setLocalFocusMin(settings.default_duration_minutes);
      setLocalEmergencyMin(settings.emergency_access_minutes ?? 10);
      setLocalMuteNotifications(settings.block_notifications);
      setLocalSessionAlerts(settings.notify_on_start || settings.notify_on_end);
    }
  }, [settings]);

  useEffect(() => {
    if (isFocusActive && focusSession?.end_time) {
      const durationMins =
        focusSession.duration_minutes ??
        ((focusSession.start_time
          ? Math.round((focusSession.end_time - focusSession.start_time) / 60)
          : 25) || 25);
      setTotalTime(durationMins * 60);
      setPausedTimeLeft(null);

      const updateRemaining = () => {
        const nowSec = Math.floor(Date.now() / 1000);
        const remaining = Math.max(0, focusSession.end_time! - nowSec);
        setTimeLeft(remaining);

        if (remaining <= 0 && !hasReportedCompletion.current) {
          hasReportedCompletion.current = true;
          addSession({
            date: new Date().toISOString().split("T")[0],
            duration_minutes: durationMins,
            completed: true,
            scheduled: focusSession.is_scheduled,
          });
          setNotesOpen(true);
          stopFocusSession.mutate();
        }
      };

      updateRemaining();
      const interval = setInterval(updateRemaining, 1000);
      return () => clearInterval(interval);
    } else if (isFocusActive && focusSession?.is_scheduled) {
      setPausedTimeLeft(null);
      const updateElapsed = () => {
        if (!focusSession.start_time) return;
        const nowSec = Math.floor(Date.now() / 1000);
        setTimeLeft(Math.max(0, nowSec - focusSession.start_time));
      };
      updateElapsed();
      const interval = setInterval(updateElapsed, 1000);
      return () => clearInterval(interval);
    } else if (pausedTimeLeft !== null) {
      setTimeLeft(pausedTimeLeft);
    } else {
      hasReportedCompletion.current = false;
      const defaultMin = localFocusMin ?? settings?.default_duration_minutes ?? 25;
      const defaultSec = defaultMin * 60;
      setTimeLeft(defaultSec);
      setTotalTime(defaultSec);
    }
  }, [
    isFocusActive,
    focusSession,
    settings,
    localFocusMin,
    addSession,
    stopFocusSession,
    pausedTimeLeft,
  ]);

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
        logger.error(installedRes.reason);
      }
      if (trackedRes.status === "fulfilled") {
        setTrackedApps(trackedRes.value);
      }
    });
    return () => {
      mounted = false;
    };
  }, []);

  const stats = useMemo(() => {
    const today = new Date().toISOString().split("T")[0];
    const completed = sessions.filter((s) => s.completed);
    const todayCompleted = completed.filter((s) => s.date === today);
    const totalMinutes = completed.reduce((acc, s) => acc + s.duration_minutes, 0);
    const avgMinutes =
      completed.length > 0 ? Math.round(totalMinutes / completed.length) : null;
    const completionRate =
      sessions.length > 0
        ? Math.round((completed.length / sessions.length) * 100)
        : null;
    return {
      todayCount: todayCompleted.length,
      todayMinutes: todayCompleted.reduce((acc, s) => acc + s.duration_minutes, 0),
      avgMinutes,
      completionRate,
      completedCount: completed.length,
    };
  }, [sessions]);

  const handleStart = () => {
    const defaultMin = localFocusMin ?? settings?.default_duration_minutes ?? 25;
    const mins =
      isPaused && pausedTimeLeft !== null
        ? Math.max(1, Math.ceil(pausedTimeLeft / 60))
        : defaultMin;
    setPausedTimeLeft(null);
    startFocusSession.mutate(mins);
  };

  const handlePause = () => {
    setPausedTimeLeft(timeLeft);
    stopFocusSession.mutate();
  };

  const handleReset = () => {
    if (isFocusActive && focusSession?.start_time) {
      const elapsedMins = Math.max(
        1,
        Math.round((Math.floor(Date.now() / 1000) - focusSession.start_time) / 60),
      );
      addSession({
        date: new Date().toISOString().split("T")[0],
        duration_minutes: elapsedMins,
        completed: false,
        scheduled: focusSession.is_scheduled,
      });
    }
    setPausedTimeLeft(null);
    stopFocusSession.mutate();
    const defaultMin = localFocusMin ?? settings?.default_duration_minutes ?? 25;
    const defaultSec = defaultMin * 60;
    setTimeLeft(defaultSec);
    setTotalTime(defaultSec);
  };

  const handleExtend = async (mins: number) => {
    try {
      await extendFocusSession.mutateAsync(mins);
      toast.success(`Extended focus session by ${mins}m`);
    } catch (e) {
      logger.error("Failed to extend focus session", e);
      toast.error("Failed to extend session");
    }
  };

  const handleAddBlockedApp = async (appName: string) => {
    try {
      await addFocusBlockedAppMutation.mutateAsync(appName);
      toast.success(`${appName} added to blocklist`);
    } catch (e) {
      logger.error("Failed to block app", e);
      toast.error("Failed to add app to blocklist");
    }
  };

  const handleSaveBlocklist = async (nextApps: string[]) => {
    if (!settings) return;
    try {
      await updateFocusSettingsMutation.mutateAsync({
        blocked_apps: nextApps,
      });
      toast.success(`Blocklist updated (${nextApps.length} app${nextApps.length === 1 ? "" : "s"})`);
    } catch (e) {
      logger.error("Failed to update blocklist", e);
      toast.error("Failed to update blocklist");
    }
  };

  const handleRemoveBlockedApp = async (appName: string) => {
    try {
      await removeFocusBlockedAppMutation.mutateAsync(appName);
      toast.success(`${appName} removed from blocklist`);
    } catch (e) {
      logger.error("Failed to unblock app", e);
      toast.error("Failed to remove app from blocklist");
    }
  };

  const handleSaveSettings = async () => {
    if (!settings) return;
    const clampedDuration = Math.max(1, Math.min(480, localFocusMin || 25));
    try {
      await updateFocusSettingsMutation.mutateAsync({
        default_duration_minutes: clampedDuration,
        emergency_access_minutes: localEmergencyMin,
        block_notifications: localMuteNotifications,
        notify_on_start: localSessionAlerts,
        notify_on_end: localSessionAlerts,
      });

      if (!isFocusActive && pausedTimeLeft === null) {
        setTimeLeft(clampedDuration * 60);
        setTotalTime(clampedDuration * 60);
      }
      setIsSettingsOpen(false);
      toast.success("Timer settings saved");
    } catch (e) {
      logger.error("Failed to save settings", e);
      toast.error("Failed to save timer settings");
    }
  };

  const minutes = Math.floor(timeLeft / 60);
  const seconds = timeLeft % 60;

  const blockedAppsList = isFocusActive
    ? focusSession?.blocked_apps ?? settings?.blocked_apps ?? []
    : settings?.blocked_apps ?? [];

  const activeScheduleCount = (settings?.schedules ?? []).filter((s) => s.enabled).length;

  return (
    <ErrorBoundary>
      <div className="p-4 lg:p-8 max-w-7xl mx-auto min-h-full flex-1 pb-12 w-full">
        <div className="grid grid-cols-1 xl:grid-cols-3 gap-6 h-full">
          {/* Timer Section */}
          <div className="xl:col-span-2 flex flex-col gap-6">
            <div className="glass-panel flex-1 flex flex-col items-center justify-center p-6 sm:p-8 lg:p-12 relative overflow-hidden group rounded-none">
              <div className="absolute top-1/2 left-1/2 -translate-x-1/2 -translate-y-1/2 w-96 h-96 bg-secondary rounded-full blur-3xl opacity-50 pointer-events-none"></div>

              <div className="relative z-10 flex flex-col items-center justify-between h-full w-full max-w-md mx-auto">
                <div className="flex flex-col items-center gap-2">
                  <span className="px-3 py-1 bg-secondary text-xs font-medium tracking-widest uppercase border border-border">
                    {isFocusActive && focusSession?.is_scheduled
                      ? focusSession.schedule_name || "Scheduled Focus"
                      : "Deep Work"}
                  </span>
                  <div className="flex items-center gap-2 text-muted-foreground text-sm">
                    <Activity className="w-4 h-4" />
                    <span>
                      {isFocusActive
                        ? blockedAppsList.length > 0
                          ? `Blocking ${blockedAppsList.length} app${blockedAppsList.length === 1 ? "" : "s"}`
                          : "Timer active (no apps blocked)"
                        : isPaused
                          ? "Session paused"
                          : `${stats.todayCount} completed today`}
                    </span>
                  </div>
                </div>

                <div className="flex-1 flex flex-col items-center justify-center py-8 sm:py-12">
                  <div className="text-5xl sm:text-7xl lg:text-[10rem] leading-none font-mono font-light text-foreground tracking-tighter tabular-nums select-none transition-all">
                    {String(minutes).padStart(2, "0")}:
                    {String(seconds).padStart(2, "0")}
                  </div>
                  {isFocusActive && focusSession?.is_scheduled && !focusSession.end_time && (
                    <span className="text-[0.65rem] font-mono uppercase tracking-widest text-muted-foreground mt-2">
                      Elapsed (Scheduled)
                    </span>
                  )}
                  <div className="flex justify-center gap-2 mt-4">
                    <div className={`h-1.5 w-1.5 rounded-full ${isFocusActive ? "bg-foreground animate-ping" : "bg-foreground opacity-20"}`}></div>
                    <div className="h-1.5 w-1.5 bg-foreground rounded-full"></div>
                    <div className="h-1.5 w-1.5 bg-foreground rounded-full opacity-20"></div>
                  </div>
                  {!isFocusActive && !isPaused && (
                    <div className="flex justify-center gap-2 mt-4">
                      {DURATION_PRESETS.map((mins) => (
                        <button
                          key={mins}
                          onClick={() => {
                            setLocalFocusMin(mins);
                            setTimeLeft(mins * 60);
                            setTotalTime(mins * 60);
                          }}
                          className={`px-3 py-1 text-xs font-mono border transition-colors cursor-pointer rounded-none ${
                            localFocusMin === mins
                              ? "bg-foreground text-background border-foreground font-bold"
                              : "bg-background text-muted-foreground border-border hover:border-foreground hover:text-foreground"
                          }`}
                        >
                          {mins}m
                        </button>
                      ))}
                    </div>
                  )}
                  {isFocusActive && focusSession?.end_time && (
                    <div className="flex justify-center gap-2 mt-4">
                      {[5, 15].map((mins) => (
                        <button
                          key={mins}
                          type="button"
                          onClick={() => handleExtend(mins)}
                          aria-label={`Extend focus by ${mins} minutes`}
                          className="px-3 py-1 text-xs font-mono border border-border bg-background text-muted-foreground hover:border-foreground hover:text-foreground transition-colors cursor-pointer rounded-none"
                        >
                          +{mins}m
                        </button>
                      ))}
                    </div>
                  )}
                </div>

                <div className="w-full space-y-6">
                  <div className="relative group">
                    <div className="absolute inset-y-0 left-0 pl-4 flex items-center pointer-events-none">
                      <Pen className="w-5 h-5 text-muted-foreground" />
                    </div>
                    <input
                      type="text"
                      placeholder="What are you focusing on?"
                      value={sessionIntent}
                      onChange={(e) => setSessionIntent(e.target.value)}
                      className="w-full bg-background border border-border p-4 pl-11 text-sm focus:border-primary focus:ring-1 focus:ring-primary outline-none transition-colors rounded-none placeholder:text-muted-foreground text-center"
                    />
                  </div>

                  <div className="flex items-center justify-center gap-4">
                    <button
                      onClick={isFocusActive ? handlePause : handleStart}
                      className="flex-1 max-w-[200px] h-14 bg-foreground text-background hover:bg-foreground/90 transition-colors flex items-center justify-center gap-2 font-medium text-lg rounded-none cursor-pointer"
                    >
                      {isFocusActive ? (
                        <Pause className="w-6 h-6 fill-current" />
                      ) : (
                        <Play className="w-6 h-6 fill-current" />
                      )}
                      <span>
                        {isFocusActive
                          ? "Pause"
                          : isPaused
                            ? "Resume"
                            : "Start Focus"}
                      </span>
                    </button>
                    <button
                      onClick={handleReset}
                      aria-label="Reset timer"
                      className="size-14 border border-border bg-background hover:bg-secondary text-muted-foreground hover:text-foreground transition-colors flex items-center justify-center rounded-none cursor-pointer"
                    >
                      <Square className="w-5 h-5 fill-current" />
                    </button>
                  </div>

                  <div className="flex justify-center items-center gap-6 pt-4 border-t border-border/50">
                    <Dialog
                      open={isSettingsOpen}
                      onOpenChange={setIsSettingsOpen}
                    >
                      <DialogTrigger asChild>
                        <button className="text-sm text-muted-foreground hover:text-foreground flex items-center gap-1.5 transition-colors cursor-pointer">
                          <Settings className="w-4 h-4" />
                          Timer Settings
                        </button>
                      </DialogTrigger>
                      <DialogContent className="max-w-2xl !p-0 bg-background border border-border shadow-2xl flex flex-col max-h-[90vh] rounded-none [&>button]:hidden">
                        {/* Modal Header */}
                        <div className="p-8 border-b border-border flex justify-between items-end bg-background">
                          <div>
                            <span className="text-[0.65rem] uppercase tracking-[0.2em] font-mono text-muted-foreground mb-2 block">
                              Configuration
                            </span>
                            <h2 className="font-serif-accent text-4xl italic text-foreground">
                              Timer Settings
                            </h2>
                          </div>
                          <button
                            onClick={() => setIsSettingsOpen(false)}
                            aria-label="Close settings"
                            className="p-2 hover:bg-secondary transition-colors text-muted-foreground hover:text-foreground cursor-pointer"
                          >
                            <X className="w-6 h-6" />
                          </button>
                        </div>

                        {/* Modal Content */}
                        <div className="flex-1 overflow-y-auto p-8 no-scrollbar space-y-10">
                          <section>
                            <h3 className="font-serif-accent text-xl mb-6 text-foreground">
                              Session & Pass Durations
                            </h3>
                            <div className="grid grid-cols-1 md:grid-cols-2 gap-6">
                              <div className="space-y-3">
                                <label className="text-[0.65rem] uppercase tracking-widest font-mono text-muted-foreground">
                                  Default Focus (Min)
                                </label>
                                <div className="relative group">
                                  <input
                                    className="w-full bg-secondary/30 border-0 border-b-2 border-border focus:border-foreground focus:ring-0 font-mono text-2xl py-4 px-3 transition-all text-foreground outline-none"
                                    type="number"
                                    min={1}
                                    max={480}
                                    value={localFocusMin}
                                    onChange={(e) => {
                                      const val = parseInt(e.target.value);
                                      if (!isNaN(val)) setLocalFocusMin(val);
                                    }}
                                  />
                                  <span className="absolute right-3 bottom-4 text-muted-foreground font-mono text-xs pointer-events-none">
                                    MIN
                                  </span>
                                </div>
                              </div>
                              <div className="space-y-3">
                                <label className="text-[0.65rem] uppercase tracking-widest font-mono text-muted-foreground">
                                  Emergency Pass (Min)
                                </label>
                                <div className="grid grid-cols-3 gap-2 pt-2">
                                  {EMERGENCY_DURATION_OPTIONS.map((mins) => (
                                    <button
                                      key={mins}
                                      type="button"
                                      onClick={() => setLocalEmergencyMin(mins)}
                                      className={`py-3 font-mono text-sm border transition-colors cursor-pointer ${
                                        localEmergencyMin === mins
                                          ? "bg-foreground text-background border-foreground font-bold"
                                          : "bg-secondary/30 text-foreground border-border hover:border-foreground"
                                      }`}
                                    >
                                      {mins}m
                                    </button>
                                  ))}
                                </div>
                              </div>
                            </div>
                          </section>

                          <section className="grid grid-cols-1 md:grid-cols-2 gap-6">
                            <label className="flex items-center justify-between p-6 bg-secondary/30 border border-border/50 cursor-pointer hover:border-border transition-colors group">
                              <div className="space-y-1">
                                <p className="text-sm font-medium text-foreground">
                                  Mute Notifications
                                </p>
                                <p className="text-xs text-muted-foreground">
                                  Suppress non-critical alerts during focus
                                </p>
                              </div>
                              <Switch
                                checked={localMuteNotifications}
                                onCheckedChange={setLocalMuteNotifications}
                              />
                            </label>
                            <label className="flex items-center justify-between p-6 bg-secondary/30 border border-border/50 cursor-pointer hover:border-border transition-colors group">
                              <div className="space-y-1">
                                <p className="text-sm font-medium text-foreground">
                                  Session Alerts
                                </p>
                                <p className="text-xs text-muted-foreground">
                                  Notify when focus starts or finishes
                                </p>
                              </div>
                              <Switch
                                checked={localSessionAlerts}
                                onCheckedChange={setLocalSessionAlerts}
                              />
                            </label>
                          </section>
                        </div>

                        {/* Modal Footer */}
                        <div className="p-8 border-t border-border bg-secondary/10 flex flex-col md:flex-row gap-4 justify-between items-center mt-auto">
                          <button
                            onClick={() => setIsSettingsOpen(false)}
                            className="w-full md:w-auto px-10 py-4 text-[0.7rem] uppercase tracking-[0.3em] font-mono text-muted-foreground hover:text-foreground transition-colors border border-transparent hover:border-border order-2 md:order-1 cursor-pointer"
                          >
                            Cancel
                          </button>
                          <button
                            onClick={handleSaveSettings}
                            className="w-full md:w-auto px-12 py-4 bg-foreground text-background text-[0.7rem] uppercase tracking-[0.3em] font-mono hover:bg-foreground/90 transition-all order-1 md:order-2 cursor-pointer"
                          >
                            Save Settings
                          </button>
                        </div>
                      </DialogContent>
                    </Dialog>

                    {activeScheduleCount > 0 && (
                      <span className="text-xs font-mono text-muted-foreground flex items-center gap-1.5">
                        <Clock className="w-3.5 h-3.5" />
                        {activeScheduleCount} active schedule{activeScheduleCount === 1 ? "" : "s"}
                      </span>
                    )}
                  </div>
                </div>
              </div>
            </div>
          </div>

          {/* Right Sidebar Stats & Apps */}
          <div className="flex flex-col gap-6 h-full">
            <div className="glass-panel p-6 flex flex-col gap-6 rounded-none">
              <h3 className="text-lg font-serif-accent text-foreground border-b border-border pb-3">
                Focus Statistics
              </h3>
              <div className="space-y-6">
                <div>
                  <div className="flex justify-between items-baseline mb-2">
                    <span className="text-sm text-muted-foreground font-medium uppercase tracking-wider">
                      Completion Rate
                    </span>
                    <span className="text-xs font-mono text-foreground bg-secondary px-2 py-0.5 border border-border rounded-none">
                      {stats.completedCount} total
                    </span>
                  </div>
                  <div className="flex items-baseline gap-2">
                    <span className="text-3xl font-light font-mono text-foreground">
                      {stats.completionRate !== null ? `${stats.completionRate}%` : "—"}
                    </span>
                  </div>
                  <p className="text-xs text-muted-foreground mt-1">
                    {stats.todayMinutes > 0
                      ? `${stats.todayMinutes}m focused today.`
                      : "Start a session to record focus history."}
                  </p>
                </div>

                <div className="grid grid-cols-2 gap-4 pt-4 border-t border-border/50">
                  <div>
                    <span className="text-xs text-muted-foreground font-medium uppercase tracking-wider block mb-1">
                      Session Avg
                    </span>
                    <span className="text-xl font-light font-mono text-foreground">
                      {stats.avgMinutes !== null ? `${stats.avgMinutes}m` : "—"}
                    </span>
                  </div>
                  <div>
                    <span className="text-xs text-muted-foreground font-medium uppercase tracking-wider block mb-1">
                      Today
                    </span>
                    <span className="text-xl font-light font-mono text-foreground">
                      {stats.todayCount} {stats.todayCount === 1 ? "session" : "sessions"}
                    </span>
                  </div>
                </div>
              </div>
            </div>

            <div className="glass-panel p-6 flex-1 flex flex-col rounded-none overflow-hidden">
              <div className="flex items-center justify-between border-b border-border pb-3 mb-4">
                <div className="flex items-center gap-2">
                  <Shield className="w-4 h-4 text-muted-foreground" />
                  <h3 className="text-lg font-serif-accent text-foreground">
                    Blocked Apps
                  </h3>
                </div>
                <span className="px-2 py-0.5 text-xs font-mono uppercase tracking-wider bg-secondary text-foreground border border-border rounded-none">
                  {isFocusActive ? "Enforcing" : "Standby"}
                </span>
              </div>
              <div className="flex-1 overflow-y-auto pr-1 space-y-3">
                {blockedAppsList.length === 0 && (
                  <div className="text-center p-4 text-sm text-muted-foreground border border-dashed border-border rounded-none">
                    No apps blocked. Click Manage Blocklist to select apps.
                  </div>
                )}
                {blockedAppsList.map((appName) => {
                  const appInfo = installedApps.find(
                    (a) =>
                      a.name.toLowerCase() === appName.toLowerCase() ||
                      a.tracked_name?.toLowerCase() === appName.toLowerCase(),
                  );
                  return (
                    <div
                      key={appName}
                      className="flex items-center justify-between p-3 border border-border bg-background/50 hover:bg-secondary/50 transition-colors rounded-none"
                    >
                      <div className="flex items-center gap-3 min-w-0">
                        <div className="size-8 bg-secondary flex items-center justify-center text-muted-foreground rounded-none p-1 shrink-0">
                          <AppIcon
                            appName={appName}
                            iconHint={appInfo?.icon ?? undefined}
                            className="w-full h-full object-contain"
                            shape="rounded-none"
                          />
                        </div>
                        <div className="min-w-0">
                          <p className="text-sm font-medium text-foreground truncate">
                            {appName}
                          </p>
                          <p className="text-xs text-muted-foreground truncate">
                            {appInfo?.categories?.[0] || "App"}
                          </p>
                        </div>
                      </div>
                      <button
                        onClick={() => handleRemoveBlockedApp(appName)}
                        disabled={isFocusActive}
                        aria-label={`Remove ${appName} from blocklist`}
                        className="text-muted-foreground hover:text-destructive disabled:opacity-40 transition-colors cursor-pointer disabled:cursor-not-allowed ml-2"
                      >
                        <X className="w-4 h-4" />
                      </button>
                    </div>
                  );
                })}
              </div>

              {isFocusActive && (
                <p className="text-[0.65rem] font-mono uppercase tracking-wider text-muted-foreground mt-3">
                  Stop active session to edit blocklist
                </p>
              )}

              <button
                onClick={() => setIsManageOpen(true)}
                disabled={isFocusActive}
                className="w-full mt-4 py-2.5 text-sm font-medium bg-secondary hover:bg-secondary/80 text-foreground transition-colors border border-border rounded-none disabled:opacity-50 cursor-pointer disabled:cursor-not-allowed"
              >
                Manage Blocklist
              </button>

              <ManageBlocklistDialog
                open={isManageOpen}
                onOpenChange={setIsManageOpen}
                isFocusActive={isFocusActive}
                installedApps={installedApps}
                trackedApps={trackedApps}
                blockedAppsList={blockedAppsList}
                onAddBlockedApp={handleAddBlockedApp}
                onSaveBlocklist={handleSaveBlocklist}
              />
            </div>
          </div>
        </div>
      </div>
      <FocusSessionNotes
        open={notesOpen}
        onClose={() => {
          setNotesOpen(false);
          setSessionIntent("");
          handleReset();
        }}
        durationMinutes={Math.floor(totalTime / 60)}
      />
    </ErrorBoundary>
  );
}
