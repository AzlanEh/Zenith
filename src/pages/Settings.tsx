import {
  save,
  confirm as tauriConfirm,
  message as tauriMessage,
} from "@tauri-apps/plugin-dialog";
import { CheckCircle } from "lucide-react";
import { useEffect, useState } from "react";
import { toast } from "sonner";
import { ErrorBoundary } from "../components/ErrorBoundary";
import { AppearanceSystemSection } from "../components/settings/AppearanceSystemSection";
import { BreakNotificationSection } from "../components/settings/BreakNotificationSection";
import { FocusProfileSection } from "../components/settings/FocusProfileSection";
import { ReportIssueDialog } from "../components/settings/ReportIssueDialog";
import { SoftwareDataSection } from "../components/settings/SoftwareDataSection";
import { useDarkMode } from "../hooks/useDarkMode";
import { useUpdater } from "../hooks/useUpdater";
import {
  useFocusSettings,
  useNotificationSettings,
  useUpdateFocusSettings,
  useUpdateNotificationSettings,
} from "../queries";
import { api } from "../services/api";
import type { AutostartStatus, BreakSettings, ExportRecord, SystemInfo } from "../types";
import { logger } from "../utils/logger";

function escapeCsvField(field: string): string {
  return field.includes(",") || field.includes('"') || field.includes("\n")
    ? `"${field.split('"').join('""')}"`
    : field;
}

function formatExportCsv(records: ExportRecord[]): string {
  const lines = [
    "Date,App Name,Category,Duration (seconds),Duration (formatted),Sessions",
  ];
  for (const r of records) {
    const hours = Math.floor(r.duration_seconds / 3600);
    const minutes = Math.floor((r.duration_seconds % 3600) / 60);
    const formatted = hours > 0 ? `${hours}h ${minutes}m` : `${minutes}m`;
    lines.push(
      [
        r.date,
        escapeCsvField(r.app_name),
        escapeCsvField(r.category),
        r.duration_seconds,
        formatted,
        r.session_count,
      ].join(","),
    );
  }
  return lines.join("\n");
}

function formatExportJson(records: ExportRecord[]): string {
  return JSON.stringify(records, null, 2);
}

