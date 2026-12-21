use super::CmdResult;
use crate::goals::{self, Achievement, Goal, GoalProgress, GoalType};
use crate::AppState;
use std::collections::HashMap;
use tauri::State;

#[tauri::command]
pub async fn get_goals(state: State<'_, AppState>) -> CmdResult<Vec<Goal>> {
    let goals_state = state.goals_state.lock().await;
    Ok(goals_state.goals.clone())
}

#[tauri::command]
pub async fn add_goal(state: State<'_, AppState>, goal: Goal) -> CmdResult<()> {
    let mut goals_state = state.goals_state.lock().await;
    goals_state.add_goal(goal);
    Ok(())
}

#[tauri::command]
pub async fn update_goal(state: State<'_, AppState>, goal: Goal) -> CmdResult<()> {
    let mut goals_state = state.goals_state.lock().await;
    goals_state.update_goal(goal);
    Ok(())
}

#[tauri::command]
pub async fn remove_goal(state: State<'_, AppState>, goal_id: String) -> CmdResult<()> {
    let mut goals_state = state.goals_state.lock().await;
    goals_state.remove_goal(&goal_id);
    Ok(())
}

#[tauri::command]
pub async fn get_goals_progress(state: State<'_, AppState>) -> CmdResult<Vec<GoalProgress>> {
    let db = state.db.lock().await;
    let goals_state = state.goals_state.lock().await;

    // Get today's usage data
    let apps = db.get_daily_usage()?;
    let categories = db.get_category_usage()?;

    let total_daily_minutes = (apps.iter().map(|a| a.duration_seconds).sum::<i64>() / 60) as i32;

    // Build usage maps
    let app_usage: HashMap<String, i32> = apps
        .iter()
        .map(|a| (a.app_name.clone(), (a.duration_seconds / 60) as i32))
        .collect();

    let category_usage: HashMap<String, i32> = categories
        .iter()
        .map(|c| (c.category.clone(), (c.total_seconds / 60) as i32))
        .collect();

    // Calculate progress for each goal
    let today = chrono::Local::now().date_naive();
    let progress: Vec<GoalProgress> = goals_state
        .get_goals_for_day(today)
        .iter()
        .map(|goal| {
            goals::calculate_goal_progress(goal, total_daily_minutes, &app_usage, &category_usage)
        })
        .collect();

    Ok(progress)
}

#[tauri::command]
pub async fn get_achievements(state: State<'_, AppState>) -> CmdResult<Vec<Achievement>> {
    let goals_state = state.goals_state.lock().await;
    Ok(goals_state.get_achievements())
}

#[tauri::command]
pub async fn get_goals_stats(state: State<'_, AppState>) -> CmdResult<GoalsStats> {
    let goals_state = state.goals_state.lock().await;
    Ok(GoalsStats {
        current_streak: goals_state.current_streak,
        longest_streak: goals_state.longest_streak,
        total_goals_met: goals_state.total_goals_met,
        focus_sessions_completed: goals_state.focus_sessions_completed,
    })
}

// Focus notes commands

#[tauri::command]
pub async fn init_onboarding_goals(
    state: State<'_, AppState>,
    daily_goal_minutes: i32,
    screen_limit_hours: i32,
) -> CmdResult<()> {
    let today = chrono::Local::now().format("%Y-%m-%d").to_string();
    let mut goals_state = state.goals_state.lock().await;

    goals_state.goals = vec![
        Goal {
            id: "onboarding-daily-screen".to_string(),
            name: "Daily Screen Time".to_string(),
            goal_type: GoalType::DailyLimit,
            target_minutes: screen_limit_hours * 60,
            days: vec![1, 2, 3, 4, 5, 6, 0],
            enabled: true,
            created_at: today.clone(),
        },
        Goal {
            id: "onboarding-deep-work".to_string(),
            name: "Deep Work".to_string(),
            goal_type: GoalType::MinimumProductive {
                category: "Development".to_string(),
            },
            target_minutes: daily_goal_minutes,
            days: vec![1, 2, 3, 4, 5, 6, 0],
            enabled: true,
            created_at: today,
        },
    ];

    Ok(())
}

#[derive(serde::Serialize)]
pub struct GoalsStats {
    current_streak: i32,
    longest_streak: i32,
    total_goals_met: i32,
    focus_sessions_completed: i32,
}
