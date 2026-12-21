import { CheckCircle, Download, RefreshCw, ShieldCheck, Trash2 } from "lucide-react";
import { DataImport } from "../DataImport";
import type { UpdateState } from "../../hooks/useUpdater";

interface SoftwareDataSectionProps {
  appVersion?: string;
  updateState: UpdateState;
  showLinuxUpdateHint: boolean;
  onCheckForUpdate: (silent: boolean) => void;
  onInstallUpdate: () => void;
  startDate: string;
  endDate: string;
  onStartDateChange: (value: string) => void;
  onEndDateChange: (value: string) => void;
  onExport: (format: "csv" | "json") => void;
  onWipeData: () => void;
  exportMessage: string | null;
}

export function SoftwareDataSection({
  appVersion,
  updateState,
  showLinuxUpdateHint,
  onCheckForUpdate,
  onInstallUpdate,
  startDate,
  endDate,
  onStartDateChange,
  onEndDateChange,
  onExport,
  onWipeData,
  exportMessage,
}: SoftwareDataSectionProps) {
  return (
    <section className="bg-card p-6 md:p-8 flex flex-col gap-8">
      <div>
        <div className="flex items-center gap-3 mb-5">
          <Download className="text-foreground" />
          <h3 className="font-headline text-2xl text-foreground">Software</h3>
        </div>
        <div className="border border-border p-6 bg-background flex flex-col items-center justify-center text-center gap-4">
          <CheckCircle className="w-9 h-9 text-foreground" />
          <div>
            <p className="font-label text-lg text-foreground tracking-widest">
              v{appVersion || "0.2.6"}
            </p>
            <p className="font-label text-xs text-muted-foreground uppercase mt-1">
              {updateState.status === "up-to-date"
                ? "System is up to date"
                : updateState.status === "available"
                  ? `Version ${updateState.info.version} available`
                  : updateState.status === "checking"
                    ? "Checking for updates"
                    : updateState.status === "downloading"
                      ? "Downloading update"
                      : updateState.status === "installing"
                        ? "Installing update"
                        : updateState.status === "error"
                          ? "Update check failed"
                          : "Ready to check"}
            </p>
          </div>
          <button
            onClick={() => onCheckForUpdate(false)}
            disabled={
              updateState.status === "checking" ||
              updateState.status === "downloading" ||
              updateState.status === "installing"
            }
            className="mt-2 border border-foreground px-6 py-2 font-label text-xs uppercase tracking-widest text-foreground hover:bg-foreground hover:text-background transition-colors w-full disabled:opacity-50 disabled:pointer-events-none flex items-center justify-center gap-2"
          >
            <RefreshCw
              className={`h-3.5 w-3.5 ${updateState.status === "checking" ? "animate-spin" : ""}`}
            />
            {updateState.status === "checking"
              ? "Checking..."
              : "Check for Updates"}
          </button>
          {updateState.status === "available" && (
            <button
              onClick={onInstallUpdate}
              className="border border-foreground px-6 py-2 font-label text-xs uppercase tracking-widest bg-foreground text-background hover:opacity-90 transition-opacity w-full"
            >
              Install Update
            </button>
          )}
        </div>
        {updateState.status === "downloading" && (
          <p className="font-label text-xs text-foreground mt-2">
            Downloading update... {updateState.progress}%
          </p>
        )}
        {updateState.status === "installing" && (
          <p className="font-label text-xs text-foreground mt-2">
            Installing update... the app will restart automatically.
          </p>
        )}
        {updateState.status === "error" && (
          <p className="font-label text-xs text-destructive mt-2">
            {updateState.message}
          </p>
        )}
        {showLinuxUpdateHint && (
          <p className="font-label text-xs text-muted-foreground mt-2">
            Note: In-app updates may not work for distro-managed installs.
          </p>
        )}
      </div>

      <div className="pt-8 border-t border-border border-dashed">
        <div className="flex items-center gap-3 mb-5">
          <ShieldCheck className="text-foreground" />
          <h3 className="font-headline text-2xl text-foreground">
            Data Management
          </h3>
        </div>
        <div className="flex flex-col gap-5">
          <div className="grid grid-cols-2 gap-3">
            <div className="flex flex-col gap-2">
              <label className="font-label text-xs uppercase tracking-widest text-muted-foreground">
                Start Date
              </label>
              <input
                type="date"
                value={startDate}
                onChange={(e) => onStartDateChange(e.target.value)}
                max={endDate}
                className="bg-background border border-border text-foreground font-label p-3 text-sm focus:border-foreground focus:ring-0 outline-none"
              />
            </div>
            <div className="flex flex-col gap-2">
              <label className="font-label text-xs uppercase tracking-widest text-muted-foreground">
                End Date
              </label>
              <input
                type="date"
                value={endDate}
                onChange={(e) => onEndDateChange(e.target.value)}
                min={startDate}
                className="bg-background border border-border text-foreground font-label p-3 text-sm focus:border-foreground focus:ring-0 outline-none"
              />
            </div>
          </div>
          <div className="grid grid-cols-2 gap-3">
            <button
              onClick={() => onExport("csv")}
              className="border border-border bg-background p-3 font-label text-xs uppercase tracking-widest text-foreground hover:bg-secondary transition-colors flex justify-center items-center gap-2"
            >
              <Download className="w-4 h-4" />
              Export CSV
            </button>
            <button
              onClick={() => onExport("json")}
              className="border border-border bg-background p-3 font-label text-xs uppercase tracking-widest text-foreground hover:bg-secondary transition-colors flex justify-center items-center gap-2"
            >
              <Download className="w-4 h-4" />
              Export JSON
            </button>
          </div>
          <div className="flex items-center justify-between p-4 border border-border bg-background">
            <div>
              <p className="font-label text-sm text-foreground uppercase tracking-wide">
                Import Data
              </p>
              <p className="font-body text-xs text-muted-foreground mt-1">
                Upload a previously exported file.
              </p>
            </div>
            <DataImport />
          </div>
          <button
            onClick={onWipeData}
            className="border border-destructive text-destructive bg-destructive/10 p-4 font-label text-sm uppercase tracking-widest hover:bg-destructive hover:text-destructive-foreground transition-colors flex justify-center items-center gap-2"
          >
            <Trash2 />
            Delete All Data
          </button>
          {exportMessage && (
            <p className="font-label text-xs text-foreground">
              {exportMessage}
            </p>
          )}
        </div>
      </div>
    </section>
  );
}
