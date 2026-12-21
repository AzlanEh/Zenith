import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, screen, fireEvent } from "@testing-library/react";
import { Dashboard } from "./Dashboard";

const mockUseDailyStats = vi.fn();
const mockUseWeeklyStats = vi.fn();
const mockUseGoalsProgress = vi.fn();
const mockUseAchievements = vi.fn();
const mockUseFocusHistory = vi.fn();

vi.mock("../queries", () => ({
  useDailyStats: () => mockUseDailyStats(),
  useWeeklyStats: () => mockUseWeeklyStats(),
  useGoalsProgress: () => mockUseGoalsProgress(),
  useAchievements: () => mockUseAchievements(),
}));

vi.mock("../hooks/useFocusHistory", () => ({
  useFocusHistory: () => mockUseFocusHistory(),
}));

describe("Dashboard", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    const today = new Date().toISOString().slice(0, 10);

    mockUseDailyStats.mockReturnValue({
      data: {
        total_seconds: 7200,
        apps: [
          {
            app_name: "VS Code",
            duration_seconds: 5400,
            session_count: 3,
            category: "Development",
          },
          {
            app_name: "Discord",
            duration_seconds: 1800,
            session_count: 2,
            category: "Social Media",
          },
        ],
      },
    });

    mockUseWeeklyStats.mockReturnValue({
      data: {
        total_seconds: 21600,
        days: [
          { date: today, total_seconds: 7200 },
          { date: "2026-12-20", total_seconds: 3600 },
          { date: "2026-12-19", total_seconds: 10800 },
        ],
      },
    });

    mockUseGoalsProgress.mockReturnValue({
      data: [
        {
          goal_id: "g1",
          goal_name: "Deep Coding",
          target_minutes: 120,
          current_minutes: 90,
          progress_percent: 75,
          is_met: false,
        },
        {
          goal_id: "g2",
          goal_name: "Social Cap",
          target_minutes: 60,
          current_minutes: 30,
          progress_percent: 50,
          is_met: true,
        },
      ],
    });

    mockUseAchievements.mockReturnValue({
      data: [
        {
          id: "a1",
          name: "First Focus",
          icon: "auto_awesome",
          earned_at: "2026-12-20T10:00:00Z",
        },
        {
          id: "a2",
          name: "Marathon",
          icon: "lock",
          earned_at: null,
        },
      ],
    });

    mockUseFocusHistory.mockReturnValue({
      sessions: [
        {
          date: today,
          duration_minutes: 25,
          completed: true,
          scheduled: false,
          timestamp: Date.now(),
        },
      ],
    });
  });

  it("renders system status header, today usage, and focus score", () => {
    render(<Dashboard />);

    expect(screen.getByText("System Status")).toBeInTheDocument();
    expect(screen.getByText("Today's Usage")).toBeInTheDocument();
    expect(screen.getByText("2h 0m")).toBeInTheDocument();
    expect(screen.getByText("1 sessions today")).toBeInTheDocument();
    // 5400 / 7200 = 75% -> Optimal
    expect(screen.getAllByText("75%").length).toBeGreaterThan(0);
    expect(screen.getByText("Optimal")).toBeInTheDocument();
  });

  it("renders empty states when no stats, goals, or achievements exist", () => {
    mockUseDailyStats.mockReturnValue({ data: { total_seconds: 0, apps: [] } });
    mockUseWeeklyStats.mockReturnValue({ data: { total_seconds: 0, days: [] } });
    mockUseGoalsProgress.mockReturnValue({ data: [] });
    mockUseAchievements.mockReturnValue({ data: [] });
    mockUseFocusHistory.mockReturnValue({ sessions: [] });

    render(<Dashboard />);

    expect(screen.getByText("No Data")).toBeInTheDocument();
    expect(screen.getByText("No goals set for today")).toBeInTheDocument();
    expect(screen.getByText("No activity recorded today")).toBeInTheDocument();
    expect(screen.getByText("No achievements yet")).toBeInTheDocument();
  });

  it("renders goals, activity log entries, and achievements", () => {
    render(<Dashboard />);

    expect(screen.getByText("Deep Coding")).toBeInTheDocument();
    expect(screen.getByText("Social Cap")).toBeInTheDocument();
    expect(screen.getByText("Focus Session")).toBeInTheDocument();
    expect(screen.getByText("VS Code")).toBeInTheDocument();
    expect(screen.getByText("First Focus")).toBeInTheDocument();
    expect(screen.getByText("Marathon")).toBeInTheDocument();
  });

  it("switches weekly telemetry view when paging week buttons are clicked", () => {
    render(<Dashboard />);

    const prevButton = screen.getByRole("button", { name: /previous week/i });
    const nextButton = screen.getByRole("button", { name: /next week/i });

    expect(nextButton).toBeDisabled();
    fireEvent.click(prevButton);
    expect(nextButton).toBeEnabled();
    fireEvent.click(nextButton);
    expect(nextButton).toBeDisabled();
  });
});
