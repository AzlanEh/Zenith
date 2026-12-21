import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, screen, fireEvent, waitFor } from "@testing-library/react";
import { LimitPopupPage } from "./LimitPopupPage";

const mockGetActiveBlockContext = vi.fn();
const mockGetFocusSettings = vi.fn();
const mockGetEmergencyAccessRemaining = vi.fn();
const mockQuitBlockedApp = vi.fn();
const mockGrantEmergencyAccess = vi.fn();
const mockStopFocusSession = vi.fn();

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
  },
}));

describe("LimitPopupPage", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mockGetFocusSettings.mockResolvedValue({ emergency_access_minutes: 15 });
    mockGetEmergencyAccessRemaining.mockResolvedValue(0);
    mockQuitBlockedApp.mockResolvedValue(undefined);
    mockGrantEmergencyAccess.mockResolvedValue(900);
    mockStopFocusSession.mockResolvedValue({});
  });

  it("renders daily limit context and quits or grants emergency access", async () => {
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
      expect(screen.getByText("Chrome")).toBeInTheDocument();
    });
    expect(screen.getByText("Limit Enforcement")).toBeInTheDocument();
    expect(screen.getByText("Daily Allowance Exceeded")).toBeInTheDocument();
    expect(screen.getByText(/Used 1h 2m \/ 1h today/i)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /emergency access \(15 min\)/i })).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: /quit application/i }));
    await waitFor(() => {
      expect(mockQuitBlockedApp).toHaveBeenCalledWith("Chrome");
    });
  });

  it("renders focus mode context with close app, temporary pass, and end focus actions", async () => {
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
      expect(screen.getByText("Discord")).toBeInTheDocument();
    });
    expect(screen.getByText("Focus Mode Active")).toBeInTheDocument();
    expect(screen.getByText(/Morning Deep Work/)).toBeInTheDocument();
    expect(screen.getByText(/Focus remaining: 15:00/)).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: /temporary pass \(15 min\)/i }));
    await waitFor(() => {
      expect(mockGrantEmergencyAccess).toHaveBeenCalledWith("Discord");
    });

    fireEvent.click(screen.getByRole("button", { name: /end focus session/i }));
    await waitFor(() => {
      expect(mockStopFocusSession).toHaveBeenCalled();
    });
  });
});
