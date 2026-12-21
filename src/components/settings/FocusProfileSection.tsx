import { Target } from "lucide-react";
import { FocusScheduleEditor } from "../FocusScheduleEditor";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "../ui/select";
import { Toggle } from "./SettingsControls";
import type { FocusSchedule, FocusSettings } from "../../types";

interface FocusProfileSectionProps {
  focusSettings: FocusSettings | undefined;
  onUpdateFocusSettings: (updates: Partial<FocusSettings>) => void;
  onSaveSchedules: (schedules: FocusSchedule[]) => Promise<void>;
}

export function FocusProfileSection({
  focusSettings,
  onUpdateFocusSettings,
  onSaveSchedules,
}: FocusProfileSectionProps) {
  return (
    <section className="bg-card p-6 md:p-8 flex flex-col gap-8">
      <div>
        <div className="flex items-center gap-3 mb-5">
          <Target className="text-foreground" />
          <h3 className="font-headline text-2xl text-foreground">
            Focus Preferences
          </h3>
        </div>
        <div className="flex flex-col gap-5">
          <div className="flex flex-col gap-2">
            <label className="font-label text-xs uppercase tracking-widest text-muted-foreground">
              Default Duration (Min)
            </label>
            <Select
              value={String(focusSettings?.default_duration_minutes ?? 25)}
              onValueChange={(val) =>
                onUpdateFocusSettings({
                  default_duration_minutes: parseInt(val),
                })
              }
            >
              <SelectTrigger className="w-full bg-background border-border text-foreground font-label p-3 uppercase focus:border-foreground focus:ring-0 rounded-none h-auto">
                <SelectValue placeholder="Select duration" />
              </SelectTrigger>
              <SelectContent className="rounded-none border-border bg-card">
                <SelectItem value="15">15 Minutes</SelectItem>
                <SelectItem value="25">25 Minutes</SelectItem>
                <SelectItem value="45">45 Minutes</SelectItem>
                <SelectItem value="60">60 Minutes</SelectItem>
                <SelectItem value="90">90 Minutes</SelectItem>
              </SelectContent>
            </Select>
          </div>
          <div className="flex flex-col gap-2">
            <label className="font-label text-xs uppercase tracking-widest text-muted-foreground">
              Emergency Access Time (Min)
            </label>
            <Select
              value={String(focusSettings?.emergency_access_minutes ?? 10)}
              onValueChange={(val) =>
                onUpdateFocusSettings({
                  emergency_access_minutes: parseInt(val),
                })
              }
            >
              <SelectTrigger className="w-full bg-background border-border text-foreground font-label p-3 uppercase focus:border-foreground focus:ring-0 rounded-none h-auto">
                <SelectValue placeholder="Select duration" />
              </SelectTrigger>
              <SelectContent className="rounded-none border-border bg-card">
                <SelectItem value="10">10 Minutes</SelectItem>
                <SelectItem value="15">15 Minutes</SelectItem>
                <SelectItem value="20">20 Minutes</SelectItem>
              </SelectContent>
            </Select>
          </div>
          <div className="flex items-center justify-between p-4 border border-border bg-background">
            <span
              className="font-label text-sm text-foreground uppercase tracking-wide"
              id="mute-label"
            >
              Mute External Notifications
            </span>
            <Toggle
              pressed={focusSettings?.block_notifications ?? false}
              onPressedChange={(v) =>
                onUpdateFocusSettings({
                  block_notifications: v,
                })
              }
              id="mute-label"
            />
          </div>
          <div className="flex items-center justify-between p-4 border border-border bg-background">
            <span
              className="font-label text-sm text-foreground uppercase tracking-wide"
              id="session-alerts-label"
            >
              Session Alerts
            </span>
            <Toggle
              pressed={focusSettings?.notify_on_end ?? false}
              onPressedChange={(v) =>
                onUpdateFocusSettings({
                  notify_on_start: v,
                  notify_on_end: v,
                })
              }
              id="session-alerts-label"
            />
          </div>
        </div>
      </div>

      <div className="pt-8 border-t border-border border-dashed">
        <div className="flex justify-between items-end mb-5">
          <h3 className="font-headline text-2xl text-foreground">Schedules</h3>
        </div>
        <FocusScheduleEditor
          schedules={focusSettings?.schedules ?? []}
          onSave={onSaveSchedules}
        />
      </div>
    </section>
  );
}
