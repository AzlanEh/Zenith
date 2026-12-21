import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, screen, fireEvent, waitFor } from "@testing-library/react";
import { FocusMode } from "./FocusMode";

const mockStartMutate = vi.fn();
const mockStopMutate = vi.fn();
const mockExtendMutateAsync = vi.fn();
const mockUpdateSettingsMutateAsync = vi.fn();
const mockAddBlockedMutateAsync = vi.fn();
const mockRemoveBlockedMutateAsync = vi.fn();
const mockGetInstalledApps = vi.fn();
const mockGetAllApps = vi.fn();
const mockUseFocusSettings = vi.fn();
const mockUseFocusSession = vi.fn();

vi.mock("sonner", () => ({
  toast: {
    success: vi.fn(),
    error: vi.fn(),
  },
}));

vi.mock("../components/AppIcon", () => ({
  AppIcon: ({ appName }: { appName: string }) => <span>{appName}Icon</span>,
}));

vi.mock("../components/FocusSessionNotes", () => ({
  FocusSessionNotes: () => null,
}));

vi.mock("../components/ManageBlocklistDialog", () => ({
  ManageBlocklistDialog: ({
    open,
    onAddBlockedApp,
    onSaveBlocklist,
  }: {
    open: boolean;
    onAddBlockedApp: (name: string) => void;
    onSaveBlocklist?: (names: string[]) => void;
  }) =>
    open ? (
      <div>
        <button onClick={() => onAddBlockedApp("Reddit")}>Block Reddit</button>
        {onSaveBlocklist && (
          <button onClick={() => onSaveBlocklist(["Discord", "Chrome"])}>
            Save Multi Blocklist
          </button>
        )}
      </div>
    ) : null,
}));

vi.mock("../hooks/useFocusHistory", () => ({
  useFocusHistory: () => ({
    sessions: [
      {
        date: new Date().toISOString().split("T")[0],
        duration_minutes: 30,
        completed: true,
        scheduled: false,
        timestamp: Date.now(),
      },
    ],
    addSession: vi.fn(),
    clearHistory: vi.fn(),
  }),
}));

vi.mock("../queries", () => ({
  useFocusSettings: () => mockUseFocusSettings(),
  useFocusSession: () => mockUseFocusSession(),
  useStartFocusSession: () => ({ mutate: mockStartMutate }),
  useStopFocusSession: () => ({ mutate: mockStopMutate }),
  useExtendFocusSession: () => ({ mutateAsync: mockExtendMutateAsync }),
  useUpdateFocusSettings: () => ({ mutateAsync: mockUpdateSettingsMutateAsync }),
  useAddFocusBlockedApp: () => ({ mutateAsync: mockAddBlockedMutateAsync }),
  useRemoveFocusBlockedApp: () => ({ mutateAsync: mockRemoveBlockedMutateAsync }),
}));

vi.mock("../services/api", () => ({
  api: {
    getInstalledApps: () => mockGetInstalledApps(),
    getAllApps: () => mockGetAllApps(),
  },
}));

describe("FocusMode", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mockGetInstalledApps.mockResolvedValue([
      { name: "Discord", categories: ["Communication"], icon: null, exec: null, desktop_file: "" },
    ]);
    mockGetAllApps.mockResolvedValue([]);
    mockUpdateSettingsMutateAsync.mockResolvedValue(undefined);
    mockExtendMutateAsync.mockResolvedValue(undefined);
    mockAddBlockedMutateAsync.mockResolvedValue(undefined);
    mockRemoveBlockedMutateAsync.mockResolvedValue(undefined);

    mockUseFocusSettings.mockReturnValue({
      data: {
        default_duration_minutes: 25,
        emergency_access_minutes: 10,
        blocked_apps: ["Discord"],
        notify_on_start: true,
        notify_on_end: true,
        block_notifications: true,
        schedules: [],
      },
    });
    mockUseFocusSession.mockReturnValue({
      data: {
        is_active: false,
        start_time: null,
        end_time: null,
        duration_minutes: null,
        minutes_remaining: null,
        blocked_apps: [],
        is_scheduled: false,
        schedule_name: null,
      },
    });
  });

  it("renders timer presets, start button, real stats, and blocked apps list", async () => {
    render(<FocusMode />);

    await waitFor(() => {
      expect(mockGetInstalledApps).toHaveBeenCalled();
    });

    expect(screen.getByText("Deep Work")).toBeInTheDocument();
    expect(screen.getByText("25:00")).toBeInTheDocument();
    expect(screen.getByText("Discord")).toBeInTheDocument();
    expect(screen.getByText("100%")).toBeInTheDocument();
    expect(screen.getByText("30m")).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "45m" }));
    expect(screen.getByText("45:00")).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: /start focus/i }));
    expect(mockStartMutate).toHaveBeenCalledWith(45);
  });

  it("renders pause, reset, and extend controls when focus session is active", async () => {
    const nowSec = Math.floor(Date.now() / 1000);
    mockUseFocusSession.mockReturnValue({
      data: {
        is_active: true,
        start_time: nowSec,
        end_time: nowSec + 1500,
        duration_minutes: 25,
        minutes_remaining: 25,
        blocked_apps: ["Discord"],
        is_scheduled: false,
        schedule_name: null,
      },
    });

    render(<FocusMode />);

    await waitFor(() => {
      expect(mockGetInstalledApps).toHaveBeenCalled();
    });

    fireEvent.click(screen.getByRole("button", { name: /extend focus by 5 minutes/i }));
    await waitFor(() => {
      expect(mockExtendMutateAsync).toHaveBeenCalledWith(5);
    });

    fireEvent.click(screen.getByRole("button", { name: /pause/i }));
    expect(mockStopMutate).toHaveBeenCalled();

    fireEvent.click(screen.getByRole("button", { name: /reset/i }));
    expect(mockStopMutate).toHaveBeenCalledTimes(2);
  });

  it("adds, saves, and removes blocked apps via blocklist controls", async () => {
    render(<FocusMode />);

    await waitFor(() => {
      expect(mockGetInstalledApps).toHaveBeenCalled();
    });

    fireEvent.click(screen.getByRole("button", { name: /manage blocklist/i }));
    fireEvent.click(screen.getByRole("button", { name: "Block Reddit" }));

    await waitFor(() => {
      expect(mockAddBlockedMutateAsync).toHaveBeenCalledWith("Reddit");
    });

    fireEvent.click(screen.getByRole("button", { name: "Save Multi Blocklist" }));
    await waitFor(() => {
      expect(mockUpdateSettingsMutateAsync).toHaveBeenCalledWith({
        blocked_apps: ["Discord", "Chrome"],
      });
    });

    fireEvent.click(screen.getByRole("button", { name: "Remove Discord from blocklist" }));
    await waitFor(() => {
      expect(mockRemoveBlockedMutateAsync).toHaveBeenCalledWith("Discord");
    });
  });

  it("persists timer settings from the settings dialog", async () => {
    render(<FocusMode />);

    await waitFor(() => {
      expect(mockGetInstalledApps).toHaveBeenCalled();
    });

    fireEvent.click(screen.getByRole("button", { name: /timer settings/i }));
    fireEvent.click(screen.getByRole("button", { name: "15m" }));
    fireEvent.click(screen.getByRole("button", { name: /save settings/i }));

    await waitFor(() => {
      expect(mockUpdateSettingsMutateAsync).toHaveBeenCalledWith({
        default_duration_minutes: 25,
        emergency_access_minutes: 15,
        block_notifications: true,
        notify_on_start: true,
        notify_on_end: true,
      });
    });
  });
});
