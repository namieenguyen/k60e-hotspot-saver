"use strict";

const assert = require("node:assert/strict");
const { readFileSync } = require("node:fs");
const { join } = require("node:path");
const { test } = require("node:test");
const { runInNewContext } = require("node:vm");

const app = readFileSync(join(__dirname, "../module/webroot/app.js"), "utf8");
const binary = "/data/adb/modules/k60e_hotspot_saver/hotspot-saver";
const status = { enabled: true, dns_enabled: false, module_enabled: true, running: true, hotspot: "down", policies: [] };

// Drive the shipped script via its DOM events and SukiSU callbacks. No real
// commands or wall-clock delays, even when a test leaves a read outstanding.
function webui() {
  function element() {
    const events = {};
    return {
      dataset: {},
      textContent: "",
      addEventListener(name, fn) { events[name] = fn; },
      setAttribute(name, value) { this[name] = value; },
      click() { if (!this.disabled) events.click(); },
      resume() { events.visibilitychange(); },
    };
  }
  const elements = {};
  const rows = ["policy0", "policy4", "policy7"].map((policy) => ({
    dataset: { policy },
    detail: element(),
    frequency: element(),
    querySelector(selector) {
      return { ".policy-detail": this.detail, ".frequency": this.frequency }[selector];
    },
  }));
  const document = {
    ...element(),
    getElementById(id) { return elements[id] ??= element(); },
    querySelectorAll(selector) { return selector === "[data-policy]" ? rows : []; },
  };
  let poll;
  let timeout;
  const commands = [];
  const window = {
    ksu: { exec(command, options, callback) { commands.push({ command, callback }); } },
    setInterval(fn, ms) { assert.equal(ms, 4000); poll = fn; },
    setTimeout(fn, ms) { assert.equal(ms, 6000); timeout = fn; return fn; },
    clearTimeout(id) { if (timeout === id) timeout = null; },
  };
  runInNewContext(app, { document, window });

  async function finish(expected, stdout = "", code = 0) {
    assert.equal(commands.length, 1, "expected exactly one outstanding bridge command");
    const { command, callback } = commands.shift();
    assert.equal(command, binary + " " + expected);
    if (code === "timeout") timeout();
    else window[callback](code, stdout);
    await new Promise(setImmediate);
    assert.equal(window[callback], undefined, "callback should be released");
  }

  return {
    ...elements, rows, poll, resume: document.resume, finish,
    read: (values = {}) => finish("webui-status", JSON.stringify({ ...status, ...values })),
    idle() { assert.deepEqual(commands, []); },
    locked(expected) {
      assert.equal(elements.saver["aria-disabled"], String(expected));
      assert.equal(elements.dns["aria-disabled"], String(expected));
    },
  };
}

for (const [id, field, command] of [["saver", "enabled", "saver off"], ["dns", "dns_enabled", "dns on"]]) {
  for (const trigger of ["poll", "refresh", "resume"]) {
    test(`${id} tap during ${trigger} takes priority over repeat refreshes`, async () => {
      const ui = webui();
      await ui.read();
      if (trigger === "refresh") ui.refresh.click();
      else ui[trigger]();
      ui.locked(false);
      ui[id].click();
      ui.locked(true);
      assert.equal(ui[id].disabled, false, "pending switch stays focusable");
      assert.equal(ui[id]["aria-checked"], String(status[field]));
      assert.match(ui.notice.textContent, id === "dns" ? /enabling.*DNS/i : /pausing.*saver/i);
      assert.equal(ui.notice.dataset.pending, "true");
      ui.poll();
      ui.saver.click();
      ui.dns.click();
      assert.equal(ui.notice.textContent, id === "dns" ? "Enabling DNS fix…" : "Pausing hotspot saver…");
      await ui.read();
      ui.locked(true);
      ui.resume();
      await ui.finish(command);
      ui.locked(true);
      assert.equal(ui[id]["aria-checked"], String(status[field]));
      ui.poll();
      await ui.read({ [field]: !status[field] });
      ui.idle();
      ui.locked(false);
      assert.equal(ui[id]["aria-checked"], String(!status[field]));
      assert.equal(ui.notice.textContent, "");
    });
  }
}

test("only a reported zero offset confirms that no offset was applied", async () => {
  const ui = webui();
  await ui.read();
  assert.equal(ui.voltage.textContent, "Unavailable");
  ui.poll();
  await ui.read({ applied_offset_mv: 0 });
  assert.equal(ui.voltage.textContent, "No offset applied");
  ui.poll();
  await ui.finish("webui-status", "", 1);
  assert.equal(ui.voltage.textContent, "Unavailable");
  assert.equal(ui.saver.disabled, true);
  assert.equal(ui.dns.disabled, true);
});

