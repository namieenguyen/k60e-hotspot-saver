"use strict";

const binary = "/data/adb/modules/k60e_hotspot_saver/hotspot-saver";
const saverSetting = {
  key: "enabled", name: "Hotspot saver",
  on: "saver on", off: "saver off",
  enabling: "Resuming hotspot saver…", disabling: "Pausing hotspot saver…",
};
const dnsSetting = {
  key: "dns_enabled", name: "DNS fix",
  on: "dns on", off: "dns off",
  enabling: "Enabling DNS fix…", disabling: "Disabling DNS fix…",
};
const refreshButton = document.getElementById("refresh");
const saver = document.getElementById("saver");
const dns = document.getElementById("dns");
const dnsStatus = document.getElementById("dns-status");
const notice = document.getElementById("notice");
const card = document.getElementById("status-card");
const statusTitle = document.getElementById("status-title");
const statusDetail = document.getElementById("status-detail");
const voltage = document.getElementById("voltage");
const rows = Array.from(document.querySelectorAll("[data-policy]")).map((row) => ({
  element: row,
  detail: row.querySelector(".policy-detail"),
  frequency: row.querySelector(".frequency"),
  name: row.dataset.policy,
}));
let callbackId = 0;

function hasBridge() {
  return typeof window.ksu?.exec === "function";
}

function exec(command) {
  return new Promise((resolve, reject) => {
    if (!hasBridge()) {
      reject(new Error("Root bridge unavailable"));
      return;
    }
    const callback = `k60eHotspotSaver${Date.now()}_${callbackId++}`;
    const timeout = window.setTimeout(() => {
      delete window[callback];
      reject(new Error("Root command timed out"));
    }, 6000);
    function cleanup() {
      window.clearTimeout(timeout);
      delete window[callback];
    }
    window[callback] = (code, stdout) => {
      cleanup();
      if (code === 0) resolve(stdout);
      else reject(new Error("Root command failed"));
    };
    try {
      window.ksu.exec(command, "{}", callback);
    } catch (error) {
      cleanup();
      reject(error);
    }
  });
}

const policyLabels = {
  capped: "Capped",
  stricter_limit: "Stricter limit",
  superseded: "Superseded",
  unowned: "Unowned",
  unavailable: "Unavailable",
};

function policyState(policy) {
  if (!Number.isInteger(policy?.max_khz)) return "unavailable";
  // Older reports only identified owned caps. A lower limit alone proves nothing.
  if (policy.state === undefined) return policy.capped ? "capped" : null;
  return Object.hasOwn(policyLabels, policy.state) ? policy.state : "unavailable";
}

function restorationDetail(state) {
  const releasing = !state.module_enabled || !state.enabled || state.hotspot !== "up";
  const pending = state.policies.filter((policy) =>
    policy.restore_pending ?? (releasing && policyState(policy) === "capped")
  );
  if (!pending.length) return "";
  const count = pending.length === 1 ? "1 CPU policy" : `${pending.length} CPU policies`;
  if (!state.module_enabled || !state.running) {
    const showOffline = state.module_enabled && (!state.enabled || state.hotspot === "unavailable");
    const reason = showOffline ? "Monitor offline. " : "";
    return `Restoration pending for ${count}. ${reason}Automatic retries unavailable.`;
  }
  const stricter = pending.some((policy) => policy.state === "stricter_limit");
  return `Waiting to restore ${count}${stricter ? " · Stricter limit active" : ""}`;
}

function describeStatus(state) {
  if (!state) {
    const detail = hasBridge() ? "Could not read the module status. Try refreshing." : "Open this WebUI from SukiSU Manager.";
    return ["Status unavailable", detail];
  }
  const restore = restorationDetail(state);
  if (!state.module_enabled) {
    return ["Module disabled", restore || "Enable the module in SukiSU Manager."];
  }
  if (!state.enabled) {
    return ["Hotspot saver is paused", restore || "Turn on the saver to apply caps during tethering."];
  }
  if (state.hotspot === "unavailable") {
    return ["Hotspot state unavailable", restore || "The ap0 interface could not be read."];
  }
  if (!state.running) {
    return ["Monitor is offline", restore || "The saver monitor starts when the phone boots."];
  }
  if (state.hotspot === "down") {
    return ["Waiting for hotspot", restore || "Caps apply when the hotspot turns on."];
  }

  const states = state.policies.map(policyState);
  const count = (key) => states.filter((value) => value === key).length;
  const capped = count("capped");
  const stricter = count("stricter_limit");
  if (count("unavailable") === states.length) {
    return ["CPU policy status unavailable", "The limits or saved records could not be verified."];
  }
  const parts = [];
  if (capped) parts.push(`${capped} ${capped === 1 ? "policy" : "policies"} capped`);
  if (stricter) parts.push(`${stricter} stricter ${stricter === 1 ? "limit" : "limits"}`);
  for (const key of ["superseded", "unowned", "unavailable"]) {
    const total = count(key);
    if (key === "superseded" && total) parts.push(`${total} ${total === 1 ? "cap" : "caps"} superseded`);
    else if (total) parts.push(`${total} ${key}`);
  }
  const detail = parts.join(" · ") || "Hotspot is on · 0 CPU policies capped";
  return [capped ? "Hotspot caps active" : "Hotspot caps inactive", detail, capped > 0];
}

