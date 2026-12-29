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
const statusLabel = document.getElementById("status-label");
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

function describeStatus(state) {
  if (!state) {
    const detail = hasBridge() ? "Could not read the module status. Try refreshing." : "Open this WebUI from SukiSU Manager.";
    return ["Unavailable", "Status unavailable", detail];
  }
  const capped = state.policies.filter((policy) => policy.capped).length;
  if (!state.module_enabled) {
    return ["Disabled", "Module disabled", "Enable the module in SukiSU Manager."];
  }
  if (!state.enabled) {
    const detail = capped ? "Waiting for the CPU limits to restore." : "Turn on the saver to apply caps during tethering.";
    return ["Paused", "Hotspot saver is paused", detail];
  }
  if (!state.running) {
    return ["Unavailable", "Monitor is offline", "The saver monitor starts when the phone boots."];
  }
  if (state.hotspot === "unavailable") {
    return ["Unavailable", "Hotspot state unavailable", "The ap0 interface could not be read."];
  }
  if (state.hotspot === "down") {
    const detail = capped ? "Hotspot is off · Restoring CPU limits" : "Caps apply when the hotspot turns on.";
    return ["Waiting", "Waiting for hotspot", detail];
  }
  if (capped === 0) {
    if (state.policies.every((policy) => policy.max_khz === null)) {
      return ["Unavailable", "CPU limits unavailable", "The CPU policy limits could not be read."];
    }
    return ["Inactive", "Hotspot caps inactive", "Hotspot is on · 0 CPU policies capped"];
  }
  const policies = capped === 1 ? "1 CPU policy" : `${capped} CPU policies`;
  return ["Working", "Hotspot caps active", `Hotspot is on · ${policies} capped`];
}

function setText(element, value) {
  if (element.textContent !== value) element.textContent = value;
}

function ghz(khz) {
  return `${(khz / 1_000_000).toFixed(2)} GHz`;
}

function render({ confirmed, available, pending, message }) {
  const state = available ? confirmed : null;
  const [label, title, detail] = describeStatus(state);
  card.dataset.active = String(label === "Working");
  setText(statusLabel, label);
  setText(statusTitle, title);
  setText(statusDetail, detail);
  // If a read fails, leave the last confirmed switch positions visible.
  saver.setAttribute("aria-checked", String(confirmed?.enabled === true));
  dns.setAttribute("aria-checked", String(confirmed?.dns_enabled === true));
  saver.disabled = pending || !state?.module_enabled;
  dns.disabled = saver.disabled || typeof state?.dns_enabled !== "boolean";
  notice.dataset.pending = String(pending);
  setText(notice, message);
  setText(dnsStatus, state?.module_enabled && state.dns_enabled ? "Tap Action in SukiSU to check forwarding." : "");
  for (const row of rows) {
    const policy = state?.policies.find((item) => item.name === row.name);
    row.element.dataset.capped = String(Boolean(policy?.capped));
    if (Number.isInteger(policy?.max_khz)) {
      const current = ghz(policy.max_khz);
      setText(row.frequency, current);
      row.frequency.setAttribute("aria-label", `Current limit ${current}`);
      setText(row.detail, policy.capped ? row.name : `${row.name} · Target ${ghz(policy.target_khz)}`);
    } else {
      setText(row.frequency, "—");
      row.frequency.setAttribute("aria-label", "Current limit unavailable");
      setText(row.detail, state ? `${row.name} · Unavailable` : row.name);
    }
  }
  const offset = state?.applied_offset_mv ?? 0;
  setText(voltage, offset === 0 ? "No offset applied" : `${offset} mV applied`);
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
