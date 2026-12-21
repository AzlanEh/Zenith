import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { render, screen, fireEvent, waitFor, act } from "@testing-library/react";
import { LimitPopupPage } from "./LimitPopupPage";
import type { ActiveBlockContext } from "@/types";

const mockGetActiveBlockContext = vi.fn();
const mockGetFocusSettings = vi.fn();
const mockGetEmergencyAccessRemaining = vi.fn();
const mockQuitBlockedApp = vi.fn();
const mockGrantEmergencyAccess = vi.fn();
const mockStopFocusSession = vi.fn();
const mockResolveAppIcon = vi.fn();
const mockClose = vi.fn();
const mockListen = vi.fn();

vi.mock("@/hooks/useDarkMode", () => ({
  useDarkMode: vi.fn(),
}));

vi.mock("@/services/api", () => ({
  api: {
    getActiveBlockContext: () => mockGetActiveBlockContext(),
    getFocusSettings: () => mockGetFocusSettings(),
    getEmergencyAccessRemaining: (app: string) => mockGetEmergencyAccessRemaining(app),
    quitBlockedApp: (app: string) => mockQuitBlockedApp(app),
    grantEmergencyAccess: (app: string) => mockGrantEmergencyAccess(app),
    stopFocusSession: () => mockStopFocusSession(),
    resolveAppIcon: (iconName: string) => mockResolveAppIcon(iconName),
  },
}));

vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => ({ close: mockClose }),
}));

vi.mock("@tauri-apps/api/event", () => ({
  listen: (...args: unknown[]) => mockListen(...args),
}));

