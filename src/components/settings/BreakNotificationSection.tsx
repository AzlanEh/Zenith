import { Bell, Hourglass } from "lucide-react";
import { BrutalSlider, MiniToggle, Toggle } from "./SettingsControls";
import type { BreakSettings, NotificationSettings } from "../../types";

interface BreakNotificationSectionProps {
  breakSettings: BreakSettings;
  notificationSettings: NotificationSettings | undefined;
  onUpdateBreakSettings: (updates: Partial<BreakSettings>) => void;
  onUpdateNotificationSettings: (
    updates: Partial<NotificationSettings>,
  ) => void;
}

export function BreakNotificationSection({
  breakSettings,
  notificationSettings,
  onUpdateBreakSettings,
  onUpdateNotificationSettings,
}: BreakNotificationSectionProps) {
  return (
    <section className="bg-card p-6 md:p-8 flex flex-col gap-8">
      <div>
        <div className="flex items-center gap-3 mb-5">
          <Hourglass className="text-foreground" />
          <h3 className="font-headline text-2xl text-foreground">
            Break Reminders
          </h3>
        </div>
        <div className="flex flex-col gap-6">
          <BrutalSlider
            id="work-cycle"
            label="Work Cycle"
            min={15}
            max={120}
            value={breakSettings.work_minutes}
            onChange={(v) => onUpdateBreakSettings({ work_minutes: v })}
          />
          <BrutalSlider
            id="break-cycle"
            label="Break Cycle"
            min={5}
            max={30}
            value={breakSettings.break_minutes}
            onChange={(v) => onUpdateBreakSettings({ break_minutes: v })}
          />
          <div className="grid grid-cols-2 gap-3">
            <div className="flex items-center justify-between p-3 border border-border bg-background">
              <span
                className="font-label text-xs text-foreground uppercase"
                id="notify-label"
              >
                Notify
              </span>
              <MiniToggle
                pressed={breakSettings.show_notification}
                onPressedChange={(v) =>
                  onUpdateBreakSettings({ show_notification: v })
                }
                id="notify-label"
              />
            </div>
            <div className="flex items-center justify-between p-3 border border-border bg-background">
              <span
                className="font-label text-xs text-foreground uppercase"
                id="sound-label"
              >
                Sound
              </span>
              <MiniToggle
                pressed={breakSettings.play_sound}
                onPressedChange={(v) =>
                  onUpdateBreakSettings({ play_sound: v })
                }
                id="sound-label"
              />
            </div>
          </div>
        </div>
      </div>

      <div className="pt-8 border-t border-border border-dashed">
        <div className="flex items-center gap-3 mb-5">
          <Bell className="text-foreground" />
          <h3 className="font-headline text-2xl text-foreground">
            Notifications
          </h3>
        </div>
        <div className="flex flex-col gap-5">
          <div className="flex items-center justify-between p-4 border border-border bg-background">
            <div>
              <span
                className="font-label text-sm text-foreground uppercase tracking-wide"
                id="master-override-label"
              >
                Master Override
              </span>
              <p className="font-body text-xs text-muted-foreground mt-1">
                Enable all system alerts.
              </p>
            </div>
            <Toggle
              pressed={notificationSettings?.enabled ?? false}
              onPressedChange={(v) =>
                onUpdateNotificationSettings({
                  enabled: v,
                })
              }
              id="master-override-label"
            />
          </div>
          <BrutalSlider
            id="warning-threshold"
            label="Limit Warning Threshold"
            min={50}
            max={95}
            value={notificationSettings?.warning_threshold ?? 85}
            onChange={(v) =>
              onUpdateNotificationSettings({
                warning_threshold: v,
              })
            }
          />
        </div>
      </div>
    </section>
  );
}