export function Settings() {
  const { theme, setTheme } = useDarkMode();
  const { state: updateState, checkForUpdate, installUpdate } = useUpdater();
  const showLinuxUpdateHint =
    updateState.status === "error" &&
    updateState.code === "system-managed-install";
  const { data: focusSettings, isLoading: loadingFocusSettings } =
    useFocusSettings();
  const { data: notificationSettings, isLoading: loadingNotificationSettings } =
    useNotificationSettings();
  const updateFocusSettingsMutation = useUpdateFocusSettings();
  const updateNotificationSettingsMutation = useUpdateNotificationSettings();

  const [autostartStatus, setAutostartStatus] =
    useState<AutostartStatus | null>(null);
  const [systemInfo, setSystemInfo] = useState<SystemInfo | null>(null);
  const [breakSettings, setBreakSettings] = useState<BreakSettings | null>(
    null,
  );
  const [exportMessage, setExportMessage] = useState<string | null>(null);
  const [startDate, setStartDate] = useState(() => {
    const d = new Date();
    d.setDate(d.getDate() - 30);
    return d.toISOString().split("T")[0];
  });
  const [endDate, setEndDate] = useState(
    () => new Date().toISOString().split("T")[0],
  );

  useEffect(() => {
    api
      .getAutostartStatus()
      .then(setAutostartStatus)
      .catch((e) => {
        logger.error("Failed to load autostart status:", e);
      });
    api
      .getSystemInfo()
      ?.then((info) => {
        if (info) setSystemInfo(info);
      })
      .catch((e) => {
        logger.error("Failed to load system info:", e);
      });
    api
      .getBreakSettings()
      .then(setBreakSettings)
      .catch((e) => {
        logger.error("Failed to load break settings:", e);
        setBreakSettings({
          enabled: false,
          work_minutes: 50,
          break_minutes: 10,
          show_notification: true,
          play_sound: false,
        });
        toast.error("Using default break settings");
      });
  }, []);

  const handleToggleAutostart = async (enabled: boolean) => {
    try {
      if (enabled) {
        await api.enableAutostart();
      } else {
        await api.disableAutostart();
      }
      const status = await api.getAutostartStatus();
      setAutostartStatus(status);
    } catch (e) {
      logger.error("Autostart error:", e);
      toast.error("Failed to update autostart setting");
    }
  };

  const updateBreakSettings = async (updates: Partial<BreakSettings>) => {
    if (!breakSettings) return;
    const prev = breakSettings;
    const next = { ...breakSettings, ...updates };
    setBreakSettings(next);
    try {
      await api.setBreakSettings(next);
    } catch (e) {
      logger.error("Break settings update error:", e);
      setBreakSettings(prev);
      toast.error("Failed to update break settings");
    }
  };

  const handleExport = async (format: "csv" | "json") => {
    setExportMessage("Exporting...");
    try {
      const records = await api.exportUsageData(startDate, endDate);
      if (records.length === 0) {
        setExportMessage("No data found for the selected date range.");
        setTimeout(() => setExportMessage(null), 3000);
        return;
      }

      const content =
        format === "csv" ? formatExportCsv(records) : formatExportJson(records);
      const ext = format;

      const filePath = await save({
        defaultPath: `zenith-export-${startDate}-to-${endDate}.${ext}`,
        filters: [{ name: format.toUpperCase(), extensions: [ext] }],
      });

      if (filePath) {
        await api.saveExportFile(filePath, content);
        setExportMessage(`Saved to ${filePath}`);
      } else {
        setExportMessage(null);
      }
    } catch (e) {
      logger.error("Export failed", e);
      setExportMessage("Export failed.");
    }
    setTimeout(() => setExportMessage(null), 3000);
  };

  const handleWipeData = async () => {
    try {
      const isConfirmed = await tauriConfirm(
        "Are you sure you want to permanently delete all your data? This action cannot be undone.",
        { title: "Delete All Data", kind: "warning" },
      );

      if (!isConfirmed) {
        return;
      }

      const confirmation = window.prompt(
        "Type DELETE to confirm permanent data removal:",
      );
      if (confirmation !== "DELETE") {
        await tauriMessage("Data deletion cancelled.", {
          title: "Cancelled",
          kind: "info",
        });
        return;
      }

      await api.wipeAllData(confirmation);
      await tauriMessage("All data has been successfully deleted.", {
        title: "Success",
        kind: "info",
      });
      window.location.reload();
    } catch (e) {
      logger.error("Failed to wipe data", e);
      await tauriMessage("Failed to delete data. Please try again.", {
        title: "Error",
        kind: "error",
      });
    }
  };

  if (loadingFocusSettings || loadingNotificationSettings || !breakSettings) {
    return (
      <div className="flex-1 flex items-center justify-center h-full">
        <div className="animate-spin rounded-full h-8 w-8 border-b-2 border-foreground" />
      </div>
    );
  }

  return (
    <ErrorBoundary>
      <div className="flex-1 p-6 md:p-12 lg:p-16 max-w-7xl mx-auto w-full animate-in fade-in slide-in-from-bottom-4 duration-500">
        <header className="mb-12 border-b border-border pb-6 flex flex-col md:flex-row md:items-end justify-between gap-6">
          <div>
            <p className="font-label text-xs uppercase tracking-widest text-foreground mb-3 flex items-center gap-2">
              <span className="w-2 h-2 bg-foreground inline-block" />
              System Configuration
            </p>
            <h2 className="font-headline text-4xl md:text-5xl font-light text-foreground tracking-tighter">
              Settings
            </h2>
          </div>
          <div className="font-label text-xs text-muted-foreground uppercase tracking-widest text-right">
            <p className="flex items-center justify-end gap-1 mb-1">
              Status:
              <CheckCircle className="w-3.5 h-3.5 text-foreground" />
              <span className="text-foreground font-bold">Online</span>
            </p>
            <p>
              {systemInfo
                ? `${systemInfo.os} // ${systemInfo.desktop_environment}`
                : "Local Daemon"}
            </p>
          </div>
        </header>

        <div className="grid grid-cols-1 lg:grid-cols-2 gap-[1px] bg-border border border-border">
          <AppearanceSystemSection
            theme={theme}
            onSetTheme={setTheme}
            autostartStatus={autostartStatus}
            onToggleAutostart={handleToggleAutostart}
          />
          <FocusProfileSection
            focusSettings={focusSettings}
            onUpdateFocusSettings={(updates) =>
              updateFocusSettingsMutation.mutate(updates)
            }
            onSaveSchedules={async (schedules) => {
              if (!focusSettings) return;
              await updateFocusSettingsMutation.mutateAsync({
                ...focusSettings,
                schedules,
              });
            }}
          />
          <BreakNotificationSection
            breakSettings={breakSettings}
            notificationSettings={notificationSettings}
            onUpdateBreakSettings={updateBreakSettings}
            onUpdateNotificationSettings={(updates) =>
              updateNotificationSettingsMutation.mutate(updates)
            }
          />
          <SoftwareDataSection
            appVersion={systemInfo?.app_version}
            updateState={updateState}
            showLinuxUpdateHint={showLinuxUpdateHint}
            onCheckForUpdate={checkForUpdate}
            onInstallUpdate={installUpdate}
            startDate={startDate}
            endDate={endDate}
            onStartDateChange={setStartDate}
            onEndDateChange={setEndDate}
            onExport={handleExport}
            onWipeData={handleWipeData}
            exportMessage={exportMessage}
          />
        </div>

        <footer className="flex justify-end pt-6">
          <ReportIssueDialog />
        </footer>
      </div>
    </ErrorBoundary>
  );
}
