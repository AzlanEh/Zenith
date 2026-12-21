import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, screen, fireEvent, waitFor } from "@testing-library/react";
import { FocusMode } from "./FocusMode";

const mockStartMutate = vi.fn();
const mockStopMutate = vi.fn();
const mockUpdateSettingsMutate = vi.fn();
const mockAddBlockedMutateAsync = vi.fn();
const mockRemoveBlockedMutateAsync = vi.fn();
const mockGetInstalledApps = vi.fn();
const mockSetFocusSettings = vi.fn();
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
  }: {
    open: boolean;
    onAddBlockedApp: (name: string) => void;
  }) =>
    open ? (
      <div>
        <button onClick={() => onAddBlockedApp("Reddit")}>Block Reddit</button>
      </div>
    ) : null,
}));

vi.mock("../hooks/useFocusHistory", () => ({
  useFocusHistory: () => ({
    sessions: [],
    addSession: vi.fn(),
    clearHistory: vi.fn(),
  }),
}));

vi.mock("../queries", () => ({
  useFocusSettings: () => mockUseFocusSettings(),
  useFocusSession: () => mockUseFocusSession(),
  useStartFocusSession: () => ({ mutate: mockStartMutate }),
  useStopFocusSession: () => ({ mutate: mockStopMutate }),
  useUpdateFocusSettings: () => ({ mutate: mockUpdateSettingsMutate }),
  useAddFocusBlockedApp: () => ({ mutateAsync: mockAddBlockedMutateAsync }),
  useRemoveFocusBlockedApp: () => ({ mutateAsync: mockRemoveBlockedMutateAsync }),
}));

vi.mock("../services/api", () => ({
  api: {
    getInstalledApps: () => mockGetInstalledApps(),
    setFocusSettings: (s: unknown) => mockSetFocusSettings(s),
  },
}));

describe("FocusMode", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mockGetInstalledApps.mockResolvedValue([
      { name: "Discord", categories: ["Communication"], icon: null },
    ]);
    mockSetFocusSettings.mockResolvedValue(undefined);
    mockAddBlockedMutateAsync.mockResolvedValue(undefined);
    mockRemoveBlockedMutateAsync.mockResolvedValue(undefined);

    mockUseFocusSettings.mockReturnValue({
      data: {
        enabled: false,
        default_duration_minutes: 25,
        blocked_apps: ["Discord"],
        block_mode: "soft",
        allow_emergency_access: true,
        schedules: [],
      },
    });
    mockUseFocusSession.mockReturnValue({
      data: {
        is_active: false,
        start_time: null,
        end_time: null,
        duration_minutes: null,
        is_scheduled: false,
      },
    });
  });

  it("renders timer presets, start button, and blocked apps list", async () => {
    render(<FocusMode />);

    await waitFor(() => {
      expect(mockGetInstalledApps).toHaveBeenCalled();
    });

    expect(screen.getByText("Deep Work")).toBeInTheDocument();
    expect(screen.getByText("25:00")).toBeInTheDocument();
    expect(screen.getByText("Discord")).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "45m" }));
    expect(screen.getByText("45:00")).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: /start focus/i }));
    expect(mockStartMutate).toHaveBeenCalledWith(45);
  });

  it("renders pause and stop controls when focus session is active", async () => {
    const nowSec = Math.floor(Date.now() / 1000);
    mockUseFocusSession.mockReturnValue({
      data: {
        is_active: true,
        start_time: nowSec,
        end_time: nowSec + 1500,
        duration_minutes: 25,
        is_scheduled: false,
      },
    });

    render(<FocusMode />);

    await waitFor(() => {
      expect(mockGetInstalledApps).toHaveBeenCalled();
    });

    fireEvent.click(screen.getByRole("button", { name: /pause/i }));
    expect(mockStopMutate).toHaveBeenCalled();

    fireEvent.click(screen.getByRole("button", { name: /reset/i }));
    expect(mockStopMutate).toHaveBeenCalledTimes(2);
  });

  it("adds and removes blocked apps via blocklist controls", async () => {
    render(<FocusMode />);

    await waitFor(() => {
      expect(mockGetInstalledApps).toHaveBeenCalled();
    });

    fireEvent.click(screen.getByRole("button", { name: /manage blocklist/i }));
    fireEvent.click(screen.getByRole("button", { name: "Block Reddit" }));

    await waitFor(() => {
      expect(mockAddBlockedMutateAsync).toHaveBeenCalledWith("Reddit");
    });

    fireEvent.click(screen.getByRole("button", { name: "Remove Discord from blocklist" }));
    await waitFor(() => {
      expect(mockRemoveBlockedMutateAsync).toHaveBeenCalledWith("Discord");
    });
  });

  it("saves timer settings from the settings dialog", async () => {
    render(<FocusMode />);

    await waitFor(() => {
      expect(mockGetInstalledApps).toHaveBeenCalled();
    });

    fireEvent.click(screen.getByRole("button", { name: /timer settings/i }));
    fireEvent.click(screen.getByRole("button", { name: /save settings/i }));

    await waitFor(() => {
      expect(mockSetFocusSettings).toHaveBeenCalled();
      expect(mockUpdateSettingsMutate).toHaveBeenCalledWith({
        default_duration_minutes: 25,
      });
    });
  });
});