function setText(element, value) {
  if (element.textContent !== value) element.textContent = value;
}

function ghz(khz) {
  return `${(khz / 1_000_000).toFixed(2)} GHz`;
}

function render({ confirmed, available, pending, message }) {
  const state = available ? confirmed : null;
  const [title, detail, active = false] = describeStatus(state);
  card.dataset.active = String(active);
  setText(statusTitle, title);
  setText(statusDetail, detail);
  // If a read fails, leave the last confirmed switch positions visible.
  saver.setAttribute("aria-checked", String(confirmed?.enabled === true));
  dns.setAttribute("aria-checked", String(confirmed?.dns_enabled === true));
  // Keep keyboard focus during confirmation. toggle() ignores taps while pending.
  saver.disabled = !state?.module_enabled;
  dns.disabled = saver.disabled || typeof state?.dns_enabled !== "boolean";
  saver.setAttribute("aria-disabled", String(pending || saver.disabled));
  dns.setAttribute("aria-disabled", String(pending || dns.disabled));
  notice.dataset.pending = String(pending);
  setText(notice, message);
  setText(dnsStatus, state?.module_enabled && state.dns_enabled ? "Tap Action in SukiSU to check forwarding." : "");
  for (const row of rows) {
    const policy = state?.policies.find((item) => item.name === row.name);
    const ownership = policyState(policy);
    row.element.dataset.capped = String(ownership === "capped");
    if (Number.isInteger(policy?.max_khz)) {
      const current = ghz(policy.max_khz);
      setText(row.frequency, current);
      row.frequency.setAttribute("aria-label", `Current limit ${current}`);
      const label = policyLabels[ownership] ?? `Target ${ghz(policy.target_khz)}`;
      setText(row.detail, `${row.name} · ${label}`);
    } else {
      setText(row.frequency, "—");
      row.frequency.setAttribute("aria-label", "Current limit unavailable");
      setText(row.detail, state ? `${row.name} · Unavailable` : row.name);
    }
  }
  const offset = state?.applied_offset_mv;
  if (!Number.isInteger(offset)) setText(voltage, "Unavailable");
  else setText(voltage, offset === 0 ? "No offset applied" : `${offset} mV applied`);
}

function webuiCommands(run, show) {
  let confirmed = null;
  let available = false;
  let busy = false;
  let pending = null;

  async function readStatus() {
    try {
      const next = JSON.parse(await run(`${binary} webui-status`));
      if (typeof next?.enabled !== "boolean" || typeof next.module_enabled !== "boolean") return false;
      if (!Array.isArray(next.policies) || next.policies.some((policy) => !policy)) return false;
      // Older versions omit DNS. Once reported, a missing value is an incomplete read.
      if (next.dns_enabled !== undefined || confirmed?.dns_enabled !== undefined) {
        if (typeof next.dns_enabled !== "boolean") return false;
      }
      confirmed = next;
      return true;
    } catch {
      return false;
    }
  }

  async function applyChange({ setting, target }) {
    if (!available) return "Change cancelled. Status unavailable.";
    if (!confirmed.module_enabled) return "Change cancelled. Module disabled.";
    if (confirmed[setting.key] === target) return "";

    try {
      await run(`${binary} ${target ? setting.on : setting.off}`);
    } catch {
      // A timeout does not cancel the command. Verify even on failure.
    }
    available = await readStatus();
    if (!available) return `Could not confirm the change to ${setting.name}. Showing last known settings.`;
    if (confirmed[setting.key] !== target) {
      return `${setting.name} is still ${target ? "off" : "on"}. Check the setting and try again.`;
    }
    return "";
  }

  async function refresh() {
    if (busy) return;
    busy = true;
    // A tap during an outstanding read sets pending before we resume here.
    // A tap from idle can use the already confirmed status immediately.
    if (!pending) available = await readStatus();
    const message = pending ? await applyChange(pending) : "";
    pending = null;
    busy = false;
    show({ confirmed, available, pending: false, message });
  }

  function toggle(setting) {
    if (pending || !available || !confirmed.module_enabled || typeof confirmed[setting.key] !== "boolean") return;
    const target = !confirmed[setting.key];
    pending = { setting, target };
    const message = target ? setting.enabling : setting.disabling;
    show({ confirmed, available, pending: true, message });
    refresh();
  }

  return { refresh, toggle };
}

const { refresh, toggle } = webuiCommands(exec, render);
refreshButton.addEventListener("click", refresh);
saver.addEventListener("click", () => toggle(saverSetting));
dns.addEventListener("click", () => toggle(dnsSetting));
document.addEventListener("visibilitychange", () => {
  if (!document.hidden) refresh();
});
window.setInterval(() => {
  if (!document.hidden && hasBridge()) refresh();
}, 4000);
refresh();