test("skip a queued write if the fresh status already matches", async () => {
  const ui = webui();
  await ui.read();
  ui.poll();
  ui.dns.click();
  await ui.read({ dns_enabled: true });
  ui.idle();
  ui.locked(false);
  assert.equal(ui.dns["aria-checked"], "true");
  assert.equal(ui.notice.textContent, "");
});

for (const reason of ["disabled", "timeout", "invalid"]) {
  test(`cancel a queued change on ${reason} status, then recover without replay`, async () => {
    const ui = webui();
    await ui.read();
    ui.poll();
    ui.saver.click();
    if (reason === "disabled") await ui.read({ module_enabled: false });
    if (reason === "timeout") await ui.finish("webui-status", "", "timeout");
    if (reason === "invalid") await ui.read({ module_enabled: "true" });
    ui.idle();
    ui.locked(true);
    assert.match(ui.notice.textContent, /cancel/i);
    assert.equal(ui.notice.dataset.pending, "false");
    ui.poll();
    await ui.read();
    ui.idle();
    ui.locked(false);
    assert.equal(ui.notice.textContent, "");
  });
}

for (const code of [0, 1, "timeout"]) {
  test(`write result ${code} requires read-back and warns on mismatch`, async () => {
    const ui = webui();
    await ui.read({ dns_enabled: true });
    ui.dns.click();
    await ui.finish("dns off", "", code);
    await ui.read({ dns_enabled: true });
    ui.idle();
    assert.equal(ui.dns["aria-checked"], "true");
    assert.match(ui.notice.textContent, /DNS.*still on/i);
    ui.locked(false);
    ui.poll();
    await ui.read();
    ui.idle();
    assert.equal(ui.notice.textContent, "");
    assert.equal(ui.dns["aria-checked"], "false");
  });
}

test("a timed-out write can still be confirmed without a second write", async () => {
  const ui = webui();
  await ui.read({ enabled: false });
  ui.saver.click();
  await ui.finish("saver on", "", "timeout");
  await ui.read();
  ui.idle();
  ui.locked(false);
  assert.equal(ui.saver["aria-checked"], "true");
  assert.equal(ui.notice.textContent, "");
});

test("failed confirmation retains both positions until a successful poll", async () => {
  const ui = webui();
  await ui.read({ dns_enabled: true });
  ui.saver.click();
  await ui.finish("saver off");
  await ui.finish("webui-status", "invalid JSON");
  ui.locked(true);
  assert.equal(ui.saver["aria-checked"], "true");
  assert.equal(ui.dns["aria-checked"], "true");
  assert.match(ui.notice.textContent, /could not confirm/i);
  assert.match(ui["status-title"].textContent, /unavailable/i);
  ui.poll();
  await ui.finish("webui-status", "", 1);
  ui.locked(true);
  assert.equal(ui.dns["aria-checked"], "true");
  ui.poll();
  await ui.read({ enabled: false, dns_enabled: true });
  ui.idle();
  ui.locked(false);
  assert.equal(ui.saver["aria-checked"], "false");
  assert.equal(ui.notice.textContent, "");
});

test("keep the newest confirmed preferences when read-back fails", async () => {
  const ui = webui();
  await ui.read();
  ui.poll();
  ui.saver.click();
  await ui.read({ dns_enabled: true });
  await ui.finish("saver off");
  await ui.finish("webui-status", "", "timeout");
  ui.locked(true);
  assert.equal(ui.saver["aria-checked"], "true");
  assert.equal(ui.dns["aria-checked"], "true");
  ui.poll();
  await ui.read({ dns_enabled: undefined });
  ui.locked(true);
  assert.equal(ui.dns["aria-checked"], "true");
  ui.poll();
  await ui.read({ enabled: false, dns_enabled: true });
  ui.locked(false);
  ui.idle();
});

test("a status without DNS support still allows saver changes", async () => {
  const ui = webui();
  await ui.read({ dns_enabled: undefined });
  assert.equal(ui.dns.disabled, true);
  assert.equal(ui.saver.disabled, false);
  ui.saver.click();
  await ui.finish("saver off");
  await ui.read({ enabled: false, dns_enabled: undefined });
  ui.idle();
  assert.equal(ui.dns.disabled, true);
  assert.equal(ui.saver["aria-checked"], "false");
});

const capped = { name: "policy0", max_khz: 1500000, target_khz: 1500000, capped: true,
  state: "capped", saved_max_khz: 2000000, restore_pending: false };
const stricter = { name: "policy4", max_khz: 1600000, target_khz: 1800000, capped: false,
  state: "stricter_limit", saved_max_khz: 3000000, restore_pending: false };
const superseded = { name: "policy7", max_khz: 2400000, target_khz: 1900000, capped: false,
  state: "superseded", saved_max_khz: 3100000, restore_pending: false };

