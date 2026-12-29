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
  const document = {
    ...element(),
    getElementById(id) { return elements[id] ??= element(); },
    querySelectorAll() { return []; },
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
    ...elements, poll, resume: document.resume, finish,
    read: (values = {}) => finish("webui-status", JSON.stringify({ ...status, ...values })),
    idle() { assert.deepEqual(commands, []); },
    locked(expected) {
      assert.equal(elements.saver.disabled, expected);
      assert.equal(elements.dns.disabled, expected);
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
      assert.equal(ui[id]["aria-checked"], String(status[field]));
      assert.match(ui.notice.textContent, id === "dns" ? /enabling.*DNS/i : /pausing.*saver/i);
      assert.equal(ui.notice.dataset.pending, "true");
      ui.poll();
      ui.saver.click();
      ui.dns.click();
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
