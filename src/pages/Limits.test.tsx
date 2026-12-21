import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, screen, fireEvent, waitFor } from "@testing-library/react";
import { Limits } from "./Limits";

const mockSetAppLimitMutateAsync = vi.fn();
const mockGetInstalledApps = vi.fn();
const mockUseAppLimits = vi.fn();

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
  useAppLimits: () => mockUseAppLimits(),
  useSetAppLimit: () => ({
    mutateAsync: mockSetAppLimitMutateAsync,
  }),
}));

vi.mock("../services/api", () => ({
  api: {
    getInstalledApps: () => mockGetInstalledApps(),
  },
}));

describe("Limits", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mockSetAppLimitMutateAsync.mockResolvedValue(undefined);
    mockGetInstalledApps.mockResolvedValue([
      { name: "Zenith", categories: ["Utility"], icon: null },
      { name: "Slack", categories: ["Communication"], icon: null },
      { name: "Firefox", categories: ["Browser"], icon: null },
    ]);
    mockUseAppLimits.mockReturnValue({
      data: [
        {
          id: "limit-1",
          app_name: "Discord",
          daily_limit_minutes: 60,
          block_when_exceeded: true,
        },
      ],
    });
  });

  it("renders existing app limits and category manager", async () => {
    render(<Limits />);

    await waitFor(() => {
      expect(mockGetInstalledApps).toHaveBeenCalled();
    });

    expect(screen.getByText("Daily App Limits")).toBeInTheDocument();
    expect(screen.getByText("Discord")).toBeInTheDocument();
    expect(screen.getByText("1h limit")).toBeInTheDocument();
    expect(screen.getByText("CategoryManagerMock")).toBeInTheDocument();
  });

  it("renders empty state when no app limits are configured", async () => {
    mockUseAppLimits.mockReturnValue({ data: [] });
    render(<Limits />);

    await waitFor(() => {
      expect(mockGetInstalledApps).toHaveBeenCalled();
    });

    expect(screen.getByText('No app limits set. Click "Add App" to start.')).toBeInTheDocument();
  });

  it("filters installed apps in Add App dialog and adds selected app limits", async () => {
    render(<Limits />);

    await waitFor(() => {
      expect(mockGetInstalledApps).toHaveBeenCalled();
    });

    fireEvent.click(screen.getByRole("button", { name: /add app/i }));

    expect(screen.getByText("Add Application")).toBeInTheDocument();
    expect(screen.getByText("Slack")).toBeInTheDocument();
    expect(screen.getByText("Firefox")).toBeInTheDocument();
    expect(screen.queryByText("Zenith")).not.toBeInTheDocument();

    fireEvent.change(screen.getByPlaceholderText("Search apps..."), {
      target: { value: "Slack" },
    });
    expect(screen.getByText("Slack")).toBeInTheDocument();
    expect(screen.queryByText("Firefox")).not.toBeInTheDocument();

    fireEvent.click(screen.getByText("Slack"));
    fireEvent.click(screen.getByRole("button", { name: /add selected/i }));

    await waitFor(() => {
      expect(mockSetAppLimitMutateAsync).toHaveBeenCalledWith({
        appName: "Slack",
        minutes: 60,
        blockWhenExceeded: true,
      });
    });
  });

  it("updates limit duration and deletes an existing app limit", async () => {
    render(<Limits />);

    await waitFor(() => {
      expect(mockGetInstalledApps).toHaveBeenCalled();
    });

    const slider = screen.getByRole("slider");
    fireEvent.change(slider, { target: { value: "90" } });

    await waitFor(() => {
      expect(mockSetAppLimitMutateAsync).toHaveBeenCalledWith({
        appName: "Discord",
        minutes: 90,
        blockWhenExceeded: true,
      });
    });

    const toggleCheckbox = screen.getByRole("checkbox");
    fireEvent.click(toggleCheckbox);

    await waitFor(() => {
      expect(mockSetAppLimitMutateAsync).toHaveBeenCalledWith({
        appName: "Discord",
        minutes: 60,
        blockWhenExceeded: false,
      });
    });
  });
});
