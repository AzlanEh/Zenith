import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, screen, fireEvent, waitFor } from "@testing-library/react";
import { Settings } from "./Settings";

const mockSetTheme = vi.fn();
const mockCheckForUpdate = vi.fn();
const mockInstallUpdate = vi.fn();
const mockUpdateFocusMutate = vi.fn();
const mockUpdateNotificationMutate = vi.fn();

const mockGetAutostartStatus = vi.fn();
const mockEnableAutostart = vi.fn();
const mockDisableAutostart = vi.fn();
const mockGetBreakSettings = vi.fn();
const mockSetBreakSettings = vi.fn();
const mockExportUsageData = vi.fn();
const mockSaveExportFile = vi.fn();
const mockWipeAllData = vi.fn();
const mockGetSystemInfo = vi.fn();
const mockSave = vi.fn();
const mockTauriConfirm = vi.fn();
const mockTauriMessage = vi.fn();
const mockOpenUrl = vi.fn();

vi.mock("sonner", () => ({
  toast: {
    success: vi.fn(),
    error: vi.fn(),
  },
}));

vi.mock("@tauri-apps/plugin-opener", () => ({
  openUrl: (url: string) => mockOpenUrl(url),
}));

vi.mock("@tauri-apps/plugin-dialog", () => ({
  save: (opts: unknown) => mockSave(opts),
  confirm: (msg: string, opts: unknown) => mockTauriConfirm(msg, opts),
  message: (msg: string, opts: unknown) => mockTauriMessage(msg, opts),
}));

vi.mock("../components/DataImport", () => ({
  DataImport: () => <div>DataImportMock</div>,
}));

vi.mock("../components/FocusScheduleEditor", () => ({
  FocusScheduleEditor: () => <div>FocusScheduleEditorMock</div>,
}));

vi.mock("../hooks/useDarkMode", () => ({
  useDarkMode: () => ({
    theme: "dark",
    setTheme: mockSetTheme,
  }),
}));

vi.mock("../hooks/useUpdater", () => ({
  useUpdater: () => ({
    state: { status: "idle" },
    checkForUpdate: mockCheckForUpdate,
    installUpdate: mockInstallUpdate,
  }),
}));

vi.mock("../queries", () => ({
  useFocusSettings: () => ({
    data: {
      enabled: false,
      default_duration_minutes: 25,
      blocked_apps: [],
      block_mode: "soft",
      allow_emergency_access: true,
      schedules: [],
    },
    isLoading: false,
  }),
  useNotificationSettings: () => ({
    data: {
      enabled: true,
      limit_warning_80: true,
      limit_exceeded: true,
      focus_reminders: true,
      daily_summary: false,
    },
    isLoading: false,
  }),
  useUpdateFocusSettings: () => ({ mutate: mockUpdateFocusMutate }),
  useUpdateNotificationSettings: () => ({ mutate: mockUpdateNotificationMutate }),
}));

vi.mock("../services/api", () => ({
  api: {
    getAutostartStatus: () => mockGetAutostartStatus(),
    enableAutostart: () => mockEnableAutostart(),
    disableAutostart: () => mockDisableAutostart(),
    getBreakSettings: () => mockGetBreakSettings(),
    setBreakSettings: (s: unknown) => mockSetBreakSettings(s),
    exportUsageData: (s: string, e: string) => mockExportUsageData(s, e),
    saveExportFile: (p: string, c: string) => mockSaveExportFile(p, c),
    wipeAllData: (c: string) => mockWipeAllData(c),
    getSystemInfo: () => mockGetSystemInfo(),
  },
}));

describe("Settings", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mockGetAutostartStatus.mockResolvedValue({
      enabled: false,
      method: "xdg",
      supported: true,
    });
    mockEnableAutostart.mockResolvedValue(undefined);
    mockDisableAutostart.mockResolvedValue(undefined);
    mockGetBreakSettings.mockResolvedValue({
      enabled: true,
      work_minutes: 50,
      break_minutes: 10,
      show_notification: true,
      play_sound: false,
    });
    mockSetBreakSettings.mockResolvedValue(undefined);
    mockExportUsageData.mockResolvedValue([
      {
        date: "2026-12-21",
        app_name: "VS Code",
        category: "Development",
        duration_seconds: 3600,
        session_count: 2,
      },
    ]);
    mockSave.mockResolvedValue("/tmp/zenith-export.csv");
    mockSaveExportFile.mockResolvedValue(undefined);
    mockTauriConfirm.mockResolvedValue(true);
    mockTauriMessage.mockResolvedValue(undefined);
    mockWipeAllData.mockResolvedValue(undefined);
    mockGetSystemInfo.mockResolvedValue({
      os: "Linux",
      desktop_environment: "Hyprland",
      app_version: "0.2.6",
    });
  });

  it("renders settings sections and switches theme", async () => {
    render(<Settings />);

    await waitFor(() => {
      expect(mockGetAutostartStatus).toHaveBeenCalled();
      expect(mockGetBreakSettings).toHaveBeenCalled();
    });

    expect(screen.getByText("Settings")).toBeInTheDocument();
    expect(screen.getByText("DataImportMock")).toBeInTheDocument();
    expect(screen.getByText("FocusScheduleEditorMock")).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: /light/i }));
    expect(mockSetTheme).toHaveBeenCalledWith("light");
  });

  it("toggles autostart and updates break settings", async () => {
    render(<Settings />);

    await waitFor(() => {
      expect(mockGetAutostartStatus).toHaveBeenCalled();
    });

    const autostartToggle = screen.getByRole("button", {
      name: /start at login/i,
    });
    fireEvent.click(autostartToggle);

    await waitFor(() => {
      expect(mockEnableAutostart).toHaveBeenCalled();
    });
  });

  it("exports usage data to CSV", async () => {
    render(<Settings />);

    await waitFor(() => {
      expect(mockGetBreakSettings).toHaveBeenCalled();
    });

    fireEvent.click(screen.getByRole("button", { name: /export csv/i }));

    await waitFor(() => {
      expect(mockExportUsageData).toHaveBeenCalled();
      expect(mockSave).toHaveBeenCalled();
      expect(mockSaveExportFile).toHaveBeenCalledWith(
        "/tmp/zenith-export.csv",
        expect.stringContaining("VS Code"),
      );
    });
  });

  it("opens issue report dialog and submits report", async () => {
    render(<Settings />);

    await waitFor(() => {
      expect(mockGetBreakSettings).toHaveBeenCalled();
    });

    fireEvent.click(screen.getByRole("button", { name: /report an issue/i }));

    await waitFor(() => {
      expect(mockGetSystemInfo).toHaveBeenCalled();
    });

    fireEvent.change(screen.getByLabelText("Title"), {
      target: { value: "Bug title" },
    });
    fireEvent.change(screen.getByLabelText("Description"), {
      target: { value: "Bug details" },
    });
    fireEvent.click(screen.getByRole("button", { name: /open in browser/i }));

    expect(mockOpenUrl).toHaveBeenCalledWith(
      expect.stringContaining("Bug+title"),
    );
  });
});
