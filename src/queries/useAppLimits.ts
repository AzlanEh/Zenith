import { useQuery, useMutation, useQueryClient } from "@tanstack/react-query";
import { api } from "../services/api";
import type { AppLimit, AppLimitStatus } from "../types";

export function useAppLimits() {
  return useQuery<AppLimit[]>({
    queryKey: ["appLimits"],
    queryFn: () => api.getAppLimits(),
  });
}

export function useAppLimitsStatus() {
  return useQuery<AppLimitStatus[]>({
    queryKey: ["appLimitsStatus"],
    queryFn: () => api.getAppLimitsStatus(),
    refetchInterval: 10_000,
  });
}

export function useSetAppLimit() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({
      appName,
      minutes,
      blockWhenExceeded,
    }: {
      appName: string;
      minutes: number;
      blockWhenExceeded?: boolean;
    }) => api.setAppLimit(appName, minutes, blockWhenExceeded),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ["appLimits"] });
      queryClient.invalidateQueries({ queryKey: ["appLimitsStatus"] });
    },
  });
}

export function useRemoveAppLimit() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (appName: string) => api.removeAppLimit(appName),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ["appLimits"] });
      queryClient.invalidateQueries({ queryKey: ["appLimitsStatus"] });
    },
  });
}
