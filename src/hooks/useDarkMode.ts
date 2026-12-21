import { useEffect, useMemo, useState } from "react";

type Theme = "light" | "dark" | "system";

const THEME_STORAGE_KEY = "zenith-theme";

function getSystemTheme(): "light" | "dark" {
  return window.matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light";
}

function parseTheme(value: string | null): Theme {
  if (value === "light" || value === "dark" || value === "system") return value;
  return "system";
}

function getStoredTheme(): Theme {
  return parseTheme(localStorage.getItem(THEME_STORAGE_KEY));
}

export function useDarkMode() {
  const [theme, setThemeState] = useState<Theme>(getStoredTheme);

  const resolvedTheme = useMemo<"light" | "dark">(
    () => theme === "system" ? getSystemTheme() : theme,
    [theme],
  );

  useEffect(() => {
    const root = document.documentElement;
    const effectiveTheme = theme === "system" ? getSystemTheme() : theme;
    root.classList.remove("light", "dark");
    root.classList.add(effectiveTheme);
  }, [theme]);

  useEffect(() => {
    const handleStorage = (event: StorageEvent) => {
      if (event.key === THEME_STORAGE_KEY) {
        setThemeState(parseTheme(event.newValue));
      } else if (event.key === null) {
        setThemeState(getStoredTheme());
      }
    };
    window.addEventListener("storage", handleStorage);
    return () => window.removeEventListener("storage", handleStorage);
  }, []);

  useEffect(() => {
    if (theme !== "system") return;
    const mq = window.matchMedia("(prefers-color-scheme: dark)");
    const handler = () => {
      const t = getSystemTheme();
      document.documentElement.classList.remove("light", "dark");
      document.documentElement.classList.add(t);
    };
    mq.addEventListener("change", handler);
    return () => mq.removeEventListener("change", handler);
  }, [theme]);

  const setTheme = (newTheme: Theme) => {
    localStorage.setItem(THEME_STORAGE_KEY, newTheme);
    setThemeState(newTheme);
  };

  return { theme, resolvedTheme, setTheme, isDark: resolvedTheme === "dark" };
}
