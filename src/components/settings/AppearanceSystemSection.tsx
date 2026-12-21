import { Moon, Palette, Sun, SunMoon, Terminal } from "lucide-react";
import { Toggle } from "./SettingsControls";
import type { AutostartStatus } from "../../types";

interface AppearanceSystemSectionProps {
  theme: "light" | "dark" | "system";
  onSetTheme: (theme: "light" | "dark" | "system") => void;
  autostartStatus: AutostartStatus | null;
  onToggleAutostart: (enabled: boolean) => void;
}

export function AppearanceSystemSection({
  theme,
  onSetTheme,
  autostartStatus,
  onToggleAutostart,
}: AppearanceSystemSectionProps) {
  return (
    <section className="bg-card p-6 md:p-8 flex flex-col gap-8">
      <div>
        <div className="flex items-center gap-3 mb-5">
          <Palette className="text-foreground" />
          <h3 className="font-headline text-2xl text-foreground">Appearance</h3>
        </div>
        <div className="grid grid-cols-3 gap-3">
          <button
            onClick={() => onSetTheme("light")}
            className={`border p-4 flex flex-col items-center gap-3 transition-colors group ${
              theme === "light"
                ? "border-foreground bg-secondary text-foreground"
                : "border-border bg-background text-muted-foreground hover:bg-secondary hover:text-foreground"
            }`}
          >
            <Sun />
            <span className="font-label text-xs uppercase tracking-widest">
              Light
            </span>
          </button>
          <button
            onClick={() => onSetTheme("dark")}
            className={`border p-4 flex flex-col items-center gap-3 transition-colors group ${
              theme === "dark"
                ? "border-foreground bg-secondary text-foreground"
                : "border-border bg-background text-muted-foreground hover:bg-secondary hover:text-foreground"
            }`}
          >
            <Moon />
            <span className="font-label text-xs uppercase tracking-widest">
              Dark
            </span>
          </button>
          <button
            onClick={() => onSetTheme("system")}
            className={`border p-4 flex flex-col items-center gap-3 transition-colors group ${
              theme === "system"
                ? "border-foreground bg-secondary text-foreground"
                : "border-border bg-background text-muted-foreground hover:bg-secondary hover:text-foreground"
            }`}
          >
            <SunMoon />
            <span className="font-label text-xs uppercase tracking-widest">
              System
            </span>
          </button>
        </div>
      </div>

      <div className="pt-8 border-t border-border border-dashed">
        <div className="flex items-center gap-3 mb-5">
          <Terminal className="text-foreground" />
          <h3 className="font-headline text-2xl text-foreground">
            System Logic
          </h3>
        </div>
        <div className="flex items-center justify-between p-4 border border-border bg-background">
          <div>
            <p
              className="font-label text-sm text-foreground uppercase tracking-wide"
              id="start-login-label"
            >
              Start at Login
            </p>
            <p className="font-body text-xs text-muted-foreground mt-1">
              Initialize sequence on system boot.
            </p>
          </div>
          <Toggle
            pressed={autostartStatus?.enabled || false}
            onPressedChange={onToggleAutostart}
            id="start-login-label"
          />
        </div>
      </div>
    </section>
  );
}
