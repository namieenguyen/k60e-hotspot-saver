"use strict";

const binary = "/data/adb/modules/k60e_hotspot_saver/hotspot-saver";
const commands = {
  status: `${binary} webui-status`,
  enable: `${binary} saver on`,
  disable: `${binary} saver off`,
  enableDns: `${binary} dns on`,
  disableDns: `${binary} dns off`,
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
let state = null;
let busy = false;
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

function describeStatus() {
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

function render() {
  const [label, title, detail] = describeStatus();
  card.dataset.active = String(label === "Working");
  setText(statusLabel, label);
  setText(statusTitle, title);
  setText(statusDetail, detail);
  saver.setAttribute("aria-checked", String(Boolean(state?.enabled && state.module_enabled)));
  const dnsEnabled = Boolean(state?.dns_enabled && state.module_enabled);
  dns.setAttribute("aria-checked", String(dnsEnabled));
  setText(dnsStatus, dnsEnabled ? "Tap Action in SukiSU to check forwarding." : "");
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

async function refresh(settingCommand) {
  if (busy) return;
  busy = true;
  if (settingCommand) {
    saver.disabled = true;
    dns.disabled = true;
    notice.textContent = "";
    try {
      await exec(settingCommand);
    } catch {
      notice.textContent = "Could not confirm the setting. Check the switch and try again.";
    }
  }
  try {
    state = JSON.parse(await exec(commands.status));
    if (!state || typeof state.enabled !== "boolean" || !Array.isArray(state.policies)) {
      throw new Error("Invalid module status");
    }
    render();
  } catch {
    state = null;
    render();
  } finally {
    saver.disabled = !state?.module_enabled;
    dns.disabled = !state?.module_enabled || typeof state.dns_enabled !== "boolean";
    busy = false;
  }
}

refreshButton.addEventListener("click", () => refresh());
saver.addEventListener("click", () => {
  if (state?.module_enabled) refresh(state.enabled ? commands.disable : commands.enable);
});
dns.addEventListener("click", () => {
  if (state?.module_enabled) refresh(state.dns_enabled ? commands.disableDns : commands.enableDns);
});
document.addEventListener("visibilitychange", () => {
  if (!document.hidden) refresh();
});
window.setInterval(() => {
  if (!document.hidden && hasBridge()) refresh();
}, 4000);
refresh();
