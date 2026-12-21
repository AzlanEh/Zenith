import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, screen, fireEvent, waitFor } from "@testing-library/react";
import { Limits } from "./Limits";

const mockSetAppLimitMutateAsync = vi.fn();
const mockRemoveAppLimitMutateAsync = vi.fn();
const mockGetInstalledApps = vi.fn();
const mockGetAllApps = vi.fn();
const mockUseAppLimitsStatus = vi.fn();

vi.mock("sonner", () => ({
  toast: {
    success: vi.fn(),
    error: vi.fn(),
  },
}));

vi.mock("../components/AppIcon", () => ({
  AppIcon: ({ appName }: { appName: string }) => <span>{appName}Icon</span>,
}));

vi.mock("../components/CategoryManager", () => ({
  CategoryManager: () => <div>CategoryManagerMock</div>,
}));

vi.mock("../queries", () => ({
  useAppLimitsStatus: () => mockUseAppLimitsStatus(),
  useSetAppLimit: () => ({
    mutateAsync: mockSetAppLimitMutateAsync,
  }),
  useRemoveAppLimit: () => ({
    mutateAsync: mockRemoveAppLimitMutateAsync,
  }),
}));

vi.mock("../services/api", () => ({
  api: {
    getInstalledApps: () => mockGetInstalledApps(),
    getAllApps: () => mockGetAllApps(),
  },
}));

describe("Limits", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mockSetAppLimitMutateAsync.mockResolvedValue(undefined);
    mockRemoveAppLimitMutateAsync.mockResolvedValue(undefined);
    mockGetInstalledApps.mockResolvedValue([
      { name: "Zenith", categories: ["Utility"], icon: null, exec: null, desktop_file: "" },
      { name: "Slack", categories: ["Communication"], icon: null, exec: null, desktop_file: "" },
      {
        name: "Google Chrome",
        tracked_name: "Chrome",
        categories: ["Browsing"],
        icon: null,
        exec: "chrome.exe",
        desktop_file: "",
      },
    ]);
    mockGetAllApps.mockResolvedValue([]);
    mockUseAppLimitsStatus.mockReturnValue({
      data: [
        {
          id: 1,
          app_id: 10,
          app_name: "Discord",
          daily_limit_minutes: 60,
          block_when_exceeded: true,
          used_seconds: 1800,
          is_exceeded: false,
          emergency_remaining_seconds: 0,
        },
      ],
    });
  });

  it("renders existing app limits with usage and category manager", async () => {
    render(<Limits />);

    await waitFor(() => {
      expect(mockGetInstalledApps).toHaveBeenCalled();
    });

    expect(screen.getByText("Daily App Limits")).toBeInTheDocument();
    expect(screen.getByText("Discord")).toBeInTheDocument();
    expect(screen.getByText("1h limit")).toBeInTheDocument();
    expect(screen.getByText("30m used today")).toBeInTheDocument();
    expect(screen.getByText("CategoryManagerMock")).toBeInTheDocument();
  });

  it("renders empty state when no app limits are configured", async () => {
    mockUseAppLimitsStatus.mockReturnValue({ data: [] });
    render(<Limits />);

    await waitFor(() => {
      expect(mockGetInstalledApps).toHaveBeenCalled();
    });

    expect(screen.getByText('No app limits set. Click "Add App" to start.')).toBeInTheDocument();
  });

  it("filters apps in Add App dialog, chooses limit preset, and adds canonical tracked name", async () => {
    render(<Limits />);

    await waitFor(() => {
      expect(mockGetInstalledApps).toHaveBeenCalled();
    });

    fireEvent.click(screen.getByRole("button", { name: /add app/i }));

    expect(screen.getByText("Add Application")).toBeInTheDocument();
    expect(screen.getByText("Slack")).toBeInTheDocument();
    expect(screen.getByText("Google Chrome")).toBeInTheDocument();
    expect(screen.queryByText("Zenith")).not.toBeInTheDocument();

    fireEvent.change(screen.getByPlaceholderText("Search apps..."), {
      target: { value: "Chrome" },
    });
    expect(screen.getByText("Google Chrome")).toBeInTheDocument();
    expect(screen.queryByText("Slack")).not.toBeInTheDocument();

    fireEvent.click(screen.getByText("Google Chrome"));
    fireEvent.click(screen.getByRole("button", { name: "30m" }));
    fireEvent.click(screen.getByRole("button", { name: /add selected/i }));

    await waitFor(() => {
      expect(mockSetAppLimitMutateAsync).toHaveBeenCalledWith({
        appName: "Chrome",
        minutes: 30,
        blockWhenExceeded: true,
      });
    });
  });

  it("updates limit duration, toggles enforcement, and removes an existing limit", async () => {
    render(<Limits />);

    await waitFor(() => {
      expect(mockGetInstalledApps).toHaveBeenCalled();
    });

    const slider = screen.getByRole("slider", { name: /daily limit for discord/i });
    fireEvent.change(slider, { target: { value: "90" } });

    await waitFor(() => {
      expect(mockSetAppLimitMutateAsync).toHaveBeenCalledWith({
        appName: "Discord",
        minutes: 90,
        blockWhenExceeded: true,
      });
    });

    const toggleCheckbox = screen.getByRole("checkbox", {
      name: /block discord when exceeded/i,
    });
    fireEvent.click(toggleCheckbox);

    await waitFor(() => {
      expect(mockSetAppLimitMutateAsync).toHaveBeenCalledWith({
        appName: "Discord",
        minutes: 90,
        blockWhenExceeded: false,
      });
    });

    fireEvent.click(screen.getByRole("button", { name: /remove limit for discord/i }));
    await waitFor(() => {
      expect(mockRemoveAppLimitMutateAsync).toHaveBeenCalledWith("Discord");
    });
  });
});
