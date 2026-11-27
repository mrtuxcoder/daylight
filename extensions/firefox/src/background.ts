const NATIVE_HOST = "org.daylight.browser";
const BROWSER_NAME = "firefox";

interface NativeResponse {
  ok: boolean;
  daemon_connected: boolean;
  message?: string;
}

let port: browser.runtime.Port | null = null;
let daemonConnected = false;
let lastDomain: string | null = null;
let lastIncognito = false;
let isFocused = true;
let reconnectTimer: number | null = null;

function connectNative(): void {
  if (port) return;
  try {
    port = browser.runtime.connectNative(NATIVE_HOST);
    port.onMessage.addListener((msg: unknown) => {
      const resp = msg as NativeResponse;
      if (typeof resp?.daemon_connected === "boolean") {
        daemonConnected = resp.daemon_connected;
      }
    });
    port.onDisconnect.addListener(() => {
      port = null;
      daemonConnected = false;
      scheduleReconnect();
    });
    sendEvent({
      type: "heartbeat",
      browser: BROWSER_NAME,
      timestamp: new Date().toISOString(),
    });
    void syncCurrentActiveTab();
  } catch {
    port = null;
    daemonConnected = false;
    scheduleReconnect();
  }
}

function scheduleReconnect(): void {
  if (reconnectTimer !== null) return;
  reconnectTimer = globalThis.setTimeout(() => {
    reconnectTimer = null;
    connectNative();
  }, 5000);
}

function sendEvent(payload: Record<string, unknown>): void {
  if (!port) {
    connectNative();
  }
  try {
    port?.postMessage(payload);
  } catch {
    port = null;
    daemonConnected = false;
  }
}

function extractDomain(rawUrl?: string): string | null {
  if (!rawUrl) return null;
  try {
    const parsed = new URL(rawUrl);
    if (parsed.protocol !== "http:" && parsed.protocol !== "https:") {
      return null;
    }
    return parsed.hostname;
  } catch {
    return null;
  }
}

async function emitActiveTab(tab: browser.tabs.Tab): Promise<void> {
  lastIncognito = Boolean(tab.incognito);
  lastDomain = tab.incognito ? null : extractDomain(tab.url);

  sendEvent({
    type: "tab_activated",
    browser: BROWSER_NAME,
    tab_id: tab.id ?? -1,
    window_id: tab.windowId ?? -1,
    url: tab.incognito ? "" : tab.url ?? "",
    title: tab.incognito ? "" : tab.title ?? "",
    is_incognito: Boolean(tab.incognito),
    timestamp: new Date().toISOString(),
  });
}

async function syncCurrentActiveTab(): Promise<void> {
  try {
    const win = await browser.windows.getLastFocused({ populate: true });
    isFocused = Boolean(win.focused);
    sendEvent({
      type: "focus_changed",
      browser: BROWSER_NAME,
      is_focused: isFocused,
      timestamp: new Date().toISOString(),
    });
    if (isFocused && win.tabs) {
      const active = win.tabs.find((t) => t.active);
      if (active) {
        await emitActiveTab(active);
      }
    }
  } catch {
    // Ignore transient window query errors
  }
}

browser.tabs.onActivated.addListener(async (activeInfo) => {
  try {
    const tab = await browser.tabs.get(activeInfo.tabId);
    const win = await browser.windows.get(activeInfo.windowId);
    if (win.focused) {
      await emitActiveTab(tab);
    }
  } catch {
    // Tab may have closed before query completed
  }
});

browser.tabs.onUpdated.addListener((tabId, changeInfo, tab) => {
  if (!tab.active) return;
  if (!changeInfo.url && !changeInfo.title) return;

  lastIncognito = Boolean(tab.incognito);
  lastDomain = tab.incognito ? null : extractDomain(tab.url);

  sendEvent({
    type: "tab_updated",
    browser: BROWSER_NAME,
    tab_id: tabId,
    window_id: tab.windowId ?? -1,
    url: tab.incognito ? "" : tab.url ?? "",
    title: tab.incognito ? "" : tab.title ?? "",
    is_incognito: Boolean(tab.incognito),
    is_active_in_window: Boolean(tab.active),
    timestamp: new Date().toISOString(),
  });
});

browser.windows.onFocusChanged.addListener(async (windowId) => {
  if (windowId === browser.windows.WINDOW_ID_NONE) {
    isFocused = false;
    sendEvent({
      type: "focus_changed",
      browser: BROWSER_NAME,
      is_focused: false,
      timestamp: new Date().toISOString(),
    });
    return;
  }

  isFocused = true;
  sendEvent({
    type: "focus_changed",
    browser: BROWSER_NAME,
    is_focused: true,
    timestamp: new Date().toISOString(),
  });

  try {
    const tabs = await browser.tabs.query({ windowId, active: true });
    if (tabs[0]) {
      await emitActiveTab(tabs[0]);
    }
  } catch {
    // Ignore
  }
});

browser.idle.setDetectionInterval(60);
browser.idle.onStateChanged.addListener((newState) => {
  sendEvent({
    type: "idle_changed",
    browser: BROWSER_NAME,
    is_idle: newState !== "active",
    timestamp: new Date().toISOString(),
  });
});

browser.runtime.onMessage.addListener((msg: unknown) => {
  if ((msg as { type?: string })?.type === "get_popup_status") {
    return Promise.resolve({
      nativeHostConnected: port !== null,
      daemonConnected,
      isFocused,
      lastDomain,
      lastIncognito,
    });
  }
  return undefined;
});

browser.runtime.onInstalled.addListener(() => {
  connectNative();
});

browser.runtime.onStartup.addListener(() => {
  connectNative();
});

connectNative();
