interface PopupStatus {
  nativeHostConnected: boolean;
  daemonConnected: boolean;
  isFocused: boolean;
  lastDomain: string | null;
  lastIncognito: boolean;
}

async function renderStatus(): Promise<void> {
  const badge = document.getElementById("status-badge");
  const domainEl = document.getElementById("domain-value");
  if (!badge || !domainEl) return;

  try {
    const status = (await browser.runtime.sendMessage({
      type: "get_popup_status",
    })) as PopupStatus;

    if (status.daemonConnected) {
      badge.textContent = "Connected";
      badge.className = "badge ok";
    } else if (status.nativeHostConnected) {
      badge.textContent = "Daemon Offline";
      badge.className = "badge warn";
    } else {
      badge.textContent = "Disconnected";
      badge.className = "badge warn";
    }

    if (status.lastIncognito) {
      domainEl.textContent = "Private Window (Excluded)";
    } else if (status.lastDomain) {
      domainEl.textContent = status.lastDomain;
    } else {
      domainEl.textContent = "No active web tab";
    }
  } catch {
    badge.textContent = "Error";
    badge.className = "badge warn";
  }
}

void renderStatus();
