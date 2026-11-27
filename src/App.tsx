import { lazy, Suspense, useCallback, useEffect, useState } from "react";
import { Sidebar, type NavTab } from "./components/Sidebar";
import { api } from "./lib/api";
import { TodayPage } from "./pages/TodayPage";
import type { DaemonStatus } from "./types/daylight";

const ApplicationsPage = lazy(() =>
  import("./pages/ApplicationsPage").then((m) => ({ default: m.ApplicationsPage }))
);
const WebsitesPage = lazy(() =>
  import("./pages/WebsitesPage").then((m) => ({ default: m.WebsitesPage }))
);
const TimelinePage = lazy(() =>
  import("./pages/TimelinePage").then((m) => ({ default: m.TimelinePage }))
);
const ReportsPage = lazy(() =>
  import("./pages/ReportsPage").then((m) => ({ default: m.ReportsPage }))
);
const SettingsPage = lazy(() =>
  import("./pages/SettingsPage").then((m) => ({ default: m.SettingsPage }))
);

export function App() {
  const [activeTab, setActiveTab] = useState<NavTab>("today");
  const [daemonStatus, setDaemonStatus] = useState<DaemonStatus | null>(null);
  const [theme, setTheme] = useState<string>("dark");

  const applyTheme = useCallback((nextTheme: string) => {
    setTheme(nextTheme);
    document.documentElement.classList.toggle("dark", nextTheme !== "light");
    document.documentElement.classList.toggle("light", nextTheme === "light");
  }, []);

  const refreshStatus = useCallback(async () => {
    try {
      const status = await api.getDaemonStatus();
      setDaemonStatus(status);
    } catch {
      setDaemonStatus(null);
    }
  }, []);

  useEffect(() => {
    void api
      .getSettings()
      .then((s) => applyTheme(s.theme))
      .catch(() => {});
  }, [applyTheme]);

  useEffect(() => {
    void refreshStatus();
    const timer = setInterval(() => void refreshStatus(), 5000);
    return () => clearInterval(timer);
  }, [refreshStatus]);

  const handleTogglePause = async () => {
    if (!daemonStatus?.running) return;
    if (daemonStatus.paused) {
      await api.resumeTracking();
    } else {
      await api.pauseTracking();
    }
    await refreshStatus();
  };

  return (
    <div
      className={`flex h-screen w-screen overflow-hidden ${
        theme === "light"
          ? "bg-slate-50 text-slate-900"
          : "bg-surface-950 text-slate-100"
      }`}
    >
      <Sidebar
        activeTab={activeTab}
        onSelectTab={setActiveTab}
        daemonStatus={daemonStatus}
        onTogglePause={() => void handleTogglePause()}
      />
      <main className="flex-1 overflow-y-auto px-8 py-6">
        <div className="mx-auto max-w-6xl">
          <Suspense
            fallback={
              <div className="py-12 text-center text-sm text-slate-400">
                Loading...
              </div>
            }
          >
            {activeTab === "today" && <TodayPage />}
            {activeTab === "applications" && <ApplicationsPage />}
            {activeTab === "websites" && <WebsitesPage />}
            {activeTab === "timeline" && <TimelinePage />}
            {activeTab === "reports" && <ReportsPage />}
            {activeTab === "settings" && (
              <SettingsPage
                daemonStatus={daemonStatus}
                onTogglePause={() => void handleTogglePause()}
                onThemeChange={applyTheme}
              />
            )}
          </Suspense>
        </div>
      </main>
    </div>
  );
}

export default App;