describe("LimitPopupPage", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    window.history.pushState({}, "", "/limit-popup");
    mockGetFocusSettings.mockResolvedValue({ emergency_access_minutes: 15 });
    mockGetEmergencyAccessRemaining.mockResolvedValue(0);
    mockQuitBlockedApp.mockResolvedValue(undefined);
    mockGrantEmergencyAccess.mockResolvedValue(900);
    mockStopFocusSession.mockResolvedValue({});
    mockResolveAppIcon.mockResolvedValue(null);
    mockClose.mockResolvedValue(undefined);
    mockListen.mockResolvedValue(vi.fn());
  });

  afterEach(() => {
    vi.useRealTimers();
    delete (window as { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__;
    window.history.pushState({}, "", "/");
  });

  it("renders daily limit telemetry, progress bar, and quit action", async () => {
    mockGetActiveBlockContext.mockResolvedValue({
      app_name: "Chrome",
      reason: "daily_limit",
      pid: 1234,
      window_id: "0x1",
      process_name: "chrome",
      used_seconds: 3720,
      limit_minutes: 60,
      focus_remaining_seconds: null,
      schedule_name: null,
    });

    render(<LimitPopupPage />);

    await waitFor(() => {
      expect(screen.getByRole("heading", { level: 1, name: "Chrome" })).toBeInTheDocument();
    });

    expect(screen.getByRole("alertdialog")).toHaveAttribute("aria-labelledby", "hud-app-name");
    expect(screen.getByText("Limit Reached")).toBeInTheDocument();
    expect(screen.getByText("Daily allowance exceeded")).toBeInTheDocument();
    expect(screen.getByText("Used today")).toBeInTheDocument();
    expect(screen.getByText("1h 2m / 1h")).toBeInTheDocument();

    const progress = screen.getByRole("progressbar", { name: "Daily allowance usage" });
    expect(progress).toHaveAttribute("aria-valuenow", "100");
    expect(progress).toHaveAttribute("aria-valuemin", "0");
    expect(progress).toHaveAttribute("aria-valuemax", "100");

    expect(screen.getByRole("button", { name: "Emergency (15m)" })).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "Quit App" }));
    await waitFor(() => {
      expect(mockQuitBlockedApp).toHaveBeenCalledWith("Chrome");
    });
    expect(mockClose).toHaveBeenCalledTimes(1);
  });

  it("shows active emergency time remaining when already granted", async () => {
    mockGetActiveBlockContext.mockResolvedValue({
      app_name: "Chrome",
      reason: "daily_limit",
      pid: 1234,
      window_id: "0x1",
      process_name: "chrome",
      used_seconds: 1800,
      limit_minutes: 60,
      focus_remaining_seconds: null,
      schedule_name: null,
    });
    mockGetEmergencyAccessRemaining.mockResolvedValue(160);

    render(<LimitPopupPage />);

    await waitFor(() => {
      expect(screen.getByRole("button", { name: "Emergency (3m left)" })).toBeInTheDocument();
    });
    expect(screen.getByRole("progressbar")).toHaveAttribute("aria-valuenow", "50");
  });

  it("renders focus mode countdown, schedule, temporary pass, and end focus actions", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });

    mockGetActiveBlockContext.mockResolvedValue({
      app_name: "Discord",
      reason: "focus_mode",
      pid: 5678,
      window_id: "HWND(1)",
      process_name: "Discord",
      used_seconds: 0,
      limit_minutes: null,
      focus_remaining_seconds: 900,
      schedule_name: "Morning Deep Work",
    });

    render(<LimitPopupPage />);

    await waitFor(() => {
      expect(screen.getByRole("heading", { level: 1, name: "Discord" })).toBeInTheDocument();
    });

    expect(screen.getByText("Focus Active")).toBeInTheDocument();
    expect(screen.getByText("Scheduled · Morning Deep Work")).toBeInTheDocument();
    expect(screen.getByText("15:00")).toBeInTheDocument();
    expect(screen.queryByRole("progressbar")).not.toBeInTheDocument();

    await act(async () => {
      await vi.advanceTimersByTimeAsync(2000);
    });
    expect(screen.getByText("14:58")).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "Temporary Pass (15m)" }));
    await waitFor(() => {
      expect(mockClose).toHaveBeenCalledTimes(1);
    });
    expect(mockGrantEmergencyAccess).toHaveBeenCalledWith("Discord");

    const endFocusButton = screen.getByRole("button", { name: "End Focus" });
    await waitFor(() => {
      expect(endFocusButton).toBeEnabled();
    });
    fireEvent.click(endFocusButton);
    await waitFor(() => {
      expect(mockClose).toHaveBeenCalledTimes(2);
    });
    expect(mockStopFocusSession).toHaveBeenCalledTimes(1);
  });

  it("closes the window on Escape key and dismiss button", async () => {
    mockGetActiveBlockContext.mockResolvedValue(null);

    render(<LimitPopupPage />);

    await waitFor(() => {
      expect(screen.getByRole("button", { name: "Dismiss popup" })).toBeInTheDocument();
    });

    fireEvent.click(screen.getByRole("button", { name: "Dismiss popup" }));
    await waitFor(() => {
      expect(mockClose).toHaveBeenCalledTimes(1);
    });

    fireEvent.keyDown(window, { key: "Escape" });
    await waitFor(() => {
      expect(mockClose).toHaveBeenCalledTimes(2);
    });
  });

  it("falls back to URL query parameters when context is unavailable", async () => {
    window.history.pushState({}, "", "/limit-popup?app=Firefox&reason=focus_mode");
    mockGetActiveBlockContext.mockResolvedValue(null);

    render(<LimitPopupPage />);

    await waitFor(() => {
      expect(screen.getByRole("button", { name: "Temporary Pass (15m)" })).toBeInTheDocument();
    });

    expect(screen.getByRole("heading", { level: 1, name: "Firefox" })).toBeInTheDocument();
    expect(screen.getByText("Focus Active")).toBeInTheDocument();
    expect(screen.getByText("Focus session block")).toBeInTheDocument();
    expect(screen.getByText("Active")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Close App" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "End Focus" })).toBeInTheDocument();
  });

  it("updates HUD context when Tauri emits blocked-app-changed", async () => {
    (window as { __TAURI_INTERNALS__?: Record<string, unknown> }).__TAURI_INTERNALS__ = {};
    let handler: ((event: { payload: ActiveBlockContext }) => void) | undefined;
    mockListen.mockImplementation((_event: string, cb: (event: { payload: ActiveBlockContext }) => void) => {
      handler = cb;
      return Promise.resolve(vi.fn());
    });
    mockGetActiveBlockContext.mockResolvedValue(null);

    render(<LimitPopupPage />);

    await waitFor(() => {
      expect(screen.getByRole("button", { name: "Emergency (15m)" })).toBeInTheDocument();
    });
    expect(mockListen).toHaveBeenCalledWith("blocked-app-changed", expect.any(Function));

    act(() => {
      handler?.({
        payload: {
          app_name: "Slack",
          reason: "focus_mode",
          pid: 99,
          window_id: "0x9",
          process_name: "slack",
          used_seconds: 0,
          limit_minutes: null,
          focus_remaining_seconds: 300,
          schedule_name: null,
        },
      });
    });

    await waitFor(() => {
      expect(mockGetEmergencyAccessRemaining).toHaveBeenCalledWith("Slack");
    });
    expect(screen.getByRole("heading", { level: 1, name: "Slack" })).toBeInTheDocument();
    expect(screen.getByText("05:00")).toBeInTheDocument();
  });
});