test("mixed CPU states highlight only the owned cap and announce current limits", async () => {
  const ui = webui();
  await ui.read({ hotspot: "up", policies: [superseded, capped, stricter] });
  assert.equal(ui["status-title"].textContent, "Hotspot caps active");
  assert.equal(ui["status-detail"].textContent, "1 policy capped · 1 stricter limit · 1 cap superseded");
  for (const [i, label, ghz] of [[0, "Capped", "1.50"], [1, "Stricter limit", "1.60"], [2, "Superseded", "2.40"]]) {
    const row = ui.rows[i];
    assert.equal(row.dataset.capped, String(i === 0));
    assert.equal(row.detail.textContent, `${row.dataset.policy} · ${label}`);
    assert.equal(row.frequency.textContent, `${ghz} GHz`);
    assert.equal(row.frequency["aria-label"], `Current limit ${ghz} GHz`);
  }
});

test("a stricter limit stays visible through pause and recovery", async () => {
  const ui = webui();
  const waiting = { ...stricter, restore_pending: true };
  await ui.read({ enabled: false, hotspot: "up", policies: [waiting] });
  assert.equal(ui["status-title"].textContent, "Hotspot saver is paused");
  assert.match(ui["status-detail"].textContent, /Waiting to restore 1 CPU policy.*stricter limit/i);
  assert.equal(ui.rows[1].dataset.capped, "false");
  ui.poll();
  await ui.read({ policies: [waiting, { ...capped, restore_pending: true }, superseded] });
  assert.match(ui["status-detail"].textContent, /restore 2 CPU policies/);
  ui.poll();
  await ui.read({ policies: [{ ...stricter, state: "unowned", max_khz: 3000000, saved_max_khz: null }] });
  assert.doesNotMatch(ui["status-detail"].textContent, /restor/i);
  assert.equal(ui.rows[1].detail.textContent, "policy4 · Unowned");
  assert.equal(ui.rows[1].frequency.textContent, "3.00 GHz");
});

test("offline and disabled states explain why restoration cannot retry", async () => {
  const ui = webui();
  const policies = [{ ...stricter, restore_pending: true }];
  await ui.read({ policies, running: false, enabled: false });
  assert.match(ui["status-detail"].textContent, /pending.*offline.*retries unavailable/i);
  ui.poll();
  await ui.read({ policies, running: false });
  assert.equal(ui["status-title"].textContent, "Monitor is offline");
  assert.match(ui["status-detail"].textContent, /pending.*retries unavailable/i);
  ui.poll();
  await ui.read({ policies, module_enabled: false });
  assert.equal(ui["status-title"].textContent, "Module disabled");
  assert.match(ui["status-detail"].textContent, /pending.*retries unavailable/i);
  ui.poll();
  await ui.read({ policies, hotspot: "unavailable" });
  assert.equal(ui["status-title"].textContent, "Hotspot state unavailable");
  assert.match(ui["status-detail"].textContent, /restore 1 CPU policy/);
});

test("unverified ownership preserves readable limits and never highlights a coincident target", async () => {
  const ui = webui();
  const policies = [
    { ...capped, capped: false, state: "unowned", saved_max_khz: null },
    { ...stricter, state: "unavailable", saved_max_khz: null },
    { ...superseded, state: "unavailable", max_khz: null, saved_max_khz: null },
  ];
  await ui.read({ hotspot: "up", policies });
  assert.equal(ui["status-card"].dataset.active, "false");
  assert.equal(ui.rows[0].dataset.capped, "false");
  assert.equal(ui.rows[0].detail.textContent, "policy0 · Unowned");
  assert.equal(ui.rows[1].detail.textContent, "policy4 · Unavailable");
  assert.equal(ui.rows[1].frequency.textContent, "1.60 GHz");
  assert.equal(ui.rows[2].frequency.textContent, "—");
  assert.equal(ui.rows[2].frequency["aria-label"], "Current limit unavailable");
  assert.match(ui["status-detail"].textContent, /2 unavailable/);
  ui.poll();
  await ui.read({ hotspot: "up", policies: policies.slice(1) });
  assert.equal(ui["status-title"].textContent, "CPU policy status unavailable");
  assert.equal(ui.rows[1].frequency.textContent, "1.60 GHz");
});

test("legacy policies still show targets and pending caps without guessing ownership", async () => {
  const ui = webui();
  const policies = [
    { name: "policy0", target_khz: 1500000, max_khz: 1500000, capped: true },
    { name: "policy4", target_khz: 1800000, max_khz: 1600000, capped: false },
  ];
  await ui.read({ policies });
  assert.match(ui["status-detail"].textContent, /restore 1 CPU policy/);
  assert.equal(ui.rows[0].dataset.capped, "true");
  assert.equal(ui.rows[1].detail.textContent, "policy4 · Target 1.80 GHz");
  ui.poll();
  await ui.read({ hotspot: "up", policies });
  assert.equal(ui["status-title"].textContent, "Hotspot caps active");
  assert.doesNotMatch(ui["status-detail"].textContent, /stricter|unowned/i);
});
